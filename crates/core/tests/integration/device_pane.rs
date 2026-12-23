//! The Device pane's link to a task's Android emulator, against the stand-in emulator
//! (`fixtures/fake_emulator.py`) and an HTTP/2 server of the test's own standing in for its
//! gRPC, which the stand-in names in its discovery file: pictures of the size asked, only while
//! the pane is shown; fingers in the panel's natural pixels however the picture is turned; keys,
//! text and the wheel; a link that breaks made again, and one that stays broken, or whose
//! pictures end as soon as they begin, said lost; a hide that ends a show waiting for another
//! too, and one said to every front end only once it ended a pane shown or a show under way; a
//! wrong token refused with why; and refusals for an emulator that does not run or that has a
//! window of its own.

mod real;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bytes::Bytes;
use h2::RecvStream;
use h2::server::SendResponse;
use http::{HeaderMap, HeaderValue, Request, Response};
use swarmed_core::{
    AndroidDisplay, Core, DeviceEvent, DeviceKey, DevicePlatform, DeviceTouch, DeviceWheel, Error,
    NewTaskOptions, Settings, Viewport, hooks,
};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc, watch};

use crate::common;
use crate::devices::{Kit, core_on, ends_emulators, kit, one_emulator_start};

/// The token the stand-in gRPC takes, a made-up one.
const TOKEN: &str = "a-token-of-the-test"; // gitleaks:allow

/// Another token, of letters no refusal's words have.
const ANOTHER: &str = "Qz7xVw9KpJ"; // gitleaks:allow

/// The panel's natural size, as the stand-in's `getStatus` says it.
const PANEL: (u32, u32) = (1080, 2400);

const SERVICE: &str = "/android.emulation.control.EmulatorController/";
const ANDROID: DevicePlatform = DevicePlatform::Android;
const WAIT: Duration = Duration::from_secs(10);

/// What the stand-in gRPC heard.
#[derive(Debug, PartialEq, Eq)]
enum Heard {
    /// Pictures asked for, to fit this size.
    Pictures(u32, u32),
    /// The pictures' call ended: cancelled, or its connection closed.
    PicturesEnded,
    /// A finger, as the emulator takes it.
    Touch {
        x: u64,
        y: u64,
        slot: u64,
        pressure: u64,
    },
    /// A key going down, or up.
    Key { key: String, up: bool },
    /// Text typed.
    Text(String),
    /// A call refused for its token.
    Refused(String),
    /// `getStatus` asked while held: it answers once let go.
    Held,
}

/// The stand-in for an emulator's gRPC.
struct Grpc {
    port: u16,
    heard: mpsc::UnboundedReceiver<Heard>,
    /// Sends one more picture, turned as `Rotation.SkinRotation` says.
    turn: broadcast::Sender<u64>,
    /// Closes every connection at once, as a reset of the emulator's does.
    cut: broadcast::Sender<()>,
    /// While set, a connection is closed as soon as it is made.
    down: Arc<AtomicBool>,
    /// While set, `getStatus` says it was asked ([`Heard::Held`]) and answers once it is unset:
    /// an emulator slow to answer.
    held: watch::Sender<bool>,
    /// While set, a call of pictures ends as soon as it is answered, before its first picture.
    at_once: Arc<AtomicBool>,
}

impl Grpc {
    async fn next(&mut self) -> Heard {
        let heard = tokio::time::timeout(WAIT, self.heard.recv());
        heard.await.expect("heard in time").expect("heard")
    }
}

/// Serves a stand-in gRPC that takes `token`, on a port of its own.
async fn grpc(token: &'static str) -> Grpc {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("binds");
    let port = listener.local_addr().expect("has an address").port();
    let (told, heard) = mpsc::unbounded_channel();
    let grpc = Grpc {
        port,
        heard,
        turn: broadcast::Sender::new(8),
        cut: broadcast::Sender::new(8),
        down: Arc::default(),
        held: watch::Sender::new(false),
        at_once: Arc::default(),
    };
    let serving = Serving {
        token,
        told,
        turns: grpc.turn.clone(),
        cut: grpc.cut.clone(),
        down: Arc::clone(&grpc.down),
        held: grpc.held.subscribe(),
        at_once: Arc::clone(&grpc.at_once),
    };
    tokio::spawn(serve(listener, serving));
    grpc
}

