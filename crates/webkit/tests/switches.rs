//! That this macOS has both switches, and that they do what they say, on real settings of a web
//! view.
//!
//! It fails with the first macOS that drops one. The windows are safe there by themselves: every
//! view waits for a press. What is to be done is to find another way to keep them in.
//!
//! macOS 27 is the oldest the switches were tried on. One before it that lacks something of them has
//! dropped nothing, so the test says so and is passed over there. One that has it all is held to it
//! like any other.
//!
//! A program of its own, as such settings belong to the main thread.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    macos::only_one_before_the_first_tried_is_passed_over_for_what_it_lacks();
    macos::what_is_not_there_is_named();
    if let Some(why) = macos::passed_over(macos::version(), &macos::lacks(&SWITCHES)) {
        eprintln!("{why}");
        return;
    }
    macos::both_are_turned_off();
    macos::one_that_nobody_has_is_passed_over();
    macos::one_that_is_refused_leaves_the_other_to_be_turned_off();
}

#[cfg(target_os = "macos")]
use swarmed_webkit::SWITCHES;

#[cfg(target_os = "macos")]
mod macos {
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{
        ClassType, MainThreadMarker, MainThreadOnly, define_class, extern_methods, msg_send, sel,
    };
    use objc2_foundation::{NSArray, NSProcessInfo, NSString};
    use objc2_web_kit::WKPreferences;
    use swarmed_webkit::{SWITCHES, turn_off};

    /// The oldest macOS the switches were tried on: from here on, what is missing was dropped.
    const FIRST_TRIED: isize = 27;

    /// This macOS, by its first two numbers.
    pub(crate) fn version() -> (isize, isize) {
        let version = NSProcessInfo::processInfo().operatingSystemVersion();
        (version.majorVersion, version.minorVersion)
    }

    /// Why the test is passed over on the macOS `version`, which lacks `lacks`; `None` where it has
    /// to pass.
    pub(crate) fn passed_over(version: (isize, isize), lacks: &[String]) -> Option<String> {
        let (major, minor) = version;
        (major < FIRST_TRIED && !lacks.is_empty()).then(|| {
            let lacks = lacks.join(", ");
            format!(
                "Passed over on macOS {major}.{minor}, where WebKit lacks {lacks}: agents' \
                 views wait for a press there, unless both features are off by themselves."
            )
        })
    }

    /// What this macOS lacks of all that is needed to turn `keys` off and to see it: the calls, or
    /// else the features that are not there or not on.
    ///
    /// Asked for first, as the crate does, so that nothing breaks where it is not there.
    pub(crate) fn lacks(keys: &[&str]) -> Vec<String> {
        let class = WKPreferences::class();
        let list = class
            .metaclass()
            .verify_sel::<(), *mut AnyObject>(sel!(_features));
        let read = class.verify_sel::<(*mut AnyObject,), Bool>(sel!(_isEnabledForFeature:));
        let set = class.verify_sel::<(Bool, *mut AnyObject), ()>(sel!(_setEnabled:forFeature:));
        let calls = [
            ("_features", list.is_ok()),
            ("_isEnabledForFeature:", read.is_ok()),
            ("_setEnabled:forFeature:", set.is_ok()),
        ];
        let missing: Vec<String> = calls
            .into_iter()
            .filter(|(_, there)| !there)
            .map(|(call, _)| call.to_owned())
            .collect();
        if !missing.is_empty() {
            return missing;
        }
        let named = |feature: Retained<AnyObject>| {
            let key = feature.class().verify_sel::<(), *mut AnyObject>(sel!(key));
            key.is_ok()
        };
        if !listed().iter().all(named) {
            return vec!["key".to_owned()];
        }
        let on = on(&settings());
        let off = keys.iter().filter(|key| !on.iter().any(|one| one == *key));
        off.map(|key| (*key).to_owned()).collect()
    }

    /// From the first tried on, nothing is passed over, whatever is missing. Before it, only what
    /// lacks something is, and the line says which macOS it is and what it lacks.
    pub(crate) fn only_one_before_the_first_tried_is_passed_over_for_what_it_lacks() {
        let both = SWITCHES.map(str::to_owned);
        for version in [(27, 0), (27, 3), (28, 0), (30, 1)] {
            assert_eq!(passed_over(version, &both), None, "{version:?} has to pass");
        }
        for version in [(14, 7), (15, 0), (26, 9)] {
            assert_eq!(passed_over(version, &[]), None, "{version:?} has it all");
            let why = passed_over(version, &both).expect("it is passed over");
            let (major, minor) = version;
            let named = [&format!("macOS {major}.{minor},"), &both[0], &both[1]];
            let all = named.iter().all(|part| why.contains(*part));
            assert!(all, "the macOS and what it lacks are named in: {why}");
        }
    }

    /// A feature that nobody has is missing on any macOS.
    pub(crate) fn what_is_not_there_is_named() {
        let nobodys = "NobodyHasAFeatureOfThisName";
        assert!(
            !lacks(&[nobodys]).is_empty(),
            "it is not passed off as there"
        );
    }

