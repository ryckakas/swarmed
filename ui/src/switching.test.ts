import { describe, expect, it } from "vitest";
import type { AgentEvent } from "./api/types";
import { sentBySelf, switchedFromSaid, switchedSaid, switchFailedSaid } from "./switching";
import { latestLimit, toItems } from "./transcript";
import { wordsFor } from "./wording";

// A session a usage limit stopped, going on on another account (`switching.rs`): what each of
// the two conversations says of it, and where the message that sets the new one going came from.

const words = wordsFor("plain");

const sent = (atReset: boolean): AgentEvent => ({
    type: "user_message",
    text: "Continue where you stopped.",
    at_reset: atReset,
});

describe("a switch to another account", () => {
    it("says where the work went on, or that no account was free", () => {
        const went = { kind: "switched", key: 0, to: 42, account: "work" } as const;
        expect(switchedSaid(went, words)).toBe(
            "The work went on in session 42, on account work. This session is left as it is.",
        );
        const none = { kind: "switched", key: 0, to: null, account: null } as const;
        expect(switchedSaid(none, words)).toMatch(/^No other account was free/);
    });

    it("says in the new session whose work it carries on, and on which account", () => {
        const came = { kind: "switched-from", key: 0, from: 7, account: null } as const;
        expect(switchedFromSaid(came, words)).toBe(
            "A usage limit stopped session 7: its work goes on here, on the main account.",
        );
    });

    it("are items of their own, and mark the message a switch sent, not one at a reset", () => {
        const first = toItems([{ type: "account_switched", to: 9, account: "work" }]);
        expect(first).toEqual([{ kind: "switched", key: 0, to: 9, account: "work" }]);
        const fork = toItems([
            { type: "forked", from: 3 },
            { type: "switched_from", from: 3, account: "work" },
            sent(true),
        ]);
        expect(fork.map((item) => item.kind)).toEqual(["forked", "switched-from", "user"]);
        expect(fork.at(-1)).toMatchObject({ atReset: true, switched: true });
        // A continuation's message elsewhere is one at a reset, and so is a typed one not marked.
        expect(toItems([sent(true)]).at(-1)).not.toHaveProperty("switched");
        const typed = toItems([{ type: "switched_from", from: 3, account: null }, sent(false)]);
        expect(typed.at(-1)).not.toHaveProperty("switched");
        expect(sentBySelf(true)).not.toBe(sentBySelf(false));
    });

    it("takes the offer to go on at the reset away once the work went on elsewhere", () => {
        const refusal: AgentEvent = {
            type: "rate_limit",
            status: "rejected",
            resets_at: Math.floor(Date.now() / 1000) + 600,
            raw: { status: "rejected", rateLimitType: "five_hour" },
        };
        const limited = toItems([sent(false), refusal]);
        expect(latestLimit(limited)).toBe(1);
        const none = toItems([
            sent(false),
            refusal,
            { type: "account_switched", to: null, account: null },
        ]);
        expect(latestLimit(none)).toBe(1);
        const went = toItems([
            sent(false),
            refusal,
            { type: "account_switched", to: 9, account: "work" },
        ]);
        expect(latestLimit(went)).toBeNull();
    });

    it("gives the offer back once the switch did not take", () => {
        const refusal: AgentEvent = {
            type: "rate_limit",
            status: "rejected",
            resets_at: Math.floor(Date.now() / 1000) + 600,
            raw: { status: "rejected", rateLimitType: "five_hour" },
        };
        const failed = toItems([
            sent(false),
            refusal,
            { type: "account_switched", to: 9, account: "alpha" },
            { type: "switch_failed", to: 9, account: "alpha" },
        ]);
        expect(latestLimit(failed)).toBe(1);
        expect(failed.at(-1)).toEqual({ kind: "switch-failed", key: 3, to: 9, account: "alpha" });
    });

    it("says why the work stays where a switch did not take", () => {
        const fork = { kind: "switch-failed", key: 0, to: 9, account: "alpha" } as const;
        expect(switchFailedSaid(fork, words)).toBe(
            "The work did not go on in session 9, on account alpha: its first turn there ended in an error that was no usage limit, as on an account not signed in. The work stays in this session, as it was.",
        );
        const before = { kind: "switch-failed", key: 0, to: null, account: "" } as const;
        expect(switchFailedSaid(before, words)).toBe(
            "Going on with another account failed. The work stays in this session, as it was.",
        );
        const main = { kind: "switch-failed", key: 0, to: null, account: "main" } as const;
        expect(switchFailedSaid(main, words)).toMatch(/failed, on the main account\./);
    });

    it("marks the fork's first message as the switch's whatever stands between", () => {
        const init: AgentEvent = {
            type: "init",
            agent_session_id: "a",
            model: "opus",
            permission_mode: "default",
            api_key_source: "none",
            mcp_servers: [],
            skills: 0,
            slash_commands: [],
        };
        const fork = toItems([
            { type: "forked", from: 3 },
            { type: "switched_from", from: 3, account: "work" },
            init,
            sent(true),
        ]);
        expect(fork.map((item) => item.kind)).toEqual([
            "forked",
            "switched-from",
            "session",
            "user",
        ]);
        expect(fork.at(-1)).toMatchObject({ atReset: true, switched: true });
        // Only the first message since: a later one at a reset is a continuation's.
        const later = toItems([
            { type: "switched_from", from: 3, account: "work" },
            sent(true),
            sent(true),
        ]);
        expect(later.at(-1)).not.toHaveProperty("switched");
    });
});
