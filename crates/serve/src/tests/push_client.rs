//! The client that sends the pushes (`push/client.rs`), against what stands in for Google's push
//! service. Each time beside a client that does what ours must not, which shows that the test would see
//! it.

use std::env;
use std::io::{BufRead, BufReader};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use reqwest::dns::{Name, Resolve, Resolving};
use reqwest::{Certificate, Client};
use swarmed_core::{PHONE_PUSH_ANSWER_WITHIN, PhonePushAnswer, PhonePushMessage, PhonePushTime};
use swarmed_phone::{PhoneKey, Pushed};
use tokio::time::{Instant, pause};

use super::phone_world::World;
use super::push_world::{
    ANOTHER, GOOGLE, Google, Receiver, Says, host_key, leads, registers, telling,
};
use crate::push::PushService;

/// A sample for one more phone, which is paired and registered.
fn sample(host: &World, receiver: &Receiver) -> PhonePushMessage {
    let key = PhoneKey::generate();
    host.pair(&key);
    registers(&host.core, &key, receiver);
    let under = host_key(&host.core);
    let sample = host
        .core
        .phone_push_sample(&under, &key.public(), PhonePushTime::now());
    sample.expect("is made")
}

const fn status(status: u16) -> PhonePushAnswer {
    PhonePushAnswer::Status {
        status,
        retry_after: None,
    }
}

/// A client that follows where it is led, and takes a proxy from the environment, as `reqwest` does by
/// default. It trusts these certificates.
fn by_default(names: impl Resolve + 'static, trusted: &[Certificate]) -> Client {
    let client = Client::builder()
        .tls_backend_native()
        .dns_resolver(names)
        .local_address(std::net::IpAddr::from(Ipv4Addr::LOCALHOST))
        .tls_certs_merge(trusted.iter().cloned());
    #[expect(
        clippy::disallowed_methods,
        reason = "what ours is not, and it speaks to this computer alone"
    )]
    let client = client.build();
    client.expect("is made")
}