/// What the stand-in serves each connection with.
#[derive(Clone)]
struct Serving {
    token: &'static str,
    told: mpsc::UnboundedSender<Heard>,
    turns: broadcast::Sender<u64>,
    cut: broadcast::Sender<()>,
    down: Arc<AtomicBool>,
    held: watch::Receiver<bool>,
    at_once: Arc<AtomicBool>,
}

/// Serves each connection made, until it is cut; one made while down is closed at once.
async fn serve(listener: TcpListener, serving: Serving) {
    while let Ok((tcp, _)) = listener.accept().await {
        if serving.down.load(Ordering::SeqCst) {
            continue;
        }
        let cut = serving.cut.subscribe();
        tokio::spawn(cut_by(connection(tcp, serving.clone()), cut));
    }
}

/// Serves a connection until a cut comes, then closes it.
async fn cut_by(served: impl Future<Output = ()>, mut cut: broadcast::Receiver<()>) {
    tokio::select! {
        () = served => {}
        _ = cut.recv() => {}
    }
}

async fn connection(tcp: tokio::net::TcpStream, serving: Serving) {
    let Ok(mut calls) = h2::server::handshake(tcp).await else {
        return;
    };
    while let Some(Ok((request, respond))) = calls.accept().await {
        let turns = serving.turns.subscribe();
        tokio::spawn(answer(request, respond, serving.clone(), turns));
    }
}

async fn answer(
    request: Request<RecvStream>,
    mut respond: SendResponse<Bytes>,
    serving: Serving,
    turns: broadcast::Receiver<u64>,
) {
    let told = &serving.told;
    let method = request.uri().path().trim_start_matches(SERVICE).to_string();
    let bearer = format!("Bearer {}", serving.token);
    let authorization = request.headers().get("authorization");
    if authorization.map(HeaderValue::as_bytes) != Some(bearer.as_bytes()) {
        told.send(Heard::Refused(method)).ok();
        // As the emulator does, it says back the token it was sent.
        let sent = authorization.and_then(|sent| sent.to_str().ok());
        let said = format!("The token `{}` is invalid", sent.unwrap_or_default());
        let refused = Response::builder()
            .header("grpc-status", "16")
            .header("grpc-message", said.replace(' ', "%20"))
            .body(())
            .expect("a response");
        respond.send_response(refused, true).ok();
        return;
    }
    let body = request.into_body();
    match method.as_str() {
        "getStatus" => status(body, respond, &serving).await,
        "streamScreenshot" => pictures(body, respond, &serving, turns).await,
        "streamInputEvent" => input(body, told).await,
        _ => {}
    }
}

async fn status(mut body: RecvStream, mut respond: SendResponse<Bytes>, serving: &Serving) {
    messages(&mut body).await;
    let mut held = serving.held.clone();
    if *held.borrow_and_update() {
        serving.told.send(Heard::Held).ok();
        held.wait_for(|held| !held).await.ok();
    }
    let mut status = Vec::new();
    let said = [
        ("hw.lcd.width", PANEL.0),
        ("hw.lcd.height", PANEL.1),
        ("hw.lcd.density", 420),
    ];
    for (key, value) in said {
        let mut entry = Vec::new();
        bytes_field(&mut entry, 1, key.as_bytes());
        bytes_field(&mut entry, 2, value.to_string().as_bytes());
        bytes_field(&mut status, 8, &entry);
    }
    let mut send = respond
        .send_response(Response::new(()), false)
        .expect("answers");
    send.send_data(framed(&status), false).expect("sends");
    send.send_trailers(ok()).expect("ends");
}

/// Sends a picture at once and one more for each turn asked for, until the call ends; or,
/// while the stand-in says so, ends it at once.
async fn pictures(
    mut body: RecvStream,
    mut respond: SendResponse<Bytes>,
    serving: &Serving,
    turns: broadcast::Receiver<u64>,
) {
    let told = &serving.told;
    let asked = messages(&mut body).await.pop().unwrap_or_default();
    let width = varint_of(&asked, 3);
    let height = varint_of(&asked, 4);
    told.send(Heard::Pictures(narrow(width), narrow(height)))
        .ok();
    let mut send = respond
        .send_response(Response::new(()), false)
        .expect("answers");
    if serving.at_once.load(Ordering::SeqCst) {
        send.send_trailers(ok()).ok();
    } else {
        streamed(&mut send, (narrow(width), narrow(height)), turns).await;
    }
    told.send(Heard::PicturesEnded).ok();
}

