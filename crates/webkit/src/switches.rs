use std::panic::AssertUnwindSafe;

use objc2::exception::catch;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Sel};
use objc2::{ClassType, msg_send, sel};
use objc2_foundation::{NSArray, NSString};
use objc2_web_kit::{WKPreferences, WKWebView};
use tauri::webview::PlatformWebview;
use tauri::{Runtime, Webview};

/// The features that are turned off, by `WebKit`'s keys for them.
pub const SWITCHES: [&str; 2] = ["PeerConnectionEnabled", "LinkPreconnect"];

/// Turns [`SWITCHES`] off in `webview`, for its page and every frame in it.
///
/// It takes the web view as Tauri has it, and never a pointer: only Tauri knows whether that is
/// still there.
pub fn keep_in<R: Runtime>(webview: &Webview<R>) {
    // A web view that is gone by now shows nothing.
    webview
        .with_webview(|webview| {
            let Some(preferences) = preferences(&webview) else {
                return;
            };
            for key in SWITCHES {
                turn_off(&preferences, key);
            }
        })
        .ok();
}

/// Turns the feature `key` off in `preferences`, or does nothing where this macOS has no such
/// feature, no way to turn one off, or refuses it.
///
/// An exception of `WebKit`'s is caught only where a panic unwinds, as it does in every build of
/// the app: with `panic = "abort"` it would end the app all the same.
pub fn turn_off(preferences: &WKPreferences, key: &str) {
    // Nothing of ours is changed in there that could be left half done, and what `WebKit` left of
    // the settings is for the page to look at.
    catch(AssertUnwindSafe(|| set_off(preferences, key))).ok();
}

/// Turns the feature `key` off in `preferences`. `WebKit` can raise an exception out of this.
fn set_off(preferences: &WKPreferences, key: &str) {
    let set = sel!(_setEnabled:forFeature:);
    let there = WKPreferences::class().verify_sel::<(Bool, *mut AnyObject), ()>(set);
    let (Ok(()), Some(feature)) = (there, feature(key)) else {
        return;
    };
    #[expect(unsafe_code, reason = "no binding has this call of WebKit's")]
    // SAFETY: the class was asked just now: it has this method, which takes a `BOOL` and an object
    // and gives nothing. The object is one of the list that WebKit gives out to be handed back here.
    let () = unsafe { msg_send![preferences, _setEnabled: Bool::NO, forFeature: &*feature] };
}

/// The settings of the web view that Tauri hands to a closure on the main thread.
#[expect(unsafe_code, reason = "Tauri gives the web view as a pointer")]
fn preferences(webview: &PlatformWebview) -> Option<Retained<WKPreferences>> {
    // SAFETY: Tauri says that this is the window's `WKWebView`, and holds it for as long as the
    // closure runs that it lent `webview` to. That is longer than this function.
    let view = unsafe { webview.inner().cast::<WKWebView>().as_ref() }?;
    // SAFETY: both are plain getters of WebKit's public interface, called on the main thread,
    // where Tauri runs the closure.
    Some(unsafe { view.configuration().preferences() })
}

/// The feature that `WebKit` lists under `key`.
fn feature(key: &str) -> Option<Retained<AnyObject>> {
    let list = given(WKPreferences::class().as_ref(), sel!(_features))?;
    let list = list.downcast::<NSArray>().ok()?;
    list.iter().find(|feature| {
        given(feature, sel!(key))
            .and_then(|found| found.downcast::<NSString>().ok())
            .is_some_and(|found| found.to_string() == key)
    })
}

/// What `object` gives for `getter`, if it has it and gives an object.
fn given(object: &AnyObject, getter: Sel) -> Option<Retained<AnyObject>> {
    object
        .class()
        .verify_sel::<(), *mut AnyObject>(getter)
        .ok()?;
    #[expect(unsafe_code, reason = "no binding has these calls of WebKit's")]
    // SAFETY: the object's class was asked just now: it has this method, which takes nothing and
    // gives an object. Neither getter hands over what the caller would have to let go.
    unsafe {
        msg_send![object, performSelector: getter]
    }
}
