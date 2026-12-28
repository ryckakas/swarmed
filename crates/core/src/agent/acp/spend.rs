//! What an ACP agent's work has cost, as it says it, kept as the running total that a turn's
//! end carries (`AgentEvent::TurnDone::cost_usd`).
//!
//! Agents say it in one of two ways:
//!
//! - **The protocol's:** a `usage_update` with a `cost`, the session's whole cost so far
//!   (OpenCode, just before it answers the prompt). Only US dollars are read: Swarmed converts
//!   no currency, and a cost in another says nothing it can count.
//! - **Grok Build's:** the `costUsdTicks` of the `usage` under the `_meta` of its answer to a
//!   prompt, and of its `turn_completed` for a turn it took up by itself: what that prompt or
//!   turn alone cost, at 10^10 ticks to the dollar. They are added up into the total. Grok
//!   leaves the cost out where the server did not price every call, as on its OAuth and pool
//!   routes, and says `costIsPartial` or `usageIsIncomplete` where some calls are missing.
//!
//! A turn ends with a cost only if what it said covers all of it. One that said nothing, or
//! left some part out, ends with none, never with a cost of nothing, so that analytics can
//! tell the two apart (`analytics.rs`). Grok's amounts of such a turn are left out with it, as
//! Grok leaves out every amount of a bill it priced only in part: added to the total, they
//! would count in the next turn's step from the last total said. Codex, Antigravity and Cursor
//! say no cost at all (tried with codex-acp 2.7.0, agy 1.5.13 and Cursor 2026.11.22).
//!
//! - **A restart goes on from the total stored:** Grok's amounts are added to the session's
//!   last stored total (`SessionSpec::cost_before`), not to nothing. The readers take a total
//!   that went down for one started anew, but one that went up from nothing for a step from
//!   the last, which would leave out what was spent before the restart.
//! - **A total said between turns** moves the total on but prices no turn: an agent may say
//!   one as a conversation opens, which belongs to no turn.
//! - **An agent that says the protocol's total** is read by that alone: Grok's amounts beside
//!   it would count the same work twice.
//! - **A conversation replayed for a take-in** (`replay.rs`) prices no turn, and the last
//!   protocol's total it says is what it had cost before it was taken in (`said_total`): that
//!   total is the conversation's own and goes on across a resume, as one said when a resumed
//!   conversation opens shows. Grok's amounts come only with its answers to prompts, which no
//!   replay has, so its conversations had a cost nobody knows.

use serde_json::Value;

/// Grok Build's ticks to the US dollar.
const TICKS_PER_USD: f64 = 1e10;

/// What the session's work has cost, as its agent says it, and how much of the turn under way
/// it has said.
#[derive(Debug, Default)]
pub(super) struct Spend {
    /// The session's running total in US dollars: as last said, or as added up.
    total: Option<f64>,
    /// The agent says the protocol's running total, which is then the only one read.
    totals: bool,
    /// What the turn under way said of its cost.
    turn: Said,
    /// Grok's amounts for the turn under way, added to the total once it has said all it cost.
    turn_usd: f64,
}

/// How much of what a turn cost it has said.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Said {
    #[default]
    Nothing,
    /// All of it.
    All,
    /// Not all of it: a part was left out, or said in another currency.
    Part,
}

impl Spend {
    /// The spend of a session whose last turn with a cost stored `total`: what the agent's
    /// amounts are added to, so that they go on from it after a restart.
    pub(super) fn after(total: Option<f64>) -> Self {
        Self {
            total,
            ..Self::default()
        }
    }

    /// A `usage_update`: the session's whole cost so far, where it has one. `in_turn` says
    /// whether a turn is under way, which the total then prices.
    pub(super) fn total_said(&mut self, update: &Value, in_turn: bool) {
        let Some(cost) = update.get("cost").filter(|cost| !cost.is_null()) else {
            return;
        };
        self.totals = true;
        let usd = in_usd(cost);
        self.total = usd.or(self.total);
        let said = if usd.is_some() { Said::All } else { Said::Part };
        if in_turn {
            self.turn = said;
        }
    }

