//! That every case keeps its meaning on the way to Kotlin.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;

use swarmed_phone as phone;

use crate::kept::at_the_end;
use crate::values::came_of;
use crate::{
    Answer, AskError, BadCode, BadHost, CameOf, CameOfError, Fit, PairError, Press, ReachError,
    RelaysTold, Request, Side, Standing, Unpaired, Unreached, Way, Welcome, fit,
};

/// Every one of `theirs` has the same name here.
fn alike<T: Debug + Clone, O: Debug + From<T>>(theirs: &[T]) {
    for their in theirs {
        let ours = format!("{:?}", O::from(their.clone()));
        assert_eq!(ours, format!("{their:?}"));
    }
}

#[test]
fn a_case_without_more_to_say_keeps_its_name() {
    alike::<_, BadCode>(&[
        phone::BadCode::Newer,
        phone::BadCode::ForBrowser,
        phone::BadCode::NotOne,
    ]);
    alike::<_, BadHost>(&[
        phone::BadHost::Id,
        phone::BadHost::Relay,
        phone::BadHost::NoRelay,
    ]);
    alike::<_, AskError>(&[
        phone::AskError::NotSent,
        phone::AskError::NoAnswer,
        phone::AskError::NotDone,
        phone::AskError::AnswerGone,
        phone::AskError::NotPaired,
        phone::AskError::TooLarge,
        phone::AskError::NotUnderstood,
        phone::AskError::Refused {
            status: 409,
            error: "It waits for no answer.".into(),
        },
    ]);
    alike::<_, PairError>(&[
        phone::PairError::Used,
        phone::PairError::Expired,
        phone::PairError::Unanswered,
        phone::PairError::Refused,
        phone::PairError::Ended,
        phone::PairError::NotKnown,
        phone::PairError::TryAgain,
        phone::PairError::Stopped,
    ]);
    alike::<_, ReachError>(&[phone::ReachError::NotPaired, phone::ReachError::TryAgain]);
    alike::<_, Side>(&[phone::Side::App, phone::Side::Host]);
    alike::<_, Unpaired>(&[phone::Unpaired::OffTheList, phone::Unpaired::NotConfirmed]);
    alike::<_, Way>(&[phone::Way::Direct, phone::Way::Relay]);
    alike::<_, Unreached>(&[
        phone::Unreached::Phone,
        phone::Unreached::NoRelay,
        phone::Unreached::RelayRefuses,
        phone::Unreached::NoAnswer,
        phone::Unreached::Refused,
        phone::Unreached::Silent,
    ]);
    alike::<_, CameOf>(&[
        phone::CameOf::NotDone,
        phone::CameOf::AnswerGone,
        phone::CameOf::AnotherRun,
    ]);
    alike::<_, Standing>(&[phone::Standing::Stopped]);
}

#[test]
fn a_case_with_more_to_say_keeps_all_of_it() {
    let host_version = || String::from("0.9.1");
    assert_eq!(
        PairError::from(phone::PairError::VersionsDoNotFit {
            older: phone::Side::App,
            host_version: host_version(),
        }),
        PairError::VersionsDoNotFit {
            older: Side::App,
            host_version: host_version(),
        }
    );
    assert_eq!(
        PairError::from(phone::PairError::NotReached(phone::Unreached::Silent)),
        PairError::NotReached {
            how: Unreached::Silent
        }
    );
    let does_not_fit = phone::ReachError::VersionsDoNotFit {
        older: phone::Side::Host,
        host_version: host_version(),
        host_speaks: vec![3, 2],
    };
    assert_eq!(
        Standing::from(phone::Standing::Over(does_not_fit)),
        Standing::Over {
            why: ReachError::VersionsDoNotFit {
                older: Side::Host,
                host_version: host_version(),
                host_speaks: vec![3, 2],
            }
        }
    );
    let not_reached = phone::ReachError::NotReached(phone::Unreached::Refused);
    assert_eq!(
        Standing::from(phone::Standing::Reaching(Some(not_reached))),
        Standing::Reaching {
            why: Some(ReachError::NotReached {
                how: Unreached::Refused
            })
        }
    );
    assert_eq!(
        Standing::from(phone::Standing::Reaching(None)),
        Standing::Reaching { why: None }
    );
    let welcome = phone::Welcome {
        version: host_version(),
        speaks: vec![2, 1],
        ui: Some("c0de".into()),
    };
    assert_eq!(
        Standing::from(phone::Standing::Up {
            welcome,
            way: phone::Way::Direct,
        }),
        Standing::Up {
            welcome: Welcome {
                version: host_version(),
                speaks: vec![2, 1],
                ui: Some("c0de".into()),
            },
            way: Way::Direct,
        }
    );
}