/// Sends a picture of `asked` at once and one more for each turn, until the call ends.
async fn streamed(
    send: &mut h2::SendStream<Bytes>,
    asked: (u32, u32),
    mut turns: broadcast::Receiver<u64>,
) {
    let mut rotation = 0;
    loop {
        if send
            .send_data(framed(&picture(asked, rotation)), false)
            .is_err()
        {
            break;
        }
        let Some(turned) = next_turn(&mut turns, send).await else {
            break;
        };
        rotation = turned;
    }
}

/// The next turn asked for; `None` once the call ended, cancelled or with its connection.
async fn next_turn(
    turns: &mut broadcast::Receiver<u64>,
    send: &mut h2::SendStream<Bytes>,
) -> Option<u64> {
    tokio::select! {
        turned = turns.recv() => Some(turned.unwrap_or_default()),
        _ = std::future::poll_fn(|cx| send.poll_reset(cx)) => None,
    }
}

/// Tells of every input event as it comes.
async fn input(mut body: RecvStream, told: &mpsc::UnboundedSender<Heard>) {
    let mut buffer = Vec::new();
    while let Some(Ok(chunk)) = body.data().await {
        body.flow_control().release_capacity(chunk.len()).ok();
        buffer.extend_from_slice(&chunk);
        for event in whole_messages(&mut buffer) {
            told.send(heard_input(&event)).ok();
        }
    }
}

/// What an `InputEvent` says.
fn heard_input(event: &[u8]) -> Heard {
    if let Some(keyboard) = bytes_of(event, 1) {
        let text = |field| String::from_utf8(bytes_of(&keyboard, field).unwrap_or_default());
        let key = text(4).expect("UTF-8");
        if key.is_empty() {
            return Heard::Text(text(5).expect("UTF-8"));
        }
        return Heard::Key {
            key,
            up: varint_of(&keyboard, 2) == 1,
        };
    }
    let touches = bytes_of(event, 2).expect("a touch or a key");
    let touch = bytes_of(&touches, 1).expect("a finger");
    Heard::Touch {
        x: varint_of(&touch, 1),
        y: varint_of(&touch, 2),
        slot: varint_of(&touch, 3),
        pressure: varint_of(&touch, 4),
    }
}

/// An `Image` of the panel fitted into `asked`, turned as `rotation` says: its pixels all of
/// one grey.
fn picture(asked: (u32, u32), rotation: u64) -> Vec<u8> {
    let (width, height) = fitted(asked, rotation % 2 == 1);
    let mut turned = Vec::new();
    varint_field(&mut turned, 1, rotation);
    let mut format = Vec::new();
    varint_field(&mut format, 1, 2);
    bytes_field(&mut format, 2, &turned);
    varint_field(&mut format, 3, u64::from(width));
    varint_field(&mut format, 4, u64::from(height));
    let mut image = Vec::new();
    bytes_field(&mut image, 1, &format);
    let length = usize::try_from(width * height * 3).expect("small");
    let pixels = vec![128u8; length];
    bytes_field(&mut image, 4, &pixels);
    image
}

/// The panel's size fitted into `asked`, its aspect kept, as the emulator fits it; sideways when
/// the device is.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a side of a few hundred pixels"
)]
fn fitted(asked: (u32, u32), sideways: bool) -> (u32, u32) {
    let (width, height) = if sideways { (PANEL.1, PANEL.0) } else { PANEL };
    let scale = (f64::from(asked.0) / f64::from(width)).min(f64::from(asked.1) / f64::from(height));
    let side = |of: u32| narrow((f64::from(of) * scale).round() as u64);
    (side(width), side(height))
}

