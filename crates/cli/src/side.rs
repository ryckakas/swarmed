//! `swarmed session btw`: a side question about a session, answered by its agent from what was
//! said in it, which adds nothing to its conversation; with `--keep`, kept as a fork.

use anyhow::Result;
use clap::Args;
use swarmed_core::{Core, SideTurn};

use crate::{aside, say};

/// What `swarmed session btw` is given.
#[derive(Debug, Args)]
pub(crate) struct SideArgs {
    id: i64,
    /// What to ask about the session.
    question: String,
    /// Keep the question and its answer as a fork of the session, after what was said in it.
    #[arg(long)]
    keep: bool,
}

/// Asks a side question about a session and prints the answer, and with `--keep` the fork it
/// was kept as. Who answered, and on which model, goes to stderr, apart from the answer.
pub(crate) async fn btw(core: &Core, args: SideArgs) -> Result<()> {
    let SideArgs { id, question, keep } = args;
    let answered = core.session_side_question(id, &[], &question).await?;
    aside(&answered_by(&answered.agent, answered.model.as_deref()));
    say(&answered.answer);
    if keep {
        let side = [SideTurn {
            question,
            answer: answered.answer,
        }];
        let fork = core.session_side_keep(id, &side)?;
        say(&format!("session {}\t{}", fork.id, fork.title));
    }
    Ok(())
}

/// Who answered a side question: the agent, and the model unless it was the agent's default.
fn answered_by(agent: &str, model: Option<&str>) -> String {
    match model {
        Some(model) => format!("answered by {agent} on {model}"),
        None => format!("answered by {agent} on its default model"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_answered_is_named_with_the_model_or_the_default() {
        assert_eq!(
            answered_by("claude", Some("haiku")),
            "answered by claude on haiku"
        );
        assert_eq!(
            answered_by("codex", None),
            "answered by codex on its default model"
        );
    }
}
