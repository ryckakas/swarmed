//! What a `commit` or `push` hook, and the git that goes on after it, inherits of git's own
//! environment.
//!
//! - **A hook has none of git's variables but one.** Git sets `GIT_DIR` and others for the hooks
//!   it runs in a linked worktree, which every task's is, and a Swarmed can itself be started from
//!   one. A test suite that makes repositories of its own would then write into the task's. So
//!   what `git rev-parse --local-env-vars` lists is taken out, with the editor and the programs'
//!   folder git sets for its hooks, and the configuration given in `GIT_CONFIG_KEY_n` and
//!   `GIT_CONFIG_VALUE_n`.
//! - **The one is `GIT_INDEX_FILE`,** for an agent's `git commit -a` or a commit of named files.
//!   Git makes such a commit from an index of its own, and only that one says what is about to
//!   be committed: without it a hook that looks at staged files would find none, and pass. It is
//!   put back for those alone (`Core::publish_hook_job`), as git gives it to its own
//!   `pre-commit`. The other side of that, as with git's, is that a hook that makes a repository
//!   of its own has to `unset GIT_INDEX_FILE` first, or it writes into the task's commit.
//! - **Swarmed's hook runs once.** An agent's git runs the hooks through such pairs too, with
//!   Swarmed's last, and [`CONFIG_BEFORE`] says how many there were before them. A Swarmed that an
//!   agent started, as `swarmed task push` in its shell, runs the hook itself: the git it runs
//!   after it, and the hook, have the count set back to that ([`config_set_back`]), or git would
//!   run it a second time ([`config_added`] is what an agent is given). The pairs before Swarmed's
//!   are the user's own, and stay, also in the hook: git refuses to run with a count of pairs that
//!   are not there.

use std::path::Path;

use crate::error::Result;
use crate::git;
use crate::hooks::Inherited;

/// The variable that says how many `GIT_CONFIG_KEY_n` pairs an agent's environment had before
/// Swarmed added its own.
pub(crate) const CONFIG_BEFORE: &str = "SWARMED_GIT_CONFIG_BEFORE";

/// The variable that says how many pairs git reads.
const CONFIG_COUNT: &str = "GIT_CONFIG_COUNT";

/// What the variables of a pair begin with, before its number.
const KEY: &str = "GIT_CONFIG_KEY_";
const VALUE: &str = "GIT_CONFIG_VALUE_";

/// What git sets for its hooks beside what `git rev-parse --local-env-vars` lists.
const SET_FOR_HOOKS: [&str; 2] = ["GIT_EDITOR", "GIT_EXEC_PATH"];

/// What takes Swarmed's hooks out of the environment this process hands a git, when it was
/// itself started with them: nothing when it was not.
pub(crate) fn config_set_back() -> Vec<Inherited> {
    set_back_to(config_before())
}

/// Adds `pairs` of git configuration to `env`, what an agent is started with on top of this
/// process's own variables: after those the agent would have without them, whose number is
/// noted with them ([`CONFIG_BEFORE`]).
pub(crate) fn config_added(env: &mut Vec<(String, String)>, pairs: &[(&str, String)]) {
    let own = || std::env::var(CONFIG_COUNT).ok()?.trim().parse().ok();
    // Of a Swarmed an agent started, that agent's hooks are none of this one's.
    let inherited = config_before().or_else(own).unwrap_or(0);
    added_after(env, inherited, pairs);
}

/// As [`config_added`], `inherited` being how many pairs this process hands on that are not
/// Swarmed's.
fn added_after(env: &mut Vec<(String, String)>, inherited: usize, pairs: &[(&str, String)]) {
    let count = env.iter().rfind(|(name, _)| name == CONFIG_COUNT);
    let set = count.and_then(|(_, count)| count.trim().parse().ok());
    let before: usize = set.unwrap_or(inherited);
    env.retain(|(name, _)| {
        let replaced = pair_number(name).is_some_and(|number| number >= before);
        !replaced && name != CONFIG_COUNT && name != CONFIG_BEFORE
    });
    for (number, (key, value)) in (before..).zip(pairs) {
        env.push((format!("{KEY}{number}"), (*key).to_string()));
        env.push((format!("{VALUE}{number}"), value.clone()));
    }
    let count = before + pairs.len();
    env.push((CONFIG_COUNT.to_string(), count.to_string()));
    env.push((CONFIG_BEFORE.to_string(), before.to_string()));
}

/// What takes git's own variables out of the environment a hook run in `worktree` inherits, all
/// of them.
pub(super) async fn without_gits(worktree: &Path) -> Result<Vec<Inherited>> {
    let local = git::git(worktree, &["rev-parse", "--local-env-vars"]).await?;
    let own = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned());
    Ok(taken_out(&local, own, config_before()))
}

/// How many pairs there were before Swarmed's, if this process has Swarmed's.
fn config_before() -> Option<usize> {
    std::env::var(CONFIG_BEFORE).ok()?.trim().parse().ok()
}

fn set_back_to(before: Option<usize>) -> Vec<Inherited> {
    let Some(before) = before else {
        return vec![];
    };
    vec![
        (CONFIG_COUNT.to_string(), Some(before.to_string())),
        (CONFIG_BEFORE.to_string(), None),
    ]
}

