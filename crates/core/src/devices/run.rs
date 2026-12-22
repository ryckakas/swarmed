//! Running the tools a device is driven with (`simctl`, `open`, the emulator, `adb`), and
//! cutting what a program said to the part worth saying.
//!
//! Each runs with the `PATH` of the user's shell (`shellenv.rs`), with nothing to read, for a
//! time at most, and is ended if it is still there when it is given up on or its caller goes.
//! What it printed is read whole; on a failure, the end of what it said on its error output
//! goes with its exit status.
//!
//! Devices to stop are stopped at once ([`together`]): an emulator can take 40 seconds to close
//! and end, and Swarmed quitting with several running would otherwise wait for each in turn.

use std::pin::Pin;
use std::process::Stdio;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::process::Command;

/// The most of what a tool said that goes with its failure.
const LAST_WORDS: usize = 1_000;

/// Runs `command` for at most `limit`: what it printed, or why not.
pub(super) async fn run_within(mut command: Command, limit: Duration) -> Result<String, String> {
    command
        .env("PATH", crate::shellenv::path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let ran = tokio::time::timeout(limit, command.output()).await;
    let output = ran
        .map_err(|_| "it did not answer in time".to_string())?
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let status = output.status;
    Err(match tail(said.trim(), LAST_WORDS) {
        "" => status.to_string(),
        said => format!("{said} ({status})"),
    })
}

/// Waits for every one of `futures`, run at once on this task: what each gave, in their order.
/// Each is polled again whenever any of them is woken, which is nothing for the handful of
/// devices there are.
pub(super) async fn together<F: Future>(futures: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let mut waiting: Vec<Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
    let mut done: Vec<Option<F::Output>> = waiting.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let left = waiting.iter_mut().zip(&mut done);
        for (future, output) in left.filter(|(_, output)| output.is_none()) {
            polled(future, output, cx);
        }
        if done.iter().all(Option::is_some) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    done.into_iter().flatten().collect()
}

/// Polls `future` once, keeping what it gave in `output` if it is done.
fn polled<F: Future>(
    future: &mut Pin<Box<F>>,
    output: &mut Option<F::Output>,
    cx: &mut Context<'_>,
) {
    if let Poll::Ready(given) = future.as_mut().poll(cx) {
        *output = Some(given);
    }
}

/// The last `most` bytes of `said`, or fewer where that would cut a letter in two.
pub(crate) fn tail(said: &str, most: usize) -> &str {
    let mut from = said.len().saturating_sub(most);
    while !said.is_char_boundary(from) {
        from += 1;
    }
    &said[from..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_of_what_was_said_never_cuts_a_letter() {
        assert_eq!(tail("abcdef", 3), "def");
        assert_eq!(tail("abc", 10), "abc");
        assert_eq!(tail("", 3), "");
        // `é` takes two bytes: the last three of "aéé" start inside the first.
        assert_eq!(tail("aéé", 3), "é");
    }

    async fn waited(millis: u64) -> u64 {
        tokio::time::sleep(Duration::from_millis(millis)).await;
        millis
    }

    #[tokio::test]
    async fn futures_together_take_as_long_as_the_longest_and_keep_their_order() {
        let began = std::time::Instant::now();
        assert_eq!(together([300, 100, 200].map(waited)).await, [300, 100, 200]);
        let took = began.elapsed();
        assert!(took < Duration::from_millis(550), "at once: {took:?}");
        let none: [std::future::Ready<()>; 0] = [];
        assert_eq!(together(none).await, []);
    }

    #[tokio::test]
    async fn a_tool_says_what_it_printed_or_why_not() {
        let mut said = Command::new("sh");
        said.args(["-c", "echo out; echo err >&2"]);
        assert_eq!(
            run_within(said, Duration::from_secs(10)).await,
            Ok("out\n".to_string())
        );
        let mut failed = Command::new("sh");
        failed.args(["-c", "echo why >&2; exit 3"]);
        let reason = run_within(failed, Duration::from_secs(10))
            .await
            .expect_err("fails");
        assert!(reason.starts_with("why ("), "{reason}");
        let mut slow = Command::new("sleep");
        slow.arg("10");
        assert_eq!(
            run_within(slow, Duration::from_millis(50)).await,
            Err("it did not answer in time".to_string())
        );
    }
}