    /// Grok Build's `usage` of one prompt, or of a turn it took up by itself: what that cost,
    /// if all of it was priced.
    pub(super) fn usage_said(&mut self, usage: &Value) {
        if self.totals {
            return;
        }
        let Some(usd) = grok_usd(usage) else {
            self.turn = Said::Part;
            return;
        };
        self.turn_usd += usd;
        if self.turn == Said::Nothing {
            self.turn = Said::All;
        }
    }

    /// The running total the agent last said in the protocol's own way, if it said one in US
    /// dollars: what a replayed conversation had cost before it was taken in (`replay.rs`).
    pub(super) fn said_total(&self) -> Option<f64> {
        self.total.filter(|_| self.totals)
    }

    /// The running total a turn ends with, if the turn said all it cost, with Grok's amounts
    /// for it added. The next turn starts with nothing said.
    pub(super) fn turn_ended(&mut self) -> Option<f64> {
        let said = std::mem::take(&mut self.turn);
        let usd = std::mem::take(&mut self.turn_usd);
        if said != Said::All {
            return None;
        }
        if !self.totals {
            self.total = Some(self.total.unwrap_or(0.0) + usd);
        }
        self.total
    }
}

/// The protocol's `cost`, if it is in US dollars. One that names no currency is taken to be.
fn in_usd(cost: &Value) -> Option<f64> {
    let currency = cost.get("currency").and_then(Value::as_str);
    if currency.is_some_and(|currency| !currency.eq_ignore_ascii_case("USD")) {
        return None;
    }
    cost.get("amount").and_then(Value::as_f64)
}