/// Leads two names to where they are here, and every other nowhere.
struct Two([(&'static str, SocketAddr); 2]);

impl Resolve for Two {
    fn resolve(&self, name: Name) -> Resolving {
        let Self(two) = self;
        let found = two.iter().find(|(called, _)| *called == name.as_str());
        leads(found.map(|(_, address)| *address))
    }
}

#[tokio::test]
async fn a_push_goes_to_the_push_service_as_the_core_made_it_and_its_answer_comes_back() {
    let (host, google, phone) = (telling(), Google::new().await, Receiver::new(1));
    let message = sample(&host, &phone);
    let service = google.service();
    assert_eq!(service.answers(&message).await, status(201));
    let came = google.next(0).await;
    assert_eq!(phone.reads(&came), Pushed::Sample);
    for (name, value) in message.headers() {
        assert_eq!(came.header(name), value);
    }
    // Beside those only what HTTP needs, and nothing that says who sends it.
    let mut others = came.headers.clone();
    for (name, _) in message.headers() {
        others.remove(&name.to_lowercase());
    }
    let others: Vec<(&str, &str)> = others
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        others,
        [
            ("accept", "*/*"),
            ("content-length", "2151"),
            ("host", GOOGLE)
        ]
    );
    assert_eq!(google.asked(), (vec![GOOGLE.to_owned()], 1));
}

#[tokio::test]
async fn what_the_push_service_says_comes_back_with_how_long_to_wait() {
    let (host, google, phone) = (telling(), Google::new().await, Receiver::new(1));
    let message = sample(&host, &phone);
    let service = google.service();
    for said in [200, 400, 403, 404, 410, 413, 429, 503] {
        google.says([Says::Status(said)]);
        assert_eq!(service.answers(&message).await, status(said));
    }
    for (written, waits) in [("120", Some(120)), ("Wed, 30 Dec 2026 07:28:00 GMT", None)] {
        google.says([Says::With(500, "retry-after", written.to_owned())]);
        let said = PhonePushAnswer::Status {
            status: 500,
            retry_after: waits.map(Duration::from_secs),
        };
        assert_eq!(service.answers(&message).await, said);
    }
    google.says([Says::HangsUp]);
    assert_eq!(service.answers(&message).await, PhonePushAnswer::None);
    // Each was sent once, whatever came of it.
    assert_eq!(google.came().len(), 11);
}

/// The time stands still but for whoever waits, from when the push has come.
#[tokio::test]
async fn a_push_service_that_says_nothing_is_given_up_after_its_time() {
    let (host, google, phone) = (telling(), Google::new().await, Receiver::new(1));
    let (message, service) = (sample(&host, &phone), google.service());
    google.says([Says::Waits]);
    let answer = tokio::spawn(async move { service.answers(&message).await });
    google.next(0).await;
    pause();
    let since = Instant::now();
    assert_eq!(answer.await.expect("answers"), PhonePushAnswer::None);
    let waited = since.elapsed();
    let whole = PHONE_PUSH_ANSWER_WITHIN;
    assert!(waited > whole / 2 && waited <= whole, "{waited:?}");
}

#[tokio::test]
async fn it_is_not_led_to_another_host() {
    let (host, google, phone) = (telling(), Google::new().await, Receiver::new(1));
    let another = Google::new().await;
    let message = sample(&host, &phone);
    let service = google.service();
    let trusted = [google.certificate.clone(), another.certificate.clone()];
    let names = Two([(GOOGLE, google.address), (ANOTHER, another.address)]);
    let led = by_default(names, &trusted);
    let by_number = format!("https://{}/wp/a", another.address);
    let by_name = format!("https://{ANOTHER}/wp/a");
    let every = [301, 302, 303, 307, 308];
    let each = [by_number, by_name].map(|to| every.map(|said| (said, to.clone())));
    for (nth, (said, to)) in each.into_iter().flatten().enumerate() {
        let elsewhere = || Says::With(said, "location", to.clone());
        google.says([elsewhere()]);
        let before = another.asked();
        assert_eq!(service.answers(&message).await, status(said));
        assert_eq!(another.asked(), before, "{said} to {to}");

        google.says([elsewhere()]);
        let answer = led.post(message.address().clone()).send().await;
        assert_eq!(answer.expect("is led there").status(), 201);
        assert_eq!(another.came().len(), nth + 1, "{said} to {to}");
    }
    let (names, _) = google.asked();
    assert!(names.iter().all(|name| name == GOOGLE), "{names:?}");
}

/// The certificate of what stands in for Google is trusted by no computer. So one that has Google's
/// name and is not Google learns nothing of a push.
#[tokio::test]
async fn a_push_service_that_cannot_prove_its_name_gets_no_push() {
    let (host, google, phone) = (telling(), Google::new().await, Receiver::new(1));
    let message = sample(&host, &phone);
    let service = PushService::led_by(google.names(), None);
    assert_eq!(service.answers(&message).await, PhonePushAnswer::None);
    assert_eq!(google.asked(), (vec![GOOGLE.to_owned()], 1));
    assert!(google.came().is_empty());

    // Nor does one that proves another name.
    let elsewhere = Google::called(ANOTHER).await;
    let service = elsewhere.service();
    assert_eq!(service.answers(&message).await, PhonePushAnswer::None);
    assert_eq!(elsewhere.asked().1, 1);
    assert!(elsewhere.came().is_empty());
}

/// Set for the process that has a proxy in its environment.
const PROXIED: &str = "SWARMED_SERVE_PROXIED";

/// What the client by default asks for, by which the two are told apart at the proxy.
const BY_DEFAULT: &str = "by-default.test";

/// In a process of its own: another test would have the proxy too.
#[tokio::test]
async fn a_proxy_in_the_environment_is_not_used() {
    if env::var_os(PROXIED).is_some() {
        return beside_a_proxy().await;
    }
    let (proxy, asked) = proxy();
    let itself = env::current_exe().expect("this program");
    let mut beside = Command::new(itself);
    beside.args([
        "--exact",
        "tests::push_client::a_proxy_in_the_environment_is_not_used",
        "--nocapture",
    ]);
    for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
        beside.env(name, format!("http://{proxy}"));
    }
    beside.env_remove("NO_PROXY").env_remove("no_proxy");
    let beside = beside.env(PROXIED, "1").output();
    let beside = tokio::task::spawn_blocking(|| beside).await;
    let beside = beside.expect("waits").expect("it runs");
    let printed = String::from_utf8_lossy(&beside.stdout);
    assert!(beside.status.success(), "{printed}");
    assert!(printed.contains("1 passed"), "{printed}");
    let asked: Vec<String> = asked.try_iter().collect();
    assert_eq!(asked, [format!("CONNECT {BY_DEFAULT}:443 HTTP/1.1")]);
}

async fn beside_a_proxy() {
    let (host, google, phone) = (telling(), Google::new().await, Receiver::new(1));
    let message = sample(&host, &phone);
    assert_eq!(google.service().answers(&message).await, status(201));

    let by_default = by_default(google.names(), &[]);
    let asked = by_default.get(format!("https://{BY_DEFAULT}/")).send();
    asked.await.expect_err("the proxy hangs up");
}

/// A proxy that hangs up on everybody, and what each asked for.
fn proxy() -> (SocketAddr, mpsc::Receiver<String>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let address = listener.local_addr().expect("an address");
    let (asks, asked) = mpsc::channel();
    // It ends with the test's process.
    std::thread::spawn(move || {
        let firsts = listener.incoming().flatten().map(|connection| {
            let mut first = String::new();
            BufReader::new(connection).read_line(&mut first).ok();
            first.trim_end().to_owned()
        });
        firsts.for_each(|first| asks.send(first).unwrap_or_default());
    });
    (address, asked)
}
