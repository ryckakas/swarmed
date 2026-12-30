//! Keeping agents' views and MCP apps off the network in every window: beside the policy they are
//! served with, two features of `WebKit`'s are off there (`swarmed-webkit`).
//!
//! It is a plugin since Tauri tells those of every web view, whoever makes it: the main window's,
//! which comes from the configuration, and the sessions' own (`windows.rs`). Whether it worked is
//! not known here. The page in the window looks at itself for that (`ui/src/viewRule.ts`), and the
//! core has every view wait for a press where it did not.

use tauri::Runtime;
use tauri::plugin::{Builder, TauriPlugin};

/// Turns `WebKit`'s switches off in each web view as it is made, before its page has loaded.
#[cfg(target_os = "macos")]
pub(crate) fn switches<R: Runtime>() -> TauriPlugin<R> {
    named()
        .on_webview_ready(|webview| swarmed_webkit::keep_in(&webview))
        .build()
}

/// There is no `WebKit` with these switches elsewhere, so views wait for a press there.
#[cfg(not(target_os = "macos"))]
pub(crate) fn switches<R: Runtime>() -> TauriPlugin<R> {
    named().build()
}

/// The plugin by a name of its own: Tauri keeps only the last one of a name.
fn named<R: Runtime>() -> Builder<R> {
    Builder::new("webkit")
}

#[cfg(test)]
mod tests {
    use tauri::plugin::Plugin;
    use tauri::test::MockRuntime;

    #[test]
    fn it_takes_no_other_plugins_place() {
        let own = super::switches::<MockRuntime>();
        let guard = crate::navigation::guard::<MockRuntime>();
        assert_ne!(own.name(), guard.name());
    }
}
