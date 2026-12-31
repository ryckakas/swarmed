//! That what is kept of a revoked phone goes from whichever Swarmed is there (`phone_push/last.rs`):
//! as it arrives, and as a switch is turned off through it, whether or not it keeps house. Neither sends
//! anything. What the one that keeps house does at its looks is in `last.rs`.

use std::time::Instant;

use super::last::{SWITCHES, kept, last, off_by_hand, only_keys, revoke, revoked, the_phone};
use super::*;

/// Has what is kept of the revoked phone be over since a second ago.
fn is_over(fx: &Fixture) {
    let sql = "UPDATE phone_apps_revoked SET push_until = unixepoch() - 1";
    assert_eq!(db(fx).execute(sql, []).expect("writes"), 1);
}

/// A way in which a Swarmed arrives, and what that is called.
type Arrives = (&'static str, fn(&Core));

const ARRIVES: [Arrives; 2] = [
    ("arrives with a window", |core| {
        core.arrive().expect("arrives");
    }),
    ("arrives without one", |core| {
        core.arrive_without_window().expect("arrives");
    }),
];

/// Has `core` arrive in each way.
fn arrives_in_each_way(core: &Core) {
    for (_, arrives) in ARRIVES {
        arrives(core);
    }
}

#[tokio::test]
async fn it_goes_at_once_as_a_switch_is_turned_off_through_any_swarmed() {
    for on in [
        [false, true, true],
        [true, false, true],
        [true, true, false],
    ] {
        let fx = fixture();
        let house = revoked(&fx).await;
        turn(&house, on);
        only_keys(&fx, 1, &format!("{on:?} through the house"));

        let fx = fixture();
        let _house = revoked(&fx).await;
        turn(&beside(&fx), on);
        only_keys(&fx, 1, &format!("{on:?} through another"));
    }
}

/// The settings then say what they said before, and nobody looked in between.
#[tokio::test]
async fn it_goes_too_as_other_settings_are_saved_after_a_switch_was_turned_off_by_hand() {
    let fx = fixture();
    let core = revoked(&fx).await;
    off_by_hand(&fx, "remote_push");
    assert!(kept(&fx)[0][1].is_some());
    set(&core, |settings| settings.remote_keep_awake = false);
    only_keys(&fx, 1, "it is off");
}

/// Has one that does not keep house arrive once what is kept is over by what `ends` it.
async fn deletes_beside_the_house(
    (what, arrives): Arrives,
    why: &str,
    ends: impl FnOnce(&Fixture),
) {
    let fx = fixture();
    let _house = revoked(&fx).await;
    ends(&fx);
    let second = beside(&fx);
    arrives(&second);
    assert!(!second.house_here());
    only_keys(&fx, 1, &format!("{why}, and one {what}"));
}

#[tokio::test]
async fn one_that_does_not_keep_house_deletes_what_is_over_as_it_arrives() {
    for arrives in ARRIVES {
        deletes_beside_the_house(arrives, "its time is up", is_over).await;
    }
    for (arrives, switch) in ARRIVES
        .iter()
        .flat_map(|arrives| SWITCHES.map(|switch| (arrives, switch)))
    {
        deletes_beside_the_house(*arrives, switch, |fx| off_by_hand(fx, switch)).await;
    }
}

#[tokio::test]
async fn one_that_begins_to_keep_house_deletes_it_as_it_arrives() {
    for (what, arrives) in ARRIVES {
        let fx = fixture();
        drop(revoked(&fx).await);
        is_over(&fx);
        let next = beside(&fx);
        arrives(&next);
        assert!(next.house_here());
        only_keys(&fx, 1, what);
    }
}

#[tokio::test]
async fn what_is_still_to_be_told_stays_and_only_the_house_sends_it() {
    for (what, arrives) in ARRIVES {
        let fx = fixture();
        let house = revoked(&fx).await;
        let (now, before) = (PhonePushTime::now(), kept(&fx));
        let second = beside(&fx);
        arrives(&second);
        assert_eq!(kept(&fx), before, "{what}");
        nothing(&second, now);
        assert_eq!(kept(&fx), before, "{what}");
        last(&house, now);
    }
}

/// The settings of `fx` in ways in which nobody can tell what they say.
fn unreadable(fx: &Fixture) -> [Vec<u8>; 3] {
    let sound = std::fs::read_to_string(fx.paths.settings()).expect("reads");
    let on = "remote_push = true";
    assert!(sound.contains(on));
    [
        b"\xff\xfe".to_vec(),
        format!("{sound}\nremote_push =").into_bytes(),
        sound.replace(on, "remote_push = 1").into_bytes(),
    ]
}

/// Has others arrive while the settings cannot be read, and sees that they delete nothing.
fn deletes_nothing_unread(fx: &Fixture, (what, arrives): Arrives) {
    let before = kept(fx);
    for broken in unreadable(fx) {
        std::fs::write(fx.paths.settings(), broken).expect("writes");
        arrives(&beside(fx));
        assert_eq!(kept(fx), before, "{what}");
    }
}

/// Nobody turned a switch off then. What is over by its time goes all the same.
#[tokio::test]
async fn settings_that_cannot_be_read_have_it_deleted_by_its_time_alone() {
    for (what, arrives) in ARRIVES {
        let fx = fixture();
        let _house = revoked(&fx).await;
        deletes_nothing_unread(&fx, (what, arrives));
        is_over(&fx);
        arrives(&beside(&fx));
        only_keys(&fx, 1, what);
    }
}

#[tokio::test]
async fn that_it_cannot_be_deleted_stops_neither_the_start_nor_the_saving_of_settings() {
    let refuses = "CREATE TRIGGER refuses BEFORE UPDATE ON phone_apps_revoked \
                   BEGIN SELECT RAISE(ABORT, 'the disk is full'); END";
    let gone = "ALTER TABLE phone_apps_revoked RENAME TO elsewhere";
    for broken in [refuses, gone] {
        let fx = fixture();
        let house = revoked(&fx).await;
        db(&fx).execute_batch(broken).expect("writes");
        turn(&house, [true, true, false]);
        assert!(!house.settings().expect("reads").remote_push);
        arrives_in_each_way(&beside(&fx));
        drop(house);
        let next = beside(&fx);
        next.arrive().expect("arrives");
        assert!(next.house_here());
    }
}

/// Has another arrive while somebody writes, who has the lock that only one can have. Whoever wants it
/// too waits for five seconds.
fn arrives_without_writing(fx: &Fixture) {
    let writes = db(fx);
    writes.execute_batch("BEGIN IMMEDIATE").expect("begins");
    let began = Instant::now();
    arrives_in_each_way(&beside(fx));
    assert!(began.elapsed() < Duration::from_secs(4), "nobody waited");
    writes.execute_batch("ROLLBACK").expect("ends");
}

#[tokio::test]
async fn while_nothing_is_kept_nobody_who_arrives_writes() {
    let fx = fixture();
    let house = sending(&fx).await;
    arrives_without_writing(&fx);
    // A phone that got no notices leaves its key alone.
    house.phone_push_end(&host(&house), &PIXEL.0).expect("ends");
    revoke(&house, the_phone(&house));
    only_keys(&fx, 1, "it got none");
    arrives_without_writing(&fx);
}