    /// Settings as a new web view has them.
    #[expect(unsafe_code, reason = "the binding marks every call of WebKit's so")]
    fn settings() -> Retained<WKPreferences> {
        let main = MainThreadMarker::new().expect("a program starts on the main thread");
        // SAFETY: a plain constructor, on the main thread.
        unsafe { WKPreferences::new(main) }
    }

    /// Every feature that `WebKit` lists.
    #[expect(unsafe_code, reason = "no binding has this call of WebKit's")]
    fn listed() -> Retained<NSArray<AnyObject>> {
        // SAFETY: with debug assertions, as tests are built, objc2 checks that a method is there
        // and what it takes and gives, and panics otherwise.
        unsafe { msg_send![WKPreferences::class(), _features] }
    }

    /// Every feature that is on in `settings`, by its key.
    ///
    /// Read without asking first: where a call is gone, this is the test that has to fail.
    #[expect(unsafe_code, reason = "no binding has these calls of WebKit's")]
    fn on(settings: &WKPreferences) -> Vec<String> {
        listed()
            .iter()
            .filter(|feature| {
                // SAFETY: as in `listed`.
                let on: Bool = unsafe { msg_send![settings, _isEnabledForFeature: &**feature] };
                on.as_bool()
            })
            .map(|feature| {
                // SAFETY: as in `listed`.
                let key: Retained<NSString> = unsafe { msg_send![&*feature, key] };
                key.to_string()
            })
            .collect()
    }

    /// What is in `one` and not in `other`.
    fn only(one: &[String], other: &[String]) -> Vec<String> {
        let mut left = one.to_vec();
        left.retain(|key| !other.contains(key));
        left
    }

    /// Each is on at first, or turning it off would show nothing, and off after it, with every
    /// other feature as it was.
    pub(crate) fn both_are_turned_off() {
        let settings = settings();
        for key in SWITCHES {
            let before = on(&settings);
            let there = before.iter().any(|one| one == key);
            assert!(there, "this macOS has no {key} that is on");
            turn_off(&settings, key);
            let after = on(&settings);
            assert_eq!(only(&before, &after), [key], "it is off, and nothing else");
            assert_eq!(only(&after, &before), [""; 0], "nothing is turned on");
        }
    }

    /// Nothing happens for a name that is not in the list, and nothing breaks.
    pub(crate) fn one_that_nobody_has_is_passed_over() {
        let settings = settings();
        let before = on(&settings);
        turn_off(&settings, "NobodyHasAFeatureOfThisName");
        turn_off(&settings, "");
        assert!(on(&settings) == before, "every feature is as it was");
    }

    /// Settings that refuse to have the first of the switches changed, by a real exception.
    #[expect(unsafe_code, reason = "a class of Objective-C's is made here")]
    mod refusing {
        use super::{
            Allocated, AnyObject, Bool, MainThreadOnly, NSArray, NSString, Retained, SWITCHES,
            WKPreferences, define_class, extern_methods, msg_send,
        };

        define_class!(
            // SAFETY: `WebKit` asks nothing of a class made from this one, which has nothing of its
            // own to let go.
            #[unsafe(super(WKPreferences))]
            #[thread_kind = MainThreadOnly]
            #[name = "SwarmedRefusingPreferences"]
            pub(super) struct Refusing;

            impl Refusing {
                // SAFETY: it takes and gives what WebKit's own of this name does.
                #[unsafe(method(_setEnabled:forFeature:))]
                fn set(&self, on: Bool, feature: &AnyObject) {
                    // SAFETY: as in `on`, above.
                    let key: Retained<NSString> = unsafe { msg_send![feature, key] };
                    if key.to_string() == SWITCHES[0] {
                        // There is no first object in a list of none, which it says by raising.
                        NSArray::<AnyObject>::new().objectAtIndex(0);
                    }
                    // SAFETY: what came is handed on as it is.
                    unsafe { msg_send![super(self), _setEnabled: on, forFeature: feature] }
                }
            }
        );

        impl Refusing {
            extern_methods!(
                // SAFETY: `WKPreferences`' own, which makes them as a new web view has them.
                #[unsafe(method(init))]
                #[unsafe(method_family = init)]
                pub(super) fn init(this: Allocated<Self>) -> Retained<Self>;
            );
        }
    }

    /// An exception ends in nothing for the one switch, and the other is turned off after it.
    pub(crate) fn one_that_is_refused_leaves_the_other_to_be_turned_off() {
        let main = MainThreadMarker::new().expect("a program starts on the main thread");
        let settings = refusing::Refusing::init(refusing::Refusing::alloc(main));
        let before = on(&settings);
        turn_off(&settings, SWITCHES[0]);
        assert!(on(&settings) == before, "the first is refused");
        turn_off(&settings, SWITCHES[1]);
        let after = on(&settings);
        assert_eq!(only(&before, &after), [SWITCHES[1]], "the other is off");
        assert_eq!(only(&after, &before), [""; 0], "nothing is turned on");
    }
}