/// Every whole message of a call's body, as it ends.
async fn messages(body: &mut RecvStream) -> Vec<Vec<u8>> {
    let mut buffer = Vec::new();
    let mut whole = Vec::new();
    while let Some(Ok(chunk)) = body.data().await {
        body.flow_control().release_capacity(chunk.len()).ok();
        buffer.extend_from_slice(&chunk);
        whole.extend(whole_messages(&mut buffer));
    }
    whole
}

/// Takes the whole messages off the front of `buffer`.
fn whole_messages(buffer: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut whole = Vec::new();
    while buffer.len() >= 5 {
        let length = u32::from_be_bytes([buffer[1], buffer[2], buffer[3], buffer[4]]) as usize;
        if buffer.len() < 5 + length {
            break;
        }
        whole.push(buffer[5..5 + length].to_vec());
        buffer.drain(..5 + length);
    }
    whole
}

fn framed(message: &[u8]) -> Bytes {
    let mut out = vec![0];
    out.extend_from_slice(&u32::try_from(message.len()).expect("small").to_be_bytes());
    out.extend_from_slice(message);
    Bytes::from(out)
}

fn ok() -> HeaderMap {
    let mut trailers = HeaderMap::new();
    trailers.insert("grpc-status", HeaderValue::from_static("0"));
    trailers
}

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(u8::try_from(value & 0x7f).expect("seven bits") | 0x80);
        value >>= 7;
    }
    out.push(u8::try_from(value).expect("seven bits"));
}

fn varint_field(out: &mut Vec<u8>, field: u64, value: u64) {
    if value != 0 {
        varint(out, field << 3);
        varint(out, value);
    }
}

fn bytes_field(out: &mut Vec<u8>, field: u64, bytes: &[u8]) {
    varint(out, (field << 3) | 2);
    varint(out, u64::try_from(bytes.len()).expect("small"));
    out.extend_from_slice(bytes);
}

/// The fields of a message: each number, with its varint's value or its bytes.
fn fields(mut message: &[u8]) -> Vec<(u64, u64, Vec<u8>)> {
    let mut found = Vec::new();
    while !message.is_empty() {
        let key = read_varint(&mut message);
        let (value, bytes) = if key & 7 == 2 {
            let length = usize::try_from(read_varint(&mut message)).expect("small");
            let (bytes, rest) = message.split_at(length);
            message = rest;
            (0, bytes.to_vec())
        } else {
            (read_varint(&mut message), Vec::new())
        };
        found.push((key >> 3, value, bytes));
    }
    found
}

fn read_varint(message: &mut &[u8]) -> u64 {
    let mut value = 0;
    for shift in 0..10 {
        let byte = message[0];
        *message = &message[1..];
        value |= u64::from(byte & 0x7f) << (7 * shift);
        if byte & 0x80 == 0 {
            break;
        }
    }
    value
}

fn varint_of(message: &[u8], field: u64) -> u64 {
    let found = fields(message)
        .into_iter()
        .find(|(number, _, _)| *number == field);
    found.map_or(0, |(_, value, _)| value)
}

fn bytes_of(message: &[u8], field: u64) -> Option<Vec<u8>> {
    let found = fields(message)
        .into_iter()
        .find(|(number, _, _)| *number == field);
    found.map(|(_, _, bytes)| bytes)
}

fn narrow(value: u64) -> u32 {
    u32::try_from(value).expect("a size")
}

/// The width and height a JPEG's frame header says.
fn jpeg_size(data: &str) -> (u32, u32) {
    use base64::Engine;
    let jpeg = base64::engine::general_purpose::STANDARD
        .decode(data)
        .expect("base64");
    assert_eq!(&jpeg[..2], [0xff, 0xd8], "a JPEG");
    let mut at = 2;
    while jpeg[at + 1] != 0xc0 {
        at += 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    }
    let side = |from: usize| u32::from(u16::from_be_bytes([jpeg[from], jpeg[from + 1]]));
    (side(at + 7), side(at + 5))
}

/// The size of the next picture of the task's pane, which its JPEG says too.
async fn next_frame(frames: &mut broadcast::Receiver<DeviceEvent>, task: i64) -> (u32, u32) {
    let frame = frame_heard(frames, task);
    tokio::time::timeout(WAIT, frame).await.expect("a picture")
}