/// What Grok Build's `usage` says it cost in US dollars, if every call in it was priced.
fn grok_usd(usage: &Value) -> Option<f64> {
    let flagged = |key: &str| usage.get(key).and_then(Value::as_bool) == Some(true);
    if flagged("costIsPartial") || flagged("usageIsIncomplete") {
        return None;
    }
    let ticks = usage.get("costUsdTicks").and_then(Value::as_f64)?;
    (ticks >= 0.0).then_some(ticks / TICKS_PER_USD)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn near(one: Option<f64>, other: f64) -> bool {
        one.is_some_and(|one| (one - other).abs() < 1e-12)
    }

    fn update(amount: f64, currency: &str) -> Value {
        json!({ "sessionUpdate": "usage_update", "used": 1, "size": 2,
                "cost": { "amount": amount, "currency": currency } })
    }

    fn grok(ticks: u64) -> Value {
        json!({ "inputTokens": 43015, "outputTokens": 164, "costUsdTicks": ticks })
    }

    #[test]
    fn the_protocol_s_total_is_the_session_s_as_said() {
        let mut spend = Spend::default();
        spend.total_said(&update(0.5, "USD"), true);
        assert!(near(spend.turn_ended(), 0.5));
        spend.total_said(&update(0.75, "usd"), true);
        assert!(near(spend.turn_ended(), 0.75));
        // A subscription that paid for it: a cost of nothing, said.
        let mut covered = Spend::default();
        covered.total_said(&update(0.0, "USD"), true);
        assert_eq!(covered.turn_ended(), Some(0.0));
    }

    #[test]
    fn a_turn_that_says_nothing_of_its_cost_has_none() {
        let mut spend = Spend::default();
        spend.total_said(&update(0.5, "USD"), true);
        assert!(near(spend.turn_ended(), 0.5));
        // Codex says how full the window is, but no cost.
        spend.total_said(
            &json!({ "sessionUpdate": "usage_update", "used": 1, "size": 2 }),
            true,
        );
        spend.total_said(&json!({ "used": 1, "size": 2, "cost": null }), true);
        assert_eq!(spend.turn_ended(), None);
        assert_eq!(Spend::default().turn_ended(), None);
    }

    #[test]
    fn a_cost_in_another_currency_is_not_counted() {
        let mut spend = Spend::default();
        spend.total_said(&update(0.5, "USD"), true);
        assert!(near(spend.turn_ended(), 0.5));
        spend.total_said(&update(3.0, "EUR"), true);
        assert_eq!(spend.turn_ended(), None);
        // Without a currency, as an agent might leave it out, it is taken for dollars.
        spend.total_said(&json!({ "cost": { "amount": 0.9 } }), true);
        assert!(near(spend.turn_ended(), 0.9));
    }

    #[test]
    fn a_total_said_between_turns_prices_none() {
        let mut spend = Spend::default();
        // As a resumed conversation opens, the agent says what it has cost so far.
        spend.total_said(&update(2.0, "USD"), false);
        assert_eq!(spend.turn_ended(), None);
        spend.total_said(&update(2.25, "USD"), true);
        assert!(near(spend.turn_ended(), 2.25));
    }

    #[test]
    fn grok_s_prompts_are_added_up_from_its_ticks() {
        let mut spend = Spend::default();
        // The fixture in `usage.rs`: 532,220,000 ticks.
        spend.usage_said(&grok(532_220_000));
        assert!(near(spend.turn_ended(), 0.053_222));
        spend.usage_said(&grok(10_000_000_000));
        assert!(near(spend.turn_ended(), 1.053_222));
        spend.usage_said(&grok(0));
        assert!(near(spend.turn_ended(), 1.053_222));
    }

    #[test]
    fn grok_s_withheld_or_partial_cost_is_no_cost_but_what_was_priced_counts_on() {
        let mut spend = Spend::default();
        spend.usage_said(&grok(10_000_000_000));
        assert!(near(spend.turn_ended(), 1.0));
        // On an OAuth or pool route the server stamped no cost.
        spend.usage_said(&json!({ "inputTokens": 10, "outputTokens": 1 }));
        assert_eq!(spend.turn_ended(), None);
        let partial = json!({ "costUsdTicks": 5_000_000_000_u64, "costIsPartial": true });
        spend.usage_said(&partial);
        assert_eq!(spend.turn_ended(), None);
        let incomplete = json!({ "costUsdTicks": 5_000_000_000_u64, "usageIsIncomplete": true });
        spend.usage_said(&incomplete);
        assert_eq!(spend.turn_ended(), None);
        // A turn of two prompts, one priced and one not, has no cost, and its priced one is
        // left out with it: the next turn's step from the last total said is its own alone.
        spend.usage_said(&grok(2_500_000_000));
        spend.usage_said(&json!({ "inputTokens": 10, "outputTokens": 1 }));
        assert_eq!(spend.turn_ended(), None);
        spend.usage_said(&grok(2_500_000_000));
        assert!(near(spend.turn_ended(), 1.25));
    }

    #[test]
    fn grok_s_amounts_go_on_from_the_total_stored_before_a_restart() {
        let mut spend = Spend::after(Some(0.05));
        spend.usage_said(&grok(3_000_000_000));
        assert!(near(spend.turn_ended(), 0.35));
        // A turn that says nothing reports nothing, the total stored or not.
        assert_eq!(Spend::after(Some(0.05)).turn_ended(), None);
        // The protocol's total is the agent's own, whatever was stored.
        let mut totals = Spend::after(Some(0.05));
        totals.total_said(&update(0.02, "USD"), true);
        assert!(near(totals.turn_ended(), 0.02));
    }

    #[test]
    fn a_replay_s_last_total_is_what_it_had_cost_before() {
        let mut replayed = Spend::default();
        assert_eq!(replayed.said_total(), None);
        replayed.total_said(&update(0.25, "USD"), false);
        replayed.total_said(&update(0.75, "USD"), false);
        assert!(near(replayed.said_total(), 0.75));
        // One in another currency leaves the last in dollars.
        replayed.total_said(&update(3.0, "EUR"), false);
        assert!(near(replayed.said_total(), 0.75));
        // Grok's amounts are no total said, nor is a total stored before.
        let mut priced = Spend::after(Some(0.05));
        priced.usage_said(&grok(3_000_000_000));
        assert_eq!(priced.said_total(), None);
    }

    #[test]
    fn the_protocol_s_total_wins_over_grok_s_amounts() {
        let mut spend = Spend::default();
        spend.total_said(&update(0.5, "USD"), true);
        spend.usage_said(&grok(10_000_000_000));
        assert!(near(spend.turn_ended(), 0.5));
        spend.usage_said(&json!({ "inputTokens": 10, "outputTokens": 1 }));
        spend.total_said(&update(0.75, "USD"), true);
        assert!(near(spend.turn_ended(), 0.75));
    }
}
