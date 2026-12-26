//! The thread the commands whose order matters run on, one at a time, in the order they came.
//!
//! In the app, a plain `#[tauri::command]` runs on the main thread, which serves the window:
//! what is typed, sent, queued or answered keeps its order there, and nothing it reaches may
//! spawn with Tokio, since that thread has no runtime (`docs/development/core.md`). This thread
//! is the same for a device elsewhere: a thread of its own, with no runtime, that takes each
//! command as it comes and answers once it has run. It takes them of both ways in (`desk.rs`), so
//! that a browser's and a phone's keep their order too.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;

use tokio::sync::oneshot;

use crate::table::{Answer, Refusal};

/// A command to run, which answers by itself.
type Job = Box<dyn FnOnce() + Send>;

/// The thread the ordered commands run on.
pub(crate) struct Ordered {
    jobs: mpsc::Sender<Job>,
}

impl Ordered {
    /// Starts the thread.
    pub(crate) fn start() -> std::io::Result<Self> {
        let (jobs, taken) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("swarmed-serve-ordered".to_owned())
            .spawn(move || run_each(&taken))?;
        Ok(Self { jobs })
    }

    /// Runs `command` on the thread, after every command handed over before it, and gives its
    /// answer; `failed` says what the caller is told if it panicked. It is handed over at once,
    /// not when the answer is first waited for, so that the order is the order of the calls.
    pub(crate) fn run(
        &self,
        command: impl FnOnce() -> Answer + Send + 'static,
        failed: impl FnOnce() -> Refusal,
    ) -> impl Future<Output = Answer> {
        let (answered, answer) = oneshot::channel();
        let job: Job = Box::new(move || {
            // Whoever called may have gone: nobody to answer is no reason to stop.
            answered.send(command()).ok();
        });
        // Were the thread gone, the job would go, and its sender with it: a failure.
        drop(self.jobs.send(job));
        async move { answer.await.unwrap_or_else(|_| Err(failed())) }
    }
}

/// Runs each job `taken` gives, one at a time, until no sender is left.
fn run_each(taken: &mpsc::Receiver<Job>) {
    for job in taken {
        // A command that panicked has failed alone, and is answered so: its answer's sender
        // went with it. The next is run all the same.
        catch_unwind(AssertUnwindSafe(job)).ok();
    }
}
