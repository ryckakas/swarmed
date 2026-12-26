//! What both ways in share: the server for browsers (`server.rs`) and the phone app's (`phone/`).
//!
//! - **Made once,** as Swarmed begins to follow whether it is to let devices in (`follow_both` in
//!   `lib.rs`), and there until it quits. So a device keeps what it was handed while the server for
//!   browsers listens anew, as when its port changes, and what one way in does the other knows of.
//! - **What a device asks for is answered here,** the same for both: a file of the UI, the list of
//!   what is served, and a command run. How a request comes and how its answer goes are each way's
//!   own, as is who may ask at all: whoever calls this has made sure of that.
//! - **One thread for the commands whose order matters** (`ordered.rs`), so that they keep it
//!   between a browser and a phone too. It starts with the first server that listens, not before:
//!   while nobody is let in, nothing runs.
//! - **A hook's lines go to every event stream,** whichever way in it is of (`events.rs`).
//! - **The UI's files and their fingerprint** ([`Assets::fingerprint`]), which is read once: the
//!   files are part of the program, so they stay the same for as long as it runs. Their compressed
//!   copies are made once for both (`compress.rs`).
//! - **Agents' documents** that were handed out for a frame (`views.rs`).
//! - **What each device pressed** (`presses.rs`), so that nothing pressed is done twice.

use std::sync::{Arc, OnceLock, Weak};

use bytes::Bytes;
use serde_json::{Value, json};
use swarmed_core::Core;
use tokio::sync::broadcast;

use crate::Assets;
use crate::caller::Caller;
use crate::compress::Copies;
use crate::events::HookLine;
use crate::ordered::Ordered;
use crate::presses::{self, Presses};
use crate::server::{Hooks, MAX_BODY_BYTES};
use crate::table::{self, Answer, Command, Refusal};
use crate::views::Documents;

/// How many hook lines wait for a slow event stream before the oldest are dropped.
const HOOK_LINES_KEPT: usize = 256;

/// What both ways in share.
pub(crate) struct Desk {
    core: Weak<Core>,
    assets: Arc<dyn Assets>,
    /// The fingerprint of `assets`.
    ui: Option<String>,
    /// The files of `assets` compressed, each once.
    copies: Copies,
    documents: Documents,
    ordered: OnceLock<Ordered>,
    hooks: Hooks,
    presses: Arc<Presses>,
}

/// One of the UI's files, as it was just read.
pub(crate) struct UiFile {
    /// Its path among the files, without a leading slash.
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) mime: String,
}

impl Desk {
    pub(crate) fn new(core: Weak<Core>, assets: Arc<dyn Assets>) -> Self {
        Self::remembering(core, assets, presses::Limits::default())
    }

    /// The same, remembering presses as far as `limits` say.
    pub(crate) fn remembering(
        core: Weak<Core>,
        assets: Arc<dyn Assets>,
        limits: presses::Limits,
    ) -> Self {
        Self {
            core,
            ui: assets.fingerprint(),
            assets,
            copies: Copies::default(),
            documents: Documents::default(),
            ordered: OnceLock::new(),
            hooks: broadcast::channel(HOOK_LINES_KEPT).0,
            presses: Arc::new(Presses::new(limits)),
        }
    }

    pub(crate) const fn core(&self) -> &Weak<Core> {
        &self.core
    }

    /// The fingerprint of the UI's files, or none when they came without one.
    pub(crate) fn ui(&self) -> Option<&str> {
        self.ui.as_deref()
    }

    /// The documents handed out for a frame.
    pub(crate) const fn documents(&self) -> &Documents {
        &self.documents
    }

    /// What each device pressed.
    pub(crate) const fn presses(&self) -> &Arc<Presses> {
        &self.presses
    }

    /// Hears every line a task's hook prints from now on.
    pub(crate) fn hook_lines(&self) -> broadcast::Receiver<HookLine> {
        self.hooks.subscribe()
    }

    /// The UI's file at `path`, as a page asks for it: with a leading slash, which alone is the
    /// root page. None for a path that has no file, or that no file could have.
    pub(crate) fn file(&self, path: &str) -> Option<UiFile> {
        let path = path.trim_start_matches('/');
        let path = if path.is_empty() { "index.html" } else { path };
        let (bytes, mime) = asset_path(path).then(|| self.assets.get(path)).flatten()?;
        Some(UiFile {
            path: path.to_owned(),
            bytes,
            mime,
        })
    }

    /// `bytes`, the UI's file at `path` as it was just read, in gzip; none if that failed.
    pub(crate) async fn packed(&self, path: &str, bytes: Bytes) -> Option<Bytes> {
        self.copies.gzipped(path, bytes).await
    }