#[test]
fn how_a_host_fits_names_the_same_side() {
    for (fits, crosses) in [
        (phone::Fit::Fits, Fit::Fits),
        (
            phone::Fit::Behind(phone::Side::App),
            Fit::Behind { older: Side::App },
        ),
        (
            phone::Fit::Apart(phone::Side::Host),
            Fit::Apart { older: Side::Host },
        ),
    ] {
        assert_eq!(Fit::from(fits), crosses);
    }
    // No host speaks 0, and none so high a number yet.
    assert_eq!(fit(&[0]), Fit::Apart { older: Side::Host });
    assert_eq!(fit(&[u32::MAX]), Fit::Apart { older: Side::App });
}

/// What goes on by itself has no call that could note the line.
#[test]
fn what_broke_by_itself_names_its_file_alone() {
    let place = |file: &str| String::from(file);
    assert_eq!(
        Standing::from(phone::Standing::Broke),
        Standing::Broke {
            place: place("kept.rs")
        }
    );
    assert_eq!(
        PairError::from(phone::PairError::Broke),
        PairError::Broke {
            place: place("pairing.rs")
        }
    );
}

#[test]
fn what_came_of_a_press_has_errors_of_its_own() {
    let failed = [
        (phone::AskError::NotSent, CameOfError::NotSent),
        (phone::AskError::NoAnswer, CameOfError::NoAnswer),
        (phone::AskError::NotPaired, CameOfError::NotPaired),
        (phone::AskError::TooLarge, CameOfError::TooLarge),
        (phone::AskError::NotUnderstood, CameOfError::NotUnderstood),
        (
            phone::AskError::Refused {
                status: 503,
                error: "Not now.".into(),
            },
            CameOfError::Refused {
                status: 503,
                error: "Not now.".into(),
            },
        ),
    ];
    for (theirs, ours) in failed {
        assert_eq!(came_of(Err(theirs)), Err(ours));
    }
    // These two are certain, so they are no errors here.
    let (not_done, gone) = (phone::AskError::NotDone, phone::AskError::AnswerGone);
    assert_eq!(came_of(Err(not_done)), Ok(CameOf::NotDone));
    assert_eq!(came_of(Err(gone)), Ok(CameOf::AnswerGone));
}

#[test]
fn an_answer_keeps_its_status_its_headers_and_its_body() {
    let kind = |kind: &str| (String::from("Content-Type"), String::from(kind));
    let answer = phone::Answer {
        status: 404,
        headers: BTreeMap::from([kind("text/html")]),
        body: b"Not here.".to_vec(),
    };
    let crossed = Answer {
        status: 404,
        headers: HashMap::from([kind("text/html")]),
        body: b"Not here.".to_vec(),
    };
    assert_eq!(Answer::from(answer), crossed);
}

#[test]
fn a_request_is_the_one_that_was_meant() {
    let press = Press {
        key: "7788778877887788".into(),
        run: "a run".into(),
    };
    let path = || String::from("/a/b.js");
    let (file, view) = (
        Request::File { path: path() },
        Request::View { path: path() },
    );
    assert_eq!(file.with(None, None), phone::Request::file("/a/b.js"));
    assert_eq!(view.with(None, None), phone::Request::view("/a/b.js"));
    assert_eq!(Request::Listing.with(None, None), phone::Request::listing());
    let short = phone::Request::listing().at_most(1000);
    assert_eq!(Request::Listing.with(None, Some(1000)), short);

    let call = Request::Call {
        command: "session_send".into(),
        arguments: b"{}".to_vec(),
    };
    let meant = phone::Request::call("session_send", "{}");
    assert_eq!(call.clone().with(None, None), meant);
    let named = phone::Press {
        key: press.key.clone(),
        run: press.run.clone(),
    };
    assert_eq!(call.with(Some(press), None), meant.with_press(named));
}

/// The link says why it is over. Of its relays there is only more to say if a bug ended it.
#[test]
fn the_relays_of_a_link_end_with_it_and_break_with_it() {
    let over = phone::Standing::Over(phone::ReachError::NotPaired);
    for ended in [over, phone::Standing::Stopped] {
        assert!(at_the_end(&ended).is_none(), "{ended:?}");
    }
    let broke = at_the_end(&phone::Standing::Broke);
    let Some(RelaysTold::Broke { place }) = broke else {
        panic!("it says so: {broke:?}");
    };
    assert_eq!(place, "kept.rs");
}