async fn frame_heard(frames: &mut broadcast::Receiver<DeviceEvent>, task: i64) -> (u32, u32) {
    loop {
        if let Ok(DeviceEvent::Frame {
            task_id,
            data,
            width,
            height,
        }) = frames.recv().await
            && task_id == task
        {
            assert_eq!(jpeg_size(&data), (width, height));
            return (width, height);
        }
    }
}

/// Whether the task's pane was said hidden among what was published and not yet heard.
fn said_hidden(frames: &mut broadcast::Receiver<DeviceEvent>, task: i64) -> bool {
    let mut hidden = false;
    loop {
        match frames.try_recv() {
            Ok(event) => hidden |= event == DeviceEvent::Hidden { task_id: task },
            Err(broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(_) => return hidden,
        }
    }
}

/// Points the stand-in emulator at `grpc`, with `token` in its discovery file.
fn named(kit: &Kit, grpc: &Grpc, token: &str) {
    let state = kit.sdk.join("fake-state");
    std::fs::create_dir_all(&state).expect("test setup");
    std::fs::write(state.join("grpc-port"), grpc.port.to_string()).expect("test setup");
    std::fs::write(state.join("grpc-token"), token).expect("test setup");
}

async fn started(core: &Core) -> i64 {
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup")
        .id;
    let _one_at_a_time = one_emulator_start().await;
    core.device_open(task, ANDROID).await.expect("starts");
    task
}

fn reason_of(error: Error) -> String {
    match error {
        Error::Device { reason, .. } => reason,
        other => panic!("not a device's error: {other}"),
    }
}

const VIEW: Viewport = Viewport {
    width: 200,
    height: 400,
    scale: 2.0,
};

fn finger(id: u8, x: f64, y: f64, down: bool) -> DeviceTouch {
    DeviceTouch { id, x, y, down }
}

fn touched(x: u64, y: u64, slot: u64, down: bool) -> Heard {
    let pressure = if down { 1024 } else { 0 };
    Heard::Touch {
        x,
        y,
        slot,
        pressure,
    }
}

#[tokio::test]
async fn an_emulator_without_a_window_is_drawn_in_the_pane_at_its_size_and_driven_from_it() {
    let fx = common::fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let mut grpc = grpc(TOKEN).await;
    named(&kit, &grpc, TOKEN);
    let core = core_on(&fx, &kit).await;
    let task = started(&core).await;
    let mut frames = core.subscribe_devices();

    core.device_show(task, VIEW).await.expect("shown");
    // Asked at the pane's size times its scale; drawn at the panel's aspect within it.
    assert_eq!(grpc.next().await, Heard::Pictures(400, 800));
    assert_eq!(next_frame(&mut frames, task).await, (360, 800));

    // A finger lands in the panel's own pixels.
    core.device_touch(task, &finger(0, 0.5, 0.25, true))
        .expect("sent");
    core.device_touch(task, &finger(0, 0.5, 0.25, false))
        .expect("sent");
    assert_eq!(grpc.next().await, touched(540, 600, 0, true));
    assert_eq!(grpc.next().await, touched(540, 600, 0, false));
    // Slot 9 is the wheel's.
    let refused = core
        .device_touch(task, &finger(9, 0.5, 0.25, true))
        .expect_err("the wheel's");
    assert!(reason_of(refused).contains("slot is 0 to 8"));

    // Turned a quarter, the picture is wider than high, and its top right is the panel's
    // bottom right.
    grpc.turn.send(1).expect("turns");
    assert_eq!(next_frame(&mut frames, task).await, (400, 180));
    core.device_touch(task, &finger(1, 0.9, 0.1, true))
        .expect("sent");
    assert_eq!(grpc.next().await, touched(972, 2160, 1, true));
    grpc.turn.send(0).expect("turns back");
    assert_eq!(next_frame(&mut frames, task).await, (360, 800));

    driven_by_keys_text_and_the_wheel(&core, &mut grpc, task).await;
    hidden_and_stopped(&core, &mut grpc, &mut frames, task).await;
}

async fn driven_by_keys_text_and_the_wheel(core: &Core, grpc: &mut Grpc, task: i64) {
    driven_by_keys_and_text(core, grpc, task).await;
    driven_by_the_wheel(core, grpc, task).await;
}

async fn driven_by_keys_and_text(core: &Core, grpc: &mut Grpc, task: i64) {
    let home = |down| DeviceKey {
        key: "GoHome".to_string(),
        down,
    };
    core.device_key(task, &home(true)).expect("sent");
    core.device_key(task, &home(false)).expect("sent");
    core.device_text(task, "hi").expect("sent");
    let key = |up| Heard::Key {
        key: "GoHome".to_string(),
        up,
    };
    assert_eq!(grpc.next().await, key(false));
    assert_eq!(grpc.next().await, key(true));
    assert_eq!(grpc.next().await, Heard::Text("hi".to_string()));
}

async fn driven_by_the_wheel(core: &Core, grpc: &mut Grpc, task: i64) {
    // A scroll too short to pass a tap's slop (52.5 pixels at 420 dpi) presses nothing, so it
    // taps nothing.
    let short = DeviceWheel {
        x: 0.5,
        y: 0.5,
        dx: 0.0,
        dy: 0.01,
    };
    core.device_wheel(task, &short).expect("sent");
    core.device_wheel(task, &short).expect("sent");
    tokio::time::sleep(Duration::from_millis(300)).await;
    core.device_touch(task, &finger(0, 0.5, 0.25, false))
        .expect("sent");
    assert_eq!(grpc.next().await, touched(540, 600, 0, false));

    // Past it, the wheel's finger presses where the scroll started and moves just past the
    // slop, where a list takes it over, then a moment later on by all of the scroll, 240
    // pixels, and lifts once the wheel is still.
    let wheel = DeviceWheel { dy: 0.1, ..short };
    core.device_wheel(task, &wheel).expect("sent");
    assert_eq!(grpc.next().await, touched(540, 1200, 9, true));
    let gripped = grpc.next().await;
    assert!(wheel_at(&gripped, 1147..=1148, true), "{gripped:?}");
    let moved = grpc.next().await;
    assert!(wheel_at(&moved, 907..=908, true), "{moved:?}");
    let lifted = grpc.next().await;
    assert!(wheel_at(&lifted, 907..=908, false), "{lifted:?}");
}

/// Whether `heard` is the wheel's finger, in the middle across and `ys` down: 52.5 pixels, the
/// slop at 420 dpi, rounds either way.
fn wheel_at(heard: &Heard, ys: std::ops::RangeInclusive<u64>, down: bool) -> bool {
    matches!(heard, Heard::Touch { x: 540, y, slot: 9, pressure }
        if ys.contains(y) && (*pressure > 0) == down)
}

async fn hidden_and_stopped(
    core: &Core,
    grpc: &mut Grpc,
    frames: &mut broadcast::Receiver<DeviceEvent>,
    task: i64,
) {
    // Hidden, the pictures' call ends, every front end is told, and input is refused.
    core.device_hide(task);
    assert_eq!(grpc.next().await, Heard::PicturesEnded);
    assert!(said_hidden(frames, task), "a pane shown was hidden");
    // Hidden again, no pane was shown: nothing is said.
    core.device_hide(task);
    assert!(!said_hidden(frames, task));
    let refused = core
        .device_touch(task, &finger(0, 0.5, 0.5, true))
        .expect_err("not shown");
    assert!(reason_of(refused).contains("not shown in the pane"));

    // Shown again at another size, then stopped: the emulator's end ends the pictures too.
    let smaller = Viewport {
        width: 100,
        height: 100,
        scale: 1.0,
    };
    core.device_show(task, smaller).await.expect("shown");
    assert_eq!(grpc.next().await, Heard::Pictures(100, 100));
    core.device_stop(task, ANDROID).await.expect("stops");
    assert_eq!(grpc.next().await, Heard::PicturesEnded);
    // A stop is seen through the tree: no front end is asked to show the pane again.
    assert!(!said_hidden(frames, task));
    let refused = core.device_show(task, VIEW).await.expect_err("stopped");
    assert!(reason_of(refused).contains("it does not run"));
}

#[tokio::test]
async fn a_link_that_breaks_is_made_again_and_one_that_stays_broken_is_said_lost() {
    let fx = common::fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let mut grpc = grpc(TOKEN).await;
    named(&kit, &grpc, TOKEN);
    let core = core_on(&fx, &kit).await;
    let task = started(&core).await;
    let mut frames = core.subscribe_devices();
    core.device_show(task, VIEW).await.expect("shown");
    assert_eq!(grpc.next().await, Heard::Pictures(400, 800));
    assert_eq!(next_frame(&mut frames, task).await, (360, 800));

    // Its connection reset, more times than a link is tried anew: as a picture came since the
    // last, the link is made again each time, its pictures asked anew at the same size, and a
    // finger goes over the new one.
    for _ in 0..4 {
        grpc.cut.send(()).expect("cut");
        assert_eq!(past_ended(&mut grpc).await, Heard::Pictures(400, 800));
        assert_eq!(next_frame(&mut frames, task).await, (360, 800));
    }
    core.device_touch(task, &finger(0, 0.5, 0.25, true))
        .expect("sent");
    assert_eq!(past_ended(&mut grpc).await, touched(540, 600, 0, true));

    // Down for good: the pane is said lost once, in Swarmed's words, and ends.
    grpc.down.store(true, Ordering::SeqCst);
    grpc.cut.send(()).expect("cut");
    let reason = said_lost(&mut frames, task, WAIT).await.expect("said lost");
    assert!(
        reason.starts_with("its link broke and could not be made again ("),
        "{reason}"
    );
    assert!(!reason.contains(TOKEN), "{reason}");
    let refused = core
        .device_touch(task, &finger(0, 0.5, 0.25, false))
        .expect_err("ended");
    assert!(reason_of(refused).contains("not shown in the pane"));
    let again = said_lost(&mut frames, task, Duration::from_secs(3)).await;
    assert_eq!(again, None, "said once");

    // Shown again once it answers, on a new link; stopped, it is not said lost.
    grpc.down.store(false, Ordering::SeqCst);
    core.device_show(task, VIEW).await.expect("shown again");
    assert_eq!(past_ended(&mut grpc).await, Heard::Pictures(400, 800));
    core.device_stop(task, ANDROID).await.expect("stops");
    let stopped = said_lost(&mut frames, task, Duration::from_secs(3)).await;
    assert_eq!(stopped, None, "a stop is seen through the tree");
}

// On every worker, so that the first pictures may end before the show keeps the pane.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pictures_that_end_as_soon_as_they_begin_are_tried_a_second_apart_then_said_lost() {
    let fx = common::fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let mut grpc = grpc(TOKEN).await;
    named(&kit, &grpc, TOKEN);
    let core = core_on(&fx, &kit).await;
    let task = started(&core).await;
    let mut frames = core.subscribe_devices();

    // Its pictures end as soon as they are answered, on each link made again too: three tries,
    // each a second after the last, then the pane is said lost.
    grpc.at_once.store(true, Ordering::SeqCst);
    let shown = Instant::now();
    core.device_show(task, VIEW).await.expect("shown");
    for _ in 0..4 {
        assert_eq!(past_ended(&mut grpc).await, Heard::Pictures(400, 800));
    }
    let reason = said_lost(&mut frames, task, WAIT).await.expect("said lost");
    assert_eq!(
        reason,
        "its pictures ended each time its link was made again"
    );
    assert!(
        shown.elapsed() >= Duration::from_secs(3),
        "{:?}",
        shown.elapsed()
    );
    let more = tokio::time::timeout(Duration::from_secs(2), past_ended(&mut grpc)).await;
    assert!(more.is_err(), "no more tries: {more:?}");
    let refused = core
        .device_touch(task, &finger(0, 0.5, 0.25, true))
        .expect_err("ended");
    assert!(reason_of(refused).contains("not shown in the pane"));
    core.device_stop(task, ANDROID).await.expect("stops");
}