/// The changes that take out what git `local`ly has, one name a line, and what else it sets for
/// a hook, from the variables named `own`; the first `before` pairs stay.
fn taken_out(
    local: &str,
    own: impl Iterator<Item = String>,
    before: Option<usize>,
) -> Vec<Inherited> {
    let stays = |number: usize| before.is_some_and(|before| number < before);
    let pairs = own.filter(|name| pair_number(name).is_some_and(|number| !stays(number)));
    let named = local.lines().chain(SET_FOR_HOOKS).map(str::to_string);
    let mut changes: Vec<Inherited> = named.chain(pairs).map(|name| (name, None)).collect();
    changes.extend(set_back_to(before));
    changes
}

/// Which pair the variable `name` is of, if it is of one.
fn pair_number(name: &str) -> Option<usize> {
    let number = name.strip_prefix(KEY).or_else(|| name.strip_prefix(VALUE));
    number?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAIRS: [&str; 6] = [
        "GIT_CONFIG_KEY_0",
        "GIT_CONFIG_VALUE_0",
        "GIT_CONFIG_KEY_1",
        "GIT_CONFIG_VALUE_1",
        "GIT_AUTHOR_NAME",
        "PATH",
    ];

    fn changes(before: Option<usize>) -> Vec<Inherited> {
        let own = PAIRS.into_iter().map(str::to_string);
        taken_out("GIT_DIR\nGIT_CONFIG_COUNT", own, before)
    }

    /// What becomes of `name` in the end, if anything does.
    fn last(changes: &[Inherited], name: &str) -> Option<Inherited> {
        let mut last_first = changes.iter().rev();
        last_first.find(|(changed, _)| changed == name).cloned()
    }

    fn gone(name: &str) -> Inherited {
        (name.to_string(), None)
    }

    fn set(name: &str, value: &str) -> Inherited {
        (name.to_string(), Some(value.to_string()))
    }

    #[test]
    fn a_hook_has_none_of_gits_variables_and_the_rest_as_it_was() {
        let changes = changes(None);
        for name in ["GIT_DIR", "GIT_CONFIG_COUNT", "GIT_EDITOR", "GIT_EXEC_PATH"] {
            assert_eq!(last(&changes, name), Some(gone(name)), "{name}");
        }
        assert_eq!(
            last(&changes, "GIT_CONFIG_KEY_0"),
            Some(gone("GIT_CONFIG_KEY_0"))
        );
        assert_eq!(
            last(&changes, "GIT_CONFIG_VALUE_1"),
            Some(gone("GIT_CONFIG_VALUE_1"))
        );
        // Who commits is the user's to say, and no part of which repository it is.
        assert_eq!(last(&changes, "GIT_AUTHOR_NAME"), None);
        assert_eq!(last(&changes, "PATH"), None);
    }

    #[test]
    fn an_agent_is_given_pairs_after_those_it_would_have_anyway() {
        let pairs = [("core.hooksPath", "/run".to_string())];
        let added = |env: &[(&str, &str)], inherited: usize| {
            let own = |(name, value): &(&str, &str)| ((*name).to_string(), (*value).to_string());
            let mut env: Vec<(String, String)> = env.iter().map(own).collect();
            added_after(&mut env, inherited, &pairs);
            let all = env.iter().map(|(name, value)| format!("{name}={value}"));
            all.collect::<Vec<_>>()
        };
        let given = |number: usize| {
            [
                format!("GIT_CONFIG_KEY_{number}=core.hooksPath"),
                format!("GIT_CONFIG_VALUE_{number}=/run"),
                format!("GIT_CONFIG_COUNT={}", number + 1),
                format!("SWARMED_GIT_CONFIG_BEFORE={number}"),
            ]
        };
        assert_eq!(added(&[], 0), given(0));
        // The user's own, that Swarmed was started with.
        assert_eq!(added(&[], 2), given(2));
        // The task's environment's own, which hold in place of those.
        let own = [
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_CONFIG_KEY_0", "user.name"),
            ("GIT_CONFIG_VALUE_0", "One"),
            ("GIT_CONFIG_KEY_1", "never.read"),
        ];
        let kept = ["GIT_CONFIG_KEY_0=user.name", "GIT_CONFIG_VALUE_0=One"].map(str::to_string);
        assert_eq!(added(&own, 2), [&kept[..], &given(1)[..]].concat());
    }

    #[test]
    fn a_swarmed_an_agent_started_hands_on_only_the_pairs_before_its_own() {
        let changes = changes(Some(1));
        assert_eq!(
            last(&changes, "GIT_CONFIG_COUNT"),
            Some(set("GIT_CONFIG_COUNT", "1"))
        );
        assert_eq!(last(&changes, "GIT_CONFIG_KEY_0"), None);
        assert_eq!(last(&changes, "GIT_CONFIG_VALUE_0"), None);
        assert_eq!(
            last(&changes, "GIT_CONFIG_KEY_1"),
            Some(gone("GIT_CONFIG_KEY_1"))
        );
        assert_eq!(last(&changes, CONFIG_BEFORE), Some(gone(CONFIG_BEFORE)));

        let set_back = set_back_to(Some(0));
        assert_eq!(
            last(&set_back, "GIT_CONFIG_COUNT"),
            Some(set("GIT_CONFIG_COUNT", "0"))
        );
        assert_eq!(set_back_to(None), []);
    }
}
