//! The `limits` command: account figures kept apart by agent, with an explicit refresh option.
//!
//! A plain read starts nothing. `--refresh SESSION_ID` asks that session's reader and waits
//! for its answer, without sending anything to a model. The default remains Claude Code.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use clap::Args;
use swarmed_core::agent::{AgentEvent, Auth};
use swarmed_core::{Core, ExtraUsageHeard, UsageWindow};

use crate::say;

/// Which account to show, and whether the user asked for fresh figures.
#[derive(Debug, Args)]
pub(crate) struct LimitsArgs {
    /// The agent whose account to show. Figures are kept apart by agent.
    #[arg(long, default_value = "claude")]
    agent: String,
    /// Ask this session's reader for fresh figures before printing them. No model turn.
    #[arg(long, value_name = "SESSION_ID")]
    refresh: Option<i64>,
}

pub(crate) async fn run(core: &Core, args: LimitsArgs) -> Result<()> {
    let agent = args.agent.as_str();
    if let Some(id) = args.refresh {
        refresh_usage(core, agent, id).await?;
    }
    let usage = core.agent_usage(agent)?;
    let now = seconds_now();
    if usage.windows.is_empty() && usage.extra.is_none() {
        if agent == "claude" {
            say(
                "no usage heard yet: Claude Code reports it after a turn, and `/usage` asks for it",
            );
        } else {
            say(&format!(
                "no usage heard yet for {agent}: use --refresh SESSION_ID to ask for it"
            ));
        }
        return Ok(());
    }
    for window in &usage.windows {
        say(&window_line(window, now, agent != "claude"));
    }
    if let Some(extra) = &usage.extra {
        say(&extra_line(extra, now));
    }
    if let Some(billed) = usage.billed.filter(|billed| billed.on) {
        say(&format!(
            "billed\tthe latest turn ran on extra usage\theard {}",
            ago(billed.heard_at, now)
        ));
    }
    Ok(())
}

async fn refresh_usage(core: &Core, agent: &str, id: i64) -> Result<()> {
    anyhow::ensure!(
        core.session(id)?.agent == agent,
        "session {id} does not run {agent}"
    );
    let bus = core.subscribe();
    let ask = core.session_usage_refresh(id, Auth::default())?;
    let wait = ask
        .waits_until
        .map_or(0, |until| until.saturating_sub(seconds_now() * 1000));
    let timeout =
        Duration::from_millis(u64::try_from(wait.max(0)).unwrap_or(0)) + Duration::from_secs(30);
    tokio::time::timeout(timeout, await_usage(bus, id))
        .await
        .map_err(|_| anyhow::anyhow!("the usage reader did not answer in time"))?
}

async fn await_usage(
    mut bus: tokio::sync::broadcast::Receiver<swarmed_core::SessionEvent>,
    id: i64,
) -> Result<()> {
    loop {
        let event = bus.recv().await?;
        if event.session_id != id {
            continue;
        }
        match event.event {
            AgentEvent::UsageReadFailed { error } => anyhow::bail!("{error}"),
            AgentEvent::AgentUsage { .. } | AgentEvent::UsageLimits { .. } => return Ok(()),
            _ => {}
        }
    }
}

/// A window: how full it is, when it resets and how old the figure is. One past its reset
/// counts as reset until a report says otherwise, as in the window.
fn window_line(window: &UsageWindow, now: i64, show_remaining: bool) -> String {
    let reset = window.resets_at.is_some_and(|at| at <= now);
    let used = if reset { 0.0 } else { window.used };
    let full = !reset && (window.used >= 1.0 || window.status == "rejected");
    let percent = used * 100.0;
    let figure = match (show_remaining, reset) {
        (true, true) => "refresh for current allowance".to_string(),
        (true, false) => format!("{:.0}% remaining", (100.0 - percent).max(0.0)),
        (false, _) => format!("{percent:.0}%"),
    };
    let mut parts = vec![window.name.clone(), figure];
    if full {
        parts.push("used up".to_string());
    }
    if let Some(at) = window.resets_at {
        parts.push(if reset {
            format!("reset {}", ago(at, now))
        } else {
            format!("resets in {}", span(at - now))
        });
    }
    parts.push(format!("heard {}", ago(window.heard_at, now)));
    parts.join("\t")
}

fn extra_line(extra: &ExtraUsageHeard, now: i64) -> String {
    let spent = money(extra.used, &extra.currency, extra.decimals);
    let cap = extra.limit.map_or_else(
        || "with no cap".to_string(),
        |limit| format!("of {}", money(limit, &extra.currency, extra.decimals)),
    );
    let state = if extra.limit_reached {
        "\tcap reached"
    } else if extra.enabled {
        ""
    } else {
        "\toff"
    };
    format!(
        "extra usage\t{spent} {cap} this month{state}\theard {}",
        ago(extra.heard_at, now)
    )
}

/// An amount in minor units, in its currency: 3871 cents of USD is `38.71 USD`.
fn money(minor: u64, currency: &str, decimals: u32) -> String {
    let Some(unit) = 10_u64.checked_pow(decimals).filter(|_| decimals > 0) else {
        return format!("{minor} {currency}");
    };
    let width = usize::try_from(decimals).unwrap_or(2);
    format!("{}.{:0width$} {currency}", minor / unit, minor % unit)
}

/// How long ago `at` was: `just now`, or `4m ago`, `2h 13m ago`, `5d 3h ago`.
fn ago(at: i64, now: i64) -> String {
    if now - at < 60 {
        "just now".to_string()
    } else {
        format!("{} ago", span(now - at))
    }
}

/// A span of seconds in its two largest units, to the minute.
pub(crate) fn span(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

pub(crate) fn seconds_now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(used: f64, resets_at: Option<i64>) -> UsageWindow {
        UsageWindow {
            kind: "seven_day_fable".to_string(),
            name: "weekly Fable".to_string(),
            used,
            resets_at,
            status: "allowed".to_string(),
            heard_at: 1000,
            asked: true,
        }
    }

    #[test]
    fn a_window_says_how_full_it_is_when_it_resets_and_how_old_that_is() {
        let now = 1000 + 9 * 60;
        let full = window(1.0, Some(now + 5 * 86_400 + 3 * 3600));
        assert_eq!(
            window_line(&full, now, false),
            "weekly Fable\t100%\tused up\tresets in 5d 3h\theard 9m ago"
        );
        let past = window(1.0, Some(now - 2 * 3600));
        assert_eq!(
            window_line(&past, now, false),
            "weekly Fable\t0%\treset 2h 0m ago\theard 9m ago"
        );
        assert_eq!(
            window_line(&window(0.36, None), 1010, false),
            "weekly Fable\t36%\theard just now"
        );
        assert_eq!(
            window_line(&window(0.63, None), 1010, true),
            "weekly Fable\t37% remaining\theard just now"
        );
        assert_eq!(
            window_line(&past, now, true),
            "weekly Fable\trefresh for current allowance\treset 2h 0m ago\theard 9m ago"
        );
    }

    #[test]
    fn money_is_shown_in_its_currency() {
        assert_eq!(money(3871, "USD", 2), "38.71 USD");
        assert_eq!(money(40_005, "EUR", 2), "400.05 EUR");
        assert_eq!(money(1200, "JPY", 0), "1200 JPY");
    }
}