    /// What `GET /api` says to `caller`: the version, each command served to it with whether it
    /// runs in order, and the largest body a call may have, `max_body_bytes`, so that the window
    /// refuses a larger one in words before it sends it: a body said to be longer is refused
    /// unread, and the browser may lose that answer. `ui` is the fingerprint of the UI's files,
    /// `null` without one, by which a page still open from before an update knows it is an old
    /// one. `run` is the name a press gives of this run, `null` if there is none.
    ///
    /// Where agents' views are is for the way in to add.
    pub(crate) fn listing(&self, caller: Caller) -> Value {
        let commands: Vec<Value> = table::offered(caller.shells())
            .map(|command| json!({ "name": command.name, "ordered": command.ordered() }))
            .collect();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "commands": commands,
            "max_body_bytes": MAX_BODY_BYTES,
            "ui": self.ui(),
            "run": self.presses.run(),
        })
    }

    /// The thread the ordered commands run on, started if it does not run yet.
    pub(crate) fn ordered(&self) -> std::io::Result<&Ordered> {
        if let Some(ordered) = self.ordered.get() {
            return Ok(ordered);
        }
        let started = Ordered::start()?;
        // Of two started at once, the one that comes second is dropped here, and its thread ends.
        Ok(self.ordered.get_or_init(|| started))
    }

    /// Runs `command` on `core` for `caller`. A document it hands over for a frame is handed out
    /// under an id of ours (`views.rs`).
    pub(crate) async fn run(
        &self,
        core: Arc<Core>,
        command: &'static Command,
        caller: Caller,
        arguments: Value,
    ) -> Answer {
        let failed = || Refusal::failed(command.name);
        let ordered = self.ordered().map_err(|_| failed())?;
        let shell = caller.shells();
        let result = table::run(command, core, ordered, &self.hooks, shell, arguments).await?;
        match command.shows() {
            Some(kind) => {
                let handed = self.documents.handed(caller.device(), kind, result);
                handed.ok_or_else(failed)
            }
            None => Ok(result),
        }
    }
}

/// The command `name`, if it is served to `caller` now, or why not: `404`.
///
/// To a browser, one served only with `remote_shell` on names that setting. A phone is told that
/// such a one is done only on the Mac itself, as either is told of one never served: turning the
/// setting on would change nothing for a phone. Never "open Swarmed there": `swarmed serve` serves
/// with no window to open. All are said apart from a name nobody ever heard.
pub(crate) fn served(name: &str, caller: Caller) -> Result<&'static Command, Refusal> {
    if let Some(command) = table::served(name, caller.shells()) {
        return Ok(command);
    }
    let of_shell = table::of_shell(name);
    let known = of_shell || table::NOT_SERVED.contains(&name);
    let message = match caller {
        _ if !known => format!("There is no command `{name}`."),
        Caller::Browser { .. } if of_shell => format!(
            "`{name}` is served only while the Mac serves terminals and the task's browser \
             too: turn on Terminals and the task's browser in Settings → Remote access there, \
             or set remote_shell = true in settings.toml."
        ),
        Caller::Browser { .. } => format!(
            "`{name}` is not served to a browser elsewhere: it is done only on the Mac itself."
        ),
        Caller::Phone { .. } => {
            format!("`{name}` is not served to a phone: it is done only on the Mac itself.")
        }
    };
    Err(Refusal {
        status: hyper::StatusCode::NOT_FOUND,
        message,
    })
}

/// A command's arguments, from the body of its call: a JSON object, `{}` when there is no body.
/// Else why they are none: `400`.
pub(crate) fn arguments(body: &[u8]) -> Result<Value, Refusal> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(body).map_err(|error| Refusal {
        status: hyper::StatusCode::BAD_REQUEST,
        message: format!("The arguments are not JSON: {error}"),
    })
}

/// Whether `path` can name one of the UI's files: only letters, digits, `.`, `_` and `-`
/// between single slashes, and no `.` or `..` alone. The app's assets are read from the disk in a
/// development build.
fn asset_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_of_the_ui_never_leaves_its_folder() {
        for allowed in ["index.html", "assets/index-Bc1_x.js", "fonts/a.woff2"] {
            assert!(asset_path(allowed), "{allowed}");
        }
        for refused in [
            "../secret",
            "assets/../../x",
            "./index.html",
            "a//b",
            "a/",
            "%2e%2e/x",
            "a\\b",
            "a b",
        ] {
            assert!(!asset_path(refused), "{refused}");
        }
    }
}
