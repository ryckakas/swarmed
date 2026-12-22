//! A task's Android emulator drawn in the Device pane (#716): its pictures streamed over the
//! emulator's gRPC, and the user's input sent back.

/// The panes shown, by task: each its picture's stream and its input.
#[derive(Debug, Default)]
pub(crate) struct Panes {}

impl crate::Core {
    /// Ends the task's picture stream and input, for an emulator that stops or is forgotten.
    #[allow(dead_code, reason = "a stub until the stop paths call it")]
    pub(crate) fn pane_forget(&self, task: i64) {
        let _: (&Panes, i64) = (&self.devices.panes, task);
    }
}