/// What the stand-in heard next, past the end of a call of pictures.
async fn past_ended(grpc: &mut Grpc) -> Heard {
    loop {
        let heard = grpc.next().await;
        if heard != Heard::PicturesEnded {
            return heard;
        }
    }
}

/// Why the task's pane was said lost, if it is within `wait`.
async fn said_lost(
    frames: &mut broadcast::Receiver<DeviceEvent>,
    task: i64,
    wait: Duration,
) -> Option<String> {
    tokio::time::timeout(wait, lost(frames, task)).await.ok()
}

async fn lost(frames: &mut broadcast::Receiver<DeviceEvent>, task: i64) -> String {
    loop {
        if let Ok(DeviceEvent::Lost { task_id, reason }) = frames.recv().await
            && task_id == task
        {
            return reason;
        }
    }
}

#[tokio::test]
async fn a_show_waiting_for_another_ends_with_a_hide_as_that_one_does() {
    let fx = common::fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let mut grpc = grpc(TOKEN).await;
    named(&kit, &grpc, TOKEN);
    let core = core_on(&fx, &kit).await;
    let task = started(&core).await;
    let mut frames = core.subscribe_devices();

    // The first show holds the task's gate, its emulator slow to answer, and the second waits
    // for it: the pane is hidden meanwhile.
    grpc.held.send_replace(true);
    let hidden = async {
        assert_eq!(grpc.next().await, Heard::Held);
        core.device_hide(task);
        grpc.held.send_replace(false);
    };
    let (first, second, ()) = tokio::join!(
        core.device_show(task, VIEW),
        core.device_show(task, VIEW),
        hidden
    );
    first.expect("ends quietly");
    second.expect("ends quietly");

    // Neither is kept: the first's pictures end as they are asked for, the second makes no
    // link, and no picture is published.
    assert_eq!(grpc.next().await, Heard::Pictures(400, 800));
    assert_eq!(grpc.next().await, Heard::PicturesEnded);
    let refused = core
        .device_touch(task, &finger(0, 0.5, 0.5, true))
        .expect_err("not shown");
    assert!(reason_of(refused).contains("not shown in the pane"));
    // No pane was shown yet, but two were asked for: every front end is told, so that one
    // with the pane on screen shows it again.
    assert!(said_hidden(&mut frames, task), "shows under way were ended");
    let published = tokio::time::timeout(Duration::from_secs(1), frame_heard(&mut frames, task));
    let published = published.await;
    assert!(published.is_err(), "{published:?}");
    assert!(grpc.heard.try_recv().is_err(), "nothing more asked");
    // Neither shown nor asked for any more: a hide now says nothing.
    core.device_hide(task);
    assert!(!said_hidden(&mut frames, task));
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn another_token_than_the_emulators_is_refused_with_why() {
    let fx = common::fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let mut grpc = grpc(TOKEN).await;
    named(&kit, &grpc, ANOTHER);
    let core = core_on(&fx, &kit).await;
    let task = started(&core).await;
    let refused = core.device_show(task, VIEW).await.expect_err("refused");
    let why = reason_of(refused);
    assert!(
        why.contains("the emulator refused Swarmed's token (UNAUTHENTICATED)"),
        "{why}"
    );
    // Not a part of it, though the emulator said it back.
    let parts: Vec<&str> = (0..=ANOTHER.len() - 3)
        .map(|at| &ANOTHER[at..at + 3])
        .collect();
    assert!(!parts.iter().any(|part| why.contains(part)), "{why}");
    assert_eq!(grpc.next().await, Heard::Refused("getStatus".to_string()));
    core.device_stop(task, ANDROID).await.expect("stops");
}

#[tokio::test]
async fn the_pane_is_refused_for_an_emulator_that_does_not_run_or_has_a_window() {
    let fx = common::fixture();
    let kit = kit(&fx);
    let _ends = ends_emulators(&kit);
    let grpc = grpc(TOKEN).await;
    named(&kit, &grpc, TOKEN);
    let core = core_on(&fx, &kit).await;
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup")
        .id;
    let refused = core.device_show(task, VIEW).await.expect_err("not running");
    assert!(reason_of(refused).contains("it does not run"));
    let refused = core.device_text(task, "hi").expect_err("not running");
    assert!(reason_of(refused).contains("it does not run"));

    let windowed = Settings {
        android_display: AndroidDisplay::Window,
        ..core.settings().expect("reads")
    };
    core.set_settings(&windowed).expect("test setup");
    {
        let _one_at_a_time = one_emulator_start().await;
        core.device_open(task, ANDROID).await.expect("starts");
    }
    let refused = core.device_show(task, VIEW).await.expect_err("windowed");
    assert!(reason_of(refused).contains("a window of its own"));
    core.device_stop(task, ANDROID).await.expect("stops");
}
