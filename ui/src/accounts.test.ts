import { describe, expect, it } from "vitest";
import {
    accountChoice,
    accountNames,
    accountOffered,
    accountOptions,
    accountRoom,
    accountSaid,
    accountSent,
    accountShown,
    defaultFor,
    MAIN_ACCOUNT,
    usageKey,
    usageOf,
    usagesByKey,
} from "./accounts";
import type { Account, AccountUsage } from "./api/types";

const account = (name: string, agent = "claude"): Account => ({
    name,
    agent,
    dir: `/Users/you/.claude-${name}`,
    sign_in: `CLAUDE_CONFIG_DIR=/Users/you/.claude-${name} claude`,
});

const usage = (used: number): AccountUsage => ({
    windows: [
        {
            kind: "five_hour",
            name: "5-hour",
            used,
            resets_at: null,
            status: "allowed",
            heard_at: 1,
            asked: false,
        },
    ],
    extra: null,
    billed: null,
    pays: null,
});

describe("the new-task menu of accounts", () => {
    const accounts = [account("side"), account("work"), account("home", "codex")];
    const names = ["side", "work"];

    it("is offered only for Claude Code, and only once it has an account", () => {
        expect(accountNames(accounts, "claude")).toEqual(names);
        expect(accountOffered(accounts, "claude")).toBe(true);
        expect(accountOffered(accounts, "codex")).toBe(false);
        expect(accountOffered([], "claude")).toBe(false);
        expect(accountOffered([account("home", "codex")], "claude")).toBe(false);
    });

    it("lists the main account first, the repository's default said to be so", () => {
        expect(accountOptions(names, "work")).toEqual([
            [MAIN_ACCOUNT, "Main account"],
            ["side", "side"],
            ["work", "work (default)"],
        ]);
        // With none, or one that is gone, the main account is the default.
        for (const usual of [null, "gone"]) {
            expect(accountOptions(names, usual)[0]).toEqual([
                MAIN_ACCOUNT,
                "Main account (default)",
            ]);
        }
    });

    it("starts on the repository's default and keeps what was picked while it is there", () => {
        expect(accountShown(names, "work", undefined)).toBe("work");
        expect(accountShown(names, null, undefined)).toBe(MAIN_ACCOUNT);
        expect(accountShown(names, "gone", undefined)).toBe(MAIN_ACCOUNT);
        expect(accountShown(names, "work", "side")).toBe("side");
        expect(accountShown(names, "work", MAIN_ACCOUNT)).toBe(MAIN_ACCOUNT);
        expect(accountShown(names, "work", "removed")).toBe("work");
    });

    it("sends what was picked, or the default for nothing picked or a name that is gone", () => {
        expect(accountChoice(names, undefined)).toBe("default");
        expect(accountChoice(names, "removed")).toBe("default");
        expect(accountChoice(names, MAIN_ACCOUNT)).toBe("main");
        expect(accountChoice(names, "side")).toEqual({ named: "side" });
    });

    it("keeps one width whatever it shows, the longest label with the default's mark", () => {
        expect(accountRoom([])).toBe(`${"Main account (default)".length}ch`);
        expect(accountRoom(["work"])).toBe(`${"Main account (default)".length}ch`);
        const long = "a-rather-long-account";
        expect(accountRoom(["work", long])).toBe(`${`${long} (default)`.length}ch`);
    });

    it("shows a repository's default only once it is read, never another's", () => {
        expect(defaultFor(null, "storefront", names)).toBeUndefined();
        const read = { project: "storefront", name: "work" };
        expect(defaultFor(read, "storefront", names)).toBe("work");
        // Read for the repository picked before: not known yet for this one.
        expect(defaultFor(read, "bonsai-lint", names)).toBeUndefined();
        expect(defaultFor({ project: "storefront", name: null }, "storefront", names)).toBeNull();
        // One naming an account that is gone is read again before it is shown.
        expect(defaultFor({ project: "storefront", name: "gone" }, "storefront", names)).toBe(
            undefined,
        );
    });

    it("sends the default for an agent with no accounts, whatever was picked for Claude Code", () => {
        expect(accountSent(accounts, "claude", "side")).toEqual({ named: "side" });
        expect(accountSent(accounts, "claude", MAIN_ACCOUNT)).toBe("main");
        expect(accountSent(accounts, "codex", "side")).toBe("default");
        expect(accountSent(accounts, "codex", MAIN_ACCOUNT)).toBe("default");
        expect(accountSent([], "claude", undefined)).toBe("default");
    });
});

describe("an account's usage", () => {
    it("is kept under the agent alone for the main account, as before there were accounts", () => {
        expect(usageKey("claude", null)).toBe("claude");
        expect(usageKey("claude", "work")).toBe("claude/work");
        expect(usageKey("codex", null)).toBe("codex");
    });

    it("is read for the account asked, never another's", () => {
        const usages = usagesByKey([
            { agent: "claude", account: null, usage: usage(0.1) },
            { agent: "claude", account: "work", usage: usage(0.8) },
            { agent: "codex", account: null, usage: usage(0.3) },
        ]);
        expect(usageOf(usages, "claude", null)).toEqual(usage(0.1));
        expect(usageOf(usages, "claude", "work")).toEqual(usage(0.8));
        expect(usageOf(usages, "codex", null)).toEqual(usage(0.3));
        expect(usageOf(usages, "claude", "side")).toBeNull();
        expect(usageOf(usages, "opencode", null)).toBeNull();
        expect(usageOf(null, "claude", null)).toBeNull();
        // Nothing an object inherits is taken for figures.
        expect(usageOf(usages, "constructor", null)).toBeNull();
    });

    it("names its account, where it is not the main one", () => {
        expect(accountSaid(null)).toBe("");
        expect(accountSaid("work")).toBe("Account work: ");
    });
});
