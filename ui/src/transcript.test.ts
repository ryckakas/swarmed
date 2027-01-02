import { describe, expect, it } from "vitest";
import type { AgentEvent, RemoteState, SiteAnswer } from "./api/types";
import {
    activity,
    compactedSaid,
    continueOffer,
    fileName,
    type Item,
    imagesOf,
    type LimitItem,
    latestConflicts,
    latestExit,
    latestFailures,
    latestFilesRewind,
    latestLimit,
    latestMerge,
    latestMove,
    mayGoToBackground,
    messageNumber,
    movedSaid,
    permissionDetails,
    planOf,
    sameToolCall,
    shownLines,
    shownTools,
    siteOpen,
    splitFiles,
    summarize,
    toItems,
    toolRunSummary,
    viewUpdatedSaid,
    withFiles,
} from "./transcript";
import { wordsFor } from "./wording";

const toolUse = (id: string, command: string): AgentEvent => ({
    type: "tool_use",
    id,
    name: "Bash",
    input: { command },
});
const toolResult = (id: string, content: string, isError = false): AgentEvent => ({
    type: "tool_result",
    tool_use_id: id,
    content,
    is_error: isError,
});
const request = (requestId: string): AgentEvent => ({
    type: "permission_request",
    request_id: requestId,
    tool_name: "Bash",
    input: { command: "git push" },
    description: null,
});

describe("toItems", () => {
    it("joins a tool result to its call, even with other events in between", () => {
        const items = toItems([
            toolUse("a", "ls"),
            toolUse("b", "pwd"),
            { type: "text", text: "looking" },
            toolResult("b", "/tmp"),
            toolResult("a", "boom", true),
        ]);
        expect(items.map((item) => item.kind)).toEqual(["tool", "tool", "text"]);
        expect(items[0]).toMatchObject({ result: { content: "boom", isError: true } });
        expect(items[1]).toMatchObject({ result: { content: "/tmp", isError: false } });
    });

    it("takes reasoning written into a reply out of it, and shows what the agent thought", () => {
        const items = toItems([
            { type: "thinking", text: "Which file?" },
            {
                type: "text",
                text: "<contemplator>\nauth.rs, by its name.\n</contemplator>\n\n<final_answer>\nIn `auth.rs`.\n</final_answer>",
            },
            { type: "text", text: "No reasoning here." },
        ]);
        expect(items).toEqual([
            { kind: "thinking", key: 0, text: "Which file?" },
            {
                kind: "text",
                key: 1,
                text: "In `auth.rs`.",
                streaming: false,
                thinking: "auth.rs, by its name.",
            },
            { kind: "text", key: 2, text: "No reasoning here.", streaming: false },
        ]);
    });

    it("keeps a proposed change where it was made, and says how it was answered", () => {
        const proposed: AgentEvent = {
            type: "config_proposed",
            request_id: "c1",
            title: "Add this rule for every agent?",
            detail: "never use em dashes",
        };
        const waiting = toItems([proposed, { type: "text", text: "It waits for you." }]);
        expect(waiting[0]).toMatchObject({ kind: "proposal", requestId: "c1", accepted: null });
        // The end of a turn closes permission requests, not proposals.
        const done: AgentEvent = { type: "user_message", text: "thanks" };
        expect(toItems([proposed, done])[0]).toMatchObject({ kind: "proposal", accepted: null });
        const answered = toItems([
            proposed,
            { type: "config_answered", request_id: "c1", accepted: true },
            { type: "config_changed", kind: "rule" },
        ]);
        expect(answered).toHaveLength(1);
        expect(answered[0]).toMatchObject({ kind: "proposal", accepted: true });
    });

    describe("a site an agent's navigation waits on", () => {
        const asked: AgentEvent = {
            type: "site_asked",
            request_id: "w1",
            host: "docs.example.com",
            url: "https://docs.example.com/guide",
            tab: "T1",
            local: false,
        };
        const answer = (to: SiteAnswer): AgentEvent => ({
            type: "site_answered",
            request_id: "w1",
            answer: to,
        });

        it("is open where it was asked, whatever ends a turn, until it is answered", () => {
            const turnEnds: AgentEvent[] = [
                { type: "user_message", text: "go on" },
                {
                    type: "turn_done",
                    is_error: false,
                    result: null,
                    cost_usd: null,
                    duration_ms: null,
                },
            ];
            const items = toItems([asked, ...turnEnds]);
            const site = items.find((item) => item.kind === "site");
            expect(site).toEqual({
                kind: "site",
                key: 0,
                requestId: "w1",
                host: "docs.example.com",
                url: "https://docs.example.com/guide",
                tab: "T1",
                local: false,
                answer: null,
            });
            expect(site?.kind === "site" && siteOpen(site)).toBe(true);
        });

        it("says what came of it once answered, by the user or without them", () => {
            const answers: SiteAnswer[] = [
                "once",
                "task",
                "repository",
                "everywhere",
                "refused",
                "not_answered",
                "gone",
                "nobody_to_ask",
                "setting_off",
            ];
            for (const to of answers) {
                const items = toItems([asked, answer(to)]);
                expect(items, to).toHaveLength(1);
                expect(items[0], to).toMatchObject({ kind: "site", answer: to });
            }
        });

        it("keeps the first answer, draws a question asked twice once, and ignores answers to none", () => {
            const items = toItems([asked, asked, answer("refused"), answer("once")]);
            expect(items).toHaveLength(1);
            expect(items[0]).toMatchObject({ answer: "refused" });
            const stray: AgentEvent = { type: "site_answered", request_id: "x", answer: "once" };
            expect(toItems([stray])).toEqual([]);
        });

        it("keeps each question apart, and whether its host is on the local network", () => {
            const local: AgentEvent = {
                ...asked,
                request_id: "w2",
                host: "192.168.1.20",
                url: "http://192.168.1.20/admin",
                local: true,
            };
            const items = toItems([asked, local, answer("task")]);
            expect(items.map((item) => item.kind === "site" && [item.host, item.answer])).toEqual([
                ["docs.example.com", "task"],
                ["192.168.1.20", null],
            ]);
            expect(items[1]).toMatchObject({ local: true });
        });
    });

    it("keeps the name a secret is asked for by, and no name on any other proposal", () => {
        const asked: AgentEvent = {
            type: "config_proposed",
            request_id: "s1",
            title: "Keep the secret `STRIPE_TEST_KEY` for storefront?",
            detail: "The checkout tests call Stripe in test mode.",
            secret: "STRIPE_TEST_KEY",
        };
        expect(toItems([asked])[0]).toMatchObject({
            kind: "proposal",
            requestId: "s1",
            secret: "STRIPE_TEST_KEY",
            accepted: null,
        });
        const rule: AgentEvent = {
            type: "config_proposed",
            request_id: "c1",
            title: "Add this rule for every agent?",
            detail: "never use em dashes",
        };
        expect(toItems([rule])[0]).toMatchObject({ kind: "proposal", secret: null });
        const kept = toItems([
            asked,
            { type: "config_answered", request_id: "s1", accepted: true },
            { type: "config_changed", kind: "secret" },
        ]);
        expect(kept).toHaveLength(1);
        expect(kept[0]).toMatchObject({ secret: "STRIPE_TEST_KEY", accepted: true });
    });

    it("shows a call without a result yet as running", () => {
        expect(toItems([toolUse("a", "sleep 60")])[0]).toMatchObject({ result: null });
    });

    const answered = (requestId: string, allowed: boolean): AgentEvent => ({
        type: "permission_answered",
        request_id: requestId,
        allowed,
    });
    const kinds = (events: AgentEvent[]) => toItems(events).map((item) => item.kind);

    it("shows a permission request until it is answered, not until some tool finishes", () => {
        const asked = [toolUse("a", "ls"), request("r1"), toolUse("b", "pwd"), request("r2")];
        expect(kinds(asked)).toEqual(["tool", "permission", "tool", "permission"]);

        // The first command finished; the second request still needs its answer.
        const oneDone = [...asked, answered("r1", true), toolResult("a", "ok")];
        expect(kinds(oneDone)).toEqual(["tool", "tool", "permission"]);
        expect(toItems(oneDone)[2]).toMatchObject({ requestId: "r2" });
    });

    it("leaves nothing behind for an allowed request and one line for a denied one", () => {
        const asked = [toolUse("a", "git push"), request("r1")];
        expect(kinds([...asked, answered("r1", true)])).toEqual(["tool"]);
        expect(kinds([...asked, { type: "permission_withdrawn", request_id: "r1" }])).toEqual([
            "tool",
        ]);
        const denied = toItems([...asked, answered("r1", false)]);
        expect(denied[1]).toMatchObject({ kind: "decided", allowed: false, by: null, key: 2 });
    });

    it("treats a request as settled once the turn is over, as old histories need", () => {
        const done: AgentEvent = { type: "turn_done", is_error: false, result: null, cost_usd: 0 };
        expect(kinds([request("r1"), done])).toEqual(["turn"]);
    });

    it("leaves out what is not worth a line", () => {
        const items = toItems([
            { type: "rate_limit", status: "allowed", resets_at: null, raw: {} },
            { type: "exited", code: 0, stderr: "" },
            { type: "exited", code: null, stderr: "" },
            { type: "other", raw: { type: "from_the_future" } },
        ]);
        expect(items).toEqual([]);
    });

    it("reports a failed exit and a reached usage limit", () => {
        const items = toItems([
            { type: "rate_limit", status: "rejected", resets_at: null, raw: {} },
            { type: "exited", code: 1, stderr: "  no such model\n" },
        ]);
        expect(items).toMatchObject([
            { kind: "limit", text: "Usage limit reached.", resetsAt: null },
            {
                kind: "notice",
                tone: "error",
                text: "The agent stopped with exit code 1.\nno such model",
                exited: true,
            },
        ]);
    });

    it("says that the agent was ended by a signal, and offers Go on then too", () => {
        const said = (signal: number, stderr = "") => {
            const items = toItems([{ type: "exited", code: null, stderr, signal }]);
            expect(items).toMatchObject([{ kind: "notice", tone: "error", exited: true }]);
            return items.map((item) => item.kind === "notice" && item.text);
        };
        const fromOutside = "The agent was ended from outside, not by Swarmed.";
        const memory = "The system can do this when memory runs low, and so can another program.";
        expect(said(9)).toEqual([`${fromOutside}\n${memory}`]);
        expect(said(9, " no space\n")).toEqual([`${fromOutside}\n${memory}\nno space`]);
        expect(said(15)).toEqual([fromOutside]);
        expect(said(15, "no space")).toEqual([`${fromOutside}\nno space`]);
        // A crash comes from the agent itself.
        expect(said(6)).toEqual(["The agent was ended by signal 6, not by Swarmed."]);
    });

    it("says no usage report but a turn a limit refused, once, where it stopped", () => {
        const report = (status: string, raw: Record<string, unknown>): AgentEvent => ({
            type: "rate_limit",
            status,
            resets_at: null,
            raw,
        });
        // What session 95 heard on 24 Nov, two windows in turn, with every turn.
        const warning = report("allowed_warning", {
            rateLimitType: "seven_day",
            utilization: 0.99,
        });
        const billed = report("rejected", {
            rateLimitType: "seven_day_overage_included",
            isUsingOverage: true,
        });
        const done: AgentEvent = { type: "turn_done", is_error: false, result: null, cost_usd: 1 };
        expect(kinds([warning, billed, done, warning, billed, done])).toEqual(["turn", "turn"]);
        // Refused, with nothing paying: the turn stops there, and says why, once.
        const refused = report("rejected", { rateLimitType: "five_hour" });
        const failed: AgentEvent = { type: "turn_done", is_error: true, result: null, cost_usd: 1 };
        const said = toItems([warning, refused, refused, failed, refused]).map((item) =>
            item.kind === "limit" ? item.text : item.kind,
        );
        expect(said).toEqual([
            "Usage limit reached (5-hour).",
            "turn",
            "Usage limit reached (5-hour).",
        ]);
    });

    it("keeps on a refused turn's line when every limit that refused it resets", () => {
        const refused = (window: string, resetsAt: number): AgentEvent => ({
            type: "rate_limit",
            status: "rejected",
            resets_at: resetsAt,
            raw: { rateLimitType: window },
        });
        const items = toItems([refused("five_hour", 2_000), refused("seven_day", 9_000)]);
        expect(items).toMatchObject([
            { kind: "limit", text: expect.stringContaining("(5-hour)"), resetsAt: 9_000 },
        ]);
    });

    it("marks the message Swarmed sent by itself when a limit reset", () => {
        const items = toItems([
            { type: "user_message", text: "Continue where you stopped.", at_reset: true },
            { type: "user_message", text: "typed" },
        ]);
        expect(items).toMatchObject([
            { kind: "user", atReset: true },
            { kind: "user", atReset: false },
        ]);
    });

    it("marks the message Swarmed sent when the user chose Go on after an error", () => {
        const items = toItems([
            { type: "user_message", text: "Continue where you stopped.", after_error: true },
            { type: "user_message", text: "typed" },
        ]);
        expect(items).toMatchObject([{ kind: "user", afterError: true }, { kind: "user" }]);
        expect(items[1]).not.toHaveProperty("afterError");
    });

    it("marks a message a schedule sent, and no typed one", () => {
        const scheduled = { schedule: 4, due: 1_800_000_000, late: true };
        const items = toItems([
            { type: "user_message", text: "Run the tests.", scheduled },
            { type: "user_message", text: "typed" },
        ]);
        expect(items).toMatchObject([{ kind: "user", scheduled }, { kind: "user" }]);
        expect(items[1]).not.toHaveProperty("scheduled");
    });

    it("marks a message a watch sent, its prompt as written, and no typed one", () => {
        const watched = {
            watch: 3,
            kind: "issue" as const,
            number: 12,
            url: "https://github.com/o/r/issues/12",
            title: "Login loops",
        };
        const items = toItems([
            { type: "user_message", text: "Fix {{issue.title}}", watched },
            { type: "user_message", text: "typed" },
        ]);
        expect(items).toMatchObject([
            { kind: "user", text: "Fix {{issue.title}}", watched },
            { kind: "user" },
        ]);
        expect(items[1]).not.toHaveProperty("watched");
    });

    it("marks a pull request's news Swarmed sent by itself, and no typed message", () => {
        const pullFix = {
            number: 142,
            url: "https://github.com/o/r/pull/142",
            checks: 2,
            conflicts: true,
            remarks: 1,
        };
        const items = toItems([
            {
                type: "user_message",
                text: "Sent by Swarmed: 2 failed checks, a conflict with its base and 1 review or comment on pull request #142",
                pull_fix: pullFix,
            },
            { type: "user_message", text: "typed" },
        ]);
        expect(items).toMatchObject([
            { kind: "user", pullFix, remote: false, atReset: false },
            { kind: "user", text: "typed" },
        ]);
        expect(items[1]).not.toHaveProperty("pullFix");
    });

    it("describes what a session loaded", () => {
        const [item] = toItems([
            {
                type: "init",
                agent_session_id: "abc",
                model: "claude-haiku-5-5",
                permission_mode: "acceptEdits",
                api_key_source: "none",
                mcp_servers: [
                    { name: "context7", status: "connected" },
                    { name: "postgres", status: "failed" },
                ],
                skills: 89,
                slash_commands: [],
            },
        ]);
        expect(item).toMatchObject({
            login: "subscription",
            mcp: "1 of 2 MCP servers connected",
            skills: 89,
        });
    });
});

describe("a session on another agent", () => {
    it("says how many MCP servers it was given, since nothing reports which connected", () => {
        const [item] = toItems([
            {
                type: "init",
                agent_session_id: "acp-1",
                model: "openrouter/some/model",
                permission_mode: "ask",
                api_key_source: "agent",
                mcp_servers: [
                    { name: "context7", status: "passed" },
                    { name: "files", status: "passed" },
                ],
                skills: 0,
                slash_commands: [],
            },
        ]);
        expect(item).toMatchObject({ login: "agent", mcp: "2 MCP servers passed to the agent" });
    });
});

describe("activity", () => {
    const said: AgentEvent = { type: "user_message", text: "go" };
    const done: AgentEvent = { type: "turn_done", is_error: false, result: null, cost_usd: 0 };
    const earlier = [said, toolUse("old", "ls"), done];

    it("says the agent is starting until it has shown anything this turn", () => {
        expect(activity([...earlier, said])).toBe("Starting");
    });

    it("names the tool that is running, and thinks between steps", () => {
        const running = [...earlier, said, toolUse("a", "npm test")];
        expect(activity(running)).toBe("Running Bash");
        expect(activity([...running, toolResult("a", "ok")])).toBe("Thinking");
        expect(activity([said, { type: "text", text: "On it." }])).toBe("Thinking");
    });

    it("says a reply is being written while its pieces arrive", () => {
        expect(activity([said, { type: "text_delta", text: "Rain" }])).toBe("Writing");
    });

    it("thinks while the pieces are reasoning written into the reply", () => {
        const piece = (text: string): AgentEvent => ({ type: "text_delta", text });
        expect(activity([said, piece("<think>Which file")])).toBe("Thinking");
        expect(activity([said, piece("<think>auth.rs</think>It is in")])).toBe("Writing");
    });
});

describe("summarize", () => {
    it("prefers the argument that says what the call does", () => {
        expect(summarize({ command: "ls", description: "List files" })).toBe("ls");
        expect(summarize({ file_path: "/a/b.ts", content: "…" })).toBe("/a/b.ts");
    });

    it("falls back to compact JSON and shortens long text", () => {
        expect(summarize({ a: 1 })).toBe('{"a":1}');
        expect(summarize({ command: "x".repeat(500) })).toHaveLength(120);
        expect(summarize(null)).toBe("null");
    });
});

describe("permissionDetails", () => {
    it("shows the full request with execution context and affected locations", () => {
        const command = `printf '%s' '${"x".repeat(200)}'`;
        const input = {
            arguments: { command, cwd: "/work" },
            locations: [{ path: "/work/out.txt", line: 1 }],
        };
        expect(permissionDetails(input)).toBe(JSON.stringify(input, null, 2));
    });

    it("identifies empty requests, including older events with empty objects", () => {
        for (const input of [null, undefined, {}, [], "", "  "]) {
            expect(permissionDetails(input)).toBeNull();
        }
        expect(permissionDetails(false)).toBe("false");
        expect(permissionDetails("ls -la")).toBe("ls -la");
    });
});

describe("planOf", () => {
    it("reads the plan an agent presents, and is empty for anything else", () => {
        expect(planOf({ plan: "1. Do it" })).toBe("1. Do it");
        expect(planOf({ plan: 3 })).toBe("");
        expect(planOf(null)).toBe("");
    });

    it("takes a plan of blanks for none, and leaves the blanks of any other", () => {
        for (const plan of ["", "  ", " \n\t\n"]) {
            expect(planOf({ plan })).toBe("");
        }
        expect(planOf({ plan: "\n1. Do it\n" })).toBe("\n1. Do it\n");
    });
});

describe("views handed over by the tool", () => {
    const call = (name: string, input: unknown): AgentEvent => ({
        type: "tool_use",
        id: "v1",
        name,
        input,
    });
    const result: AgentEvent = {
        type: "tool_result",
        tool_use_id: "v1",
        content: "ok",
        is_error: false,
    };

    it("stand for the call that showed them, however the agent made it", () => {
        const script = {
            code: "const H = `<p>hi</p>`; return tools.swarmed.show_html({ html: H });",
        };
        const items = toItems([
            call("execute", script),
            result,
            { type: "view", html: "<p>hi</p>" },
        ]);
        expect(items.map((item) => item.kind)).toEqual(["view"]);
        // Also when the call cannot be read at all: the view is shown, the call stays a call.
        const opaque = toItems([
            call("execute", { code: "tools.swarmed.show_html({ html: build() })" }),
            result,
            { type: "view", html: "<p>built</p>" },
        ]);
        expect(opaque.map((item) => item.kind)).toEqual(["tool", "view"]);
    });

    it("hide no tool call when one of them is empty, and are not drawn then", () => {
        const items = toItems([
            toolUse("t1", "ls"),
            toolResult("t1", "a.txt"),
            { type: "view", html: "" },
            call("mcp__swarmed__show_html", { html: "" }),
        ]);
        expect(items.map((item) => item.kind)).toEqual(["tool", "tool"]);
    });

    it("are not needed for a conversation recorded before they existed", () => {
        const items = toItems([call("mcp__swarmed__show_html", { html: "<p>old</p>" }), result]);
        expect(items.map((item) => item.kind)).toEqual(["tool"]);
    });
});

describe("views kept up to date under an id", () => {
    const show = (id: string, input: Record<string, unknown>): AgentEvent => ({
        type: "tool_use",
        id,
        name: "mcp__swarmed__show_html",
        input,
    });
    const done = (id: string, isError = false): AgentEvent => ({
        type: "tool_result",
        tool_use_id: id,
        content: isError ? "refused" : "ok",
        is_error: isError,
    });
    const shown: AgentEvent = {
        type: "view",
        html: "<p>3 errors</p>",
        id: "sentry",
        title: "Sentry errors",
    };
    const sent = (data: unknown, id = "sentry"): AgentEvent => ({
        type: "view",
        html: "",
        id,
        data,
    });
    const views = (items: Item[]) => items.flatMap((item) => (item.kind === "view" ? [item] : []));
    const updates = (items: Item[]) =>
        items.flatMap((item) => (item.kind === "view_updated" ? [item] : []));

    it("are replaced where they were shown, keeping their key, by new HTML under the id", () => {
        const replaced: AgentEvent = { type: "view", html: "<p>5 errors</p>", id: "sentry" };
        const items = toItems([shown, { type: "text", text: "Later." }, replaced]);
        expect(items.map((item) => item.kind)).toEqual(["view", "text", "view_updated"]);
        expect(views(items)).toEqual([
            {
                kind: "view",
                key: 0,
                html: "<p>5 errors</p>",
                id: "sentry",
                title: "Sentry errors",
                data: null,
                dataKey: null,
            },
        ]);
        expect(updates(items)).toEqual([
            { kind: "view_updated", key: 2, id: "sentry", title: "Sentry errors", of: 0 },
        ]);
    });

    it("are handed data alone without their HTML changing, and new HTML starts it again", () => {
        const items = toItems([shown, sent({ errors: 4 }), sent({ errors: 6 })]);
        expect(views(items)).toMatchObject([
            { key: 0, html: "<p>3 errors</p>", data: { errors: 6 }, dataKey: 2 },
        ]);
        expect(updates(items).map((update) => update.of)).toEqual([0, 0]);
        const again = toItems([
            shown,
            sent({ errors: 4 }),
            { type: "view", html: "<p>new</p>", id: "sentry", title: "Errors", data: { n: 1 } },
        ]);
        expect(views(again)).toMatchObject([
            { key: 0, html: "<p>new</p>", title: "Errors", data: { n: 1 }, dataKey: 2 },
        ]);
        const plain = toItems([
            shown,
            sent({ errors: 4 }),
            { type: "view", html: "<p>x</p>", id: "sentry" },
        ]);
        expect(views(plain)).toMatchObject([{ data: null, dataKey: null }]);
    });

    it("say where each update came, by the view's title or else its id", () => {
        const [update] = updates(toItems([shown, sent(1)]));
        if (!update) {
            throw new Error("no update line");
        }
        expect(viewUpdatedSaid(update, wordsFor("plain"))).toBe("Updated the view: Sentry errors");
        const bare = { ...update, title: null };
        expect(viewUpdatedSaid(bare, wordsFor("plain"))).toBe("Updated the view: sentry");
    });

    it("are new views when shown under an id this conversation has none under", () => {
        const items = toItems([shown, { type: "view", html: "<p>logs</p>", id: "loki" }]);
        expect(views(items).map((view) => [view.key, view.id])).toEqual([
            [0, "sentry"],
            [1, "loki"],
        ]);
        expect(updates(items)).toEqual([]);
    });

    it("say so when data is sent to an id no view is shown under, and go nowhere", () => {
        const items = toItems([sent({ errors: 1 }, "grafana")]);
        expect(items).toEqual([
            { kind: "view_updated", key: 0, id: "grafana", title: null, of: null },
        ]);
        const [update] = updates(items);
        expect(update && viewUpdatedSaid(update, wordsFor("plain"))).toBe(
            "The agent sent data to a view this conversation does not have: grafana",
        );
    });

    it("are forgotten once a rewind took them back, so the id shows a new view after", () => {
        const user = (text: string): AgentEvent => ({ type: "user_message", text });
        const rewound: AgentEvent = { type: "rewound", to: 1, files: false };
        const items = toItems([
            user("one"),
            user("two"),
            shown,
            rewound,
            sent({ errors: 1 }),
            { type: "view", html: "<p>again</p>", id: "sentry" },
        ]);
        expect(items.map((item) => item.kind)).toEqual(["user", "rewound", "view_updated", "view"]);
        expect(updates(items)).toMatchObject([{ of: null }]);
        expect(views(items)).toMatchObject([{ key: 5, html: "<p>again</p>" }]);
        const line = items[1];
        expect(line?.kind === "rewound" && line.dropped.map((item) => item.kind)).toEqual([
            "user",
            "view",
        ]);
    });

    it("go back to what they showed before a rewind that took their updates back", () => {
        const user = (text: string): AgentEvent => ({ type: "user_message", text });
        const before: AgentEvent = { ...shown, data: { errors: 3 } };
        const replaced: AgentEvent = {
            type: "view",
            html: "<p>by release</p>",
            id: "sentry",
            title: "By release",
            data: { releases: 2 },
        };
        const events = [user("one"), before, user("two"), replaced, sent({ releases: 4 })];
        const rewound: AgentEvent = { type: "rewound", to: 1, files: false };
        const items = toItems([...events, rewound, sent({ errors: 7 })]);
        expect(items.map((item) => item.kind)).toEqual(["user", "view", "rewound", "view_updated"]);
        expect(views(items)).toEqual([
            {
                kind: "view",
                key: 1,
                html: "<p>3 errors</p>",
                id: "sentry",
                title: "Sentry errors",
                data: { errors: 7 },
                dataKey: 6,
            },
        ]);
        expect(updates(items)).toEqual([
            { kind: "view_updated", key: 6, id: "sentry", title: "Sentry errors", of: 1 },
        ]);
        // Without a later update, it shows again the data it had before.
        expect(views(toItems([...events, rewound]))).toMatchObject([
            { html: "<p>3 errors</p>", title: "Sentry errors", data: { errors: 3 }, dataKey: 1 },
        ]);
    });

    it("stand for every call that showed or updated them, but not for one that failed", () => {
        const items = toItems([
            show("a", { id: "sentry", html: "<p>3 errors</p>", title: "Sentry errors" }),
            done("a"),
            shown,
            show("b", { id: "sentry", data: { errors: 4 } }),
            done("b"),
            sent({ errors: 4 }),
            show("c", { id: "sentry", data: "not this" }),
            done("c", true),
        ]);
        expect(items.map((item) => item.kind)).toEqual(["view", "view_updated", "tool"]);
        expect(items[2]).toMatchObject({ kind: "tool", id: "c" });
    });

    it("leave views shown without an id, and conversations from before, as they were", () => {
        const items = toItems([
            { type: "view", html: "<p>one</p>" },
            { type: "view", html: "<p>two</p>" },
        ]);
        expect(views(items)).toEqual([
            {
                kind: "view",
                key: 0,
                html: "<p>one</p>",
                id: null,
                title: null,
                data: null,
                dataKey: null,
            },
            {
                kind: "view",
                key: 1,
                html: "<p>two</p>",
                id: null,
                title: null,
                data: null,
                dataKey: null,
            },
        ]);
    });

    it("are being updated while a call sends a view data alone", () => {
        const said: AgentEvent = { type: "user_message", text: "refresh" };
        expect(activity([said, show("d", { id: "sentry", data: { errors: 1 } })])).toBe(
            "Updating a view",
        );
        expect(activity([said, show("e", { id: "sentry", html: "<p>x</p>" })])).toBe(
            "Showing a view",
        );
    });
});

describe("a message from another session", () => {
    it("is shown as that, with its sender, and not as the user's own", () => {
        const left: AgentEvent = {
            type: "user_message",
            text: 'Message from session 4 ("Tests"), another agent session of the same user:\n\nAll green.\nTwo files changed.',
        };
        const own: AgentEvent = { type: "user_message", text: "Message from session 4 is late" };
        const items = toItems([left, own]);
        expect(items[0]).toMatchObject({
            kind: "peer",
            from: 4,
            title: "Tests",
            text: "All green.\nTwo files changed.",
        });
        expect(items[1]).toMatchObject({ kind: "user" });
    });
});

describe("attached files", () => {
    it("are listed under the message and read back from it", () => {
        const files = ["/Users/me/a b.png", "/Users/me/notes.md"];
        const message = withFiles("look at these", files);
        expect(message).toBe(
            "look at these\n\nAttached files:\n- /Users/me/a b.png\n- /Users/me/notes.md",
        );
        expect(splitFiles(message)).toEqual({ text: "look at these", files });
        // Files alone are a message too.
        expect(splitFiles(withFiles("", files))).toEqual({ text: "", files });
        expect(withFiles(" plain ", [])).toBe("plain");
    });

    it("are not read into a message that merely mentions them", () => {
        const prose = "Attached files:\n- one\nand then more words";
        expect(splitFiles(prose)).toEqual({ text: prose, files: [] });
        const inline = "see\nAttached files:\n- /x";
        expect(splitFiles(inline)).toEqual({ text: inline, files: [] });
    });

    it("show on the user\u2019s message in the transcript, by name", () => {
        const [item] = toItems([
            { type: "user_message", text: withFiles("hi", ["/Users/me/a.png"]) },
        ]);
        expect(item).toMatchObject({ kind: "user", text: "hi", files: ["/Users/me/a.png"] });
        expect(fileName("/Users/me/a.png")).toBe("a.png");
        expect(fileName("/Users/me/folder/")).toBe("folder");
    });
});

describe("messageNumber", () => {
    const said = (text: string): AgentEvent => ({ type: "user_message", text });
    const answered = (text: string): AgentEvent => ({ type: "text", text });

    it("counts the messages before an event, whatever else stands between them", () => {
        const events: AgentEvent[] = [
            said("one"),
            answered("first answer"),
            // Only ever shown: the core's list of this session does not hold it.
            { type: "queue", messages: [] },
            { type: "queue", messages: [] },
            said("two"),
            answered("second answer"),
            said("three"),
        ];
        expect(messageNumber(events, 0)).toBe(0);
        expect(messageNumber(events, 4)).toBe(1);
        expect(messageNumber(events, 6)).toBe(2);
    });
});

describe("sameToolCall", () => {
    const input = { command: "ls" };
    const done = (content: string, isError = false) => ({
        id: "t1",
        name: "Bash",
        input,
        result: { content, isError, images: [] },
        moved: false,
    });

    it("takes two results that hold the same for one, though they are two objects", () => {
        expect(sameToolCall(done("a.txt"), done("a.txt"))).toBe(true);
        const events = [toolUse("t1", "ls"), toolResult("t1", "a.txt")];
        const [first, second] = [toItems(events)[0], toItems(events)[0]];
        expect(
            first?.kind === "tool" && second?.kind === "tool" && sameToolCall(first, second),
        ).toBe(true);
    });

    it("tells apart a call that ended, ended otherwise, or has other arguments", () => {
        const running = { id: "t1", name: "Bash", input, result: null, moved: false };
        expect(sameToolCall(running, running)).toBe(true);
        expect(sameToolCall(running, done("a.txt"))).toBe(false);
        expect(sameToolCall(done("a.txt"), done("b.txt"))).toBe(false);
        expect(sameToolCall(done("a.txt"), done("a.txt", true))).toBe(false);
        expect(sameToolCall(done("a.txt"), { ...done("a.txt"), input: { command: "ls" } })).toBe(
            false,
        );
        expect(sameToolCall(done("a.txt"), { ...done("a.txt"), name: "Read" })).toBe(false);
    });

    it("tells apart another call, and one whose work was moved to the background since", () => {
        expect(sameToolCall(done("a.txt"), { ...done("a.txt"), id: "t2" })).toBe(false);
        expect(sameToolCall(done("a.txt"), { ...done("a.txt"), moved: true })).toBe(false);
    });

    it("tells apart a result by the images it returned, and not by their being two lists", () => {
        const shot = (images: string[]) => ({
            ...done("[image]"),
            result: { content: "[image]", isError: false, images },
        });
        expect(sameToolCall(shot(["/a/tool-t1-1.png"]), shot(["/a/tool-t1-1.png"]))).toBe(true);
        expect(sameToolCall(shot(["/a/tool-t1-1.png"]), shot([]))).toBe(false);
        expect(sameToolCall(shot(["/a/tool-t1-1.png"]), shot(["/a/tool-t1-2.png"]))).toBe(false);
    });
});

describe("images a tool returned", () => {
    const shot = (id: string, images: string[]): AgentEvent => ({
        type: "tool_result",
        tool_use_id: id,
        content: images.map(() => "[image]").join("\n"),
        is_error: false,
        images,
    });
    const done: AgentEvent = {
        type: "turn_done",
        is_error: false,
        result: null,
        cost_usd: 0.01,
        duration_ms: null,
    };
    const turn = [
        { type: "user_message", text: "check the page" },
        toolUse("a", "open"),
        shot("a", ["/s/tool-a-1.png", "/s/tool-a-2.png"]),
        toolUse("b", "click"),
        toolResult("b", "clicked"),
        toolUse("c", "screenshot"),
        shot("c", ["/s/tool-c-1.png"]),
        { type: "text", text: "It looks right." },
        done,
    ] satisfies AgentEvent[];

    it("joins them to their call's result, in order, and leaves other results with none", () => {
        const items = toItems(turn);
        expect(items[1]).toMatchObject({
            result: { images: ["/s/tool-a-1.png", "/s/tool-a-2.png"] },
        });
        expect(items[2]).toMatchObject({ result: { images: [] } });
        // A result recorded before images were kept has none.
        const older = toItems([toolUse("a", "ls"), toolResult("a", "[image]")]);
        expect(older[0]).toMatchObject({ result: { content: "[image]", images: [] } });
    });

    it("shows the turn's last image again at the end of its reply, before its line", () => {
        const items = toItems(turn);
        expect(items.map((item) => item.kind).slice(-3)).toEqual(["text", "last-image", "turn"]);
        // Keyed by the result it came in, which has no item of its own.
        expect(items.at(-2)).toEqual({ kind: "last-image", key: 6, path: "/s/tool-c-1.png" });
    });

    it("shows none for a turn whose calls returned none, nor one an earlier turn returned", () => {
        const next = [
            { type: "user_message", text: "and now?" },
            toolUse("d", "ls"),
            toolResult("d", "src"),
            done,
        ] satisfies AgentEvent[];
        const items = toItems([...turn, ...next]);
        expect(items.filter((item) => item.kind === "last-image")).toHaveLength(1);
        const unfinished = toItems(turn.slice(0, -1));
        expect(unfinished.some((item) => item.kind === "last-image")).toBe(false);
    });

    it("keeps them in view with folded calls, and hides them with hidden ones", () => {
        const items = toItems(turn);
        const folded = shownTools(items, "folded");
        expect(folded.map((item) => item.kind)).toEqual([
            "user",
            "tools",
            "text",
            "last-image",
            "turn",
        ]);
        const run = folded[1];
        expect(run?.kind === "tools" && imagesOf(run.calls)).toEqual([
            "/s/tool-a-1.png",
            "/s/tool-a-2.png",
            "/s/tool-c-1.png",
        ]);
        const hidden = shownTools(items, "hidden");
        expect(hidden.map((item) => item.kind)).toEqual(["user", "text", "turn"]);
    });
});

describe("work sent to the background", () => {
    const moved = (id: string, call: string, wasMoved: boolean): AgentEvent => ({
        type: "background",
        task_id: id,
        description: "",
        kind: "local_bash",
        state: "running",
        summary: null,
        tool_use_id: call,
        output_file: null,
        ...(wasMoved ? { moved: true } : {}),
    });

    it("marks the call whose work was moved there, and no other", () => {
        const events = [
            toolUse("t1", "npm run build"),
            toolUse("t2", "npm run dev"),
            moved("b1", "t1", true),
            toolResult("t1", "Command was manually backgrounded by user with ID: b1."),
            // One that started there was never waited on: nothing was moved.
            moved("b2", "t2", false),
        ];
        const calls = toItems(events).flatMap((item) => (item.kind === "tool" ? [item] : []));
        expect(calls.map((call) => [call.id, call.moved])).toEqual([
            ["t1", true],
            ["t2", false],
        ]);
    });

    it("is offered for a command or sub-agent a call still waits on", () => {
        const call = (name: string, input: unknown, ended = false) => ({
            id: "t1",
            name,
            input,
            result: ended ? { content: "", isError: false, images: [] } : null,
            moved: false,
        });
        expect(mayGoToBackground(call("Bash", { command: "npm test" }))).toBe(true);
        expect(mayGoToBackground(call("Agent", { prompt: "Look" }))).toBe(true);
        expect(mayGoToBackground(call("Task", { prompt: "Look" }))).toBe(true);
        // Ended, started in the background, or no work of that kind: nothing to send.
        expect(mayGoToBackground(call("Bash", { command: "ls" }, true))).toBe(false);
        const there = { command: "npm run dev", run_in_background: true };
        expect(mayGoToBackground(call("Bash", there))).toBe(false);
        expect(mayGoToBackground(call("Read", { file_path: "a.txt" }))).toBe(false);
        expect(mayGoToBackground(call("Bash", null))).toBe(true);
    });
});

describe("the agent's own commands", () => {
    const question = {
        question: "Which model should this session run on?",
        header: "Model",
        options: [
            { label: "Default", description: "" },
            { label: "opus", description: "" },
        ],
        multiSelect: false,
    };
    const asked: AgentEvent = {
        type: "command_asked",
        request_id: "model-1",
        command: "model",
        questions: [question],
    };

    it("shows a screen where it was asked for, with what the agent said is on it", () => {
        const sections = [{ title: "Plan limits", rows: [{ label: "Session", value: "40%" }] }];
        const screen: AgentEvent = {
            type: "screen",
            command: "usage",
            title: "Usage",
            note: "On the team plan.",
            sections,
        };
        const [item] = toItems([screen]);
        expect(item).toEqual({
            kind: "screen",
            key: 0,
            command: "usage",
            title: "Usage",
            note: "On the team plan.",
            sections,
        });
        // The parts are the event's own, so a screen drawn once is not drawn again.
        expect(item?.kind === "screen" && item.sections).toBe(sections);
    });

    it("puts a command's question where it stands until it is answered, then says what came of it", () => {
        const [open] = toItems([asked]);
        expect(open).toMatchObject({ kind: "asked", requestId: "model-1", said: null });
        expect(open?.kind === "asked" && open.questions[0]?.options[1]?.label).toBe("opus");
        const answered: AgentEvent = {
            type: "command_answered",
            request_id: "model-1",
            said: "This session's model is now opus.",
        };
        const items = toItems([asked, answered]);
        expect(items).toHaveLength(1);
        expect(items[0]).toMatchObject({
            kind: "asked",
            command: "model",
            said: "This session's model is now opus.",
        });
    });

    it("is not closed by a message or a turn, as an agent's request is", () => {
        const turn: AgentEvent[] = [
            { type: "user_message", text: "carry on" },
            { type: "turn_done", is_error: false, result: null, cost_usd: null },
        ];
        const items = toItems([asked, ...turn]);
        expect(items.find((item) => item.kind === "asked")).toMatchObject({ said: null });
    });

    it("says a setting named with its command in a line of its own", () => {
        const set: AgentEvent = {
            type: "command_answered",
            request_id: "output-style-17",
            said: "Done.",
        };
        expect(toItems([set])).toEqual([
            {
                kind: "asked",
                key: 0,
                requestId: "output-style-17",
                command: "output-style",
                questions: [],
                said: "Done.",
            },
        ]);
    });

    it("draws nothing for questions with nothing to choose from", () => {
        const empty: AgentEvent = { ...asked, questions: [{ ...question, options: [] }] };
        expect(toItems([empty])).toEqual([]);
    });

    it("says a command only works in the agent's terminal, not as a reply of the agent's", () => {
        const refused: AgentEvent = { type: "terminal_only", command: "theme" };
        expect(toItems([refused])).toEqual([{ kind: "terminal-only", key: 0, command: "theme" }]);
    });
});

describe("a worktree that moved to another branch", () => {
    const words = wordsFor("plain");
    const moved = (from: string | null, to: string | null, betweenTurns: boolean): AgentEvent => ({
        type: "worktree_moved",
        from,
        to,
        between_turns: betweenTurns,
    });

    it("is an item of its own, in the conversation where it was seen", () => {
        expect(toItems([moved("you/one", "second", false)], words)).toEqual([
            { kind: "moved", key: 0, from: "you/one", to: "second", betweenTurns: false },
        ]);
    });

    it("says what follows when the agent moved it", () => {
        expect(movedSaid("you/one", "second", false, words)).toBe(
            "The worktree moved from you/one to second during this turn: the task's changes and pull request are second's now, and commit and push go to it.",
        );
        expect(movedSaid("you/one", null, false, words)).toBe(
            "The worktree moved from you/one to no branch during this turn, so there is nothing to push until it is on a branch again.",
        );
    });

    it("has one latest move, which is the one that can offer the way back", () => {
        const said: AgentEvent = { type: "text", text: "done" };
        const events = [moved("you/one", "second", false), said, moved("second", "third", false)];
        expect(latestMove(toItems(events, words))).toBe(2);
        expect(latestMove(toItems([said], words))).toBeNull();
    });

    it("says the agent was told when it moved between turns", () => {
        expect(movedSaid("second", "you/one", true, words)).toBe(
            "The worktree was moved from second to you/one since the last turn, and the agent was told with this message.",
        );
    });
});

describe("a change of the pull request", () => {
    const words = wordsFor("plain");
    const changed = (
        change: Extract<AgentEvent, { type: "pull_changed" }>["change"],
        repository = "r",
        number = 412,
    ) =>
        ({
            type: "pull_changed",
            number,
            url: `https://github.com/o/${repository}/pull/${number}`,
            change,
        }) as AgentEvent;

    it("is one line, and only the latest failure offers to send it", () => {
        const failed = changed({ kind: "checks_failed", checks: ["Unit tests"] });
        const events = [failed, changed({ kind: "commented", by: ["alice"] }), failed];
        const items = toItems(events, words);
        expect(items.map((item) => item.kind)).toEqual(["pull", "pull", "pull"]);
        expect(latestFailures(items)).toEqual([2]);
        expect(latestFailures(toItems([changed({ kind: "merged" })], words))).toEqual([]);
    });

    it("offers sending a conflict from the latest line that says it only", () => {
        const conflicts = changed({ kind: "conflicts" });
        const failed = changed({ kind: "checks_failed", checks: ["Unit tests"] });
        const items = toItems([conflicts, conflicts, failed], words);
        expect(latestConflicts(items)).toEqual([1]);
        expect(latestFailures(items)).toEqual([2]);
        expect(latestConflicts(toItems([failed], words))).toEqual([]);
    });

    it("offers sending from the latest line of each pull request, in a group task's session", () => {
        const checks = ["Unit tests"];
        const apiFailed = changed({ kind: "checks_failed", checks }, "api", 12);
        const webFailed = changed({ kind: "checks_failed", checks }, "web", 7);
        const apiConflicts = changed({ kind: "conflicts" }, "api", 12);
        const webConflicts = changed({ kind: "conflicts" }, "web", 7);
        const items = toItems(
            [apiFailed, webFailed, apiConflicts, webFailed, webConflicts, apiConflicts],
            words,
        );
        // api's failure keeps its offer after web's line; web's earlier one gives way to its later.
        expect(latestFailures(items).toSorted()).toEqual([0, 3]);
        expect(latestConflicts(items).toSorted()).toEqual([4, 5]);
    });

    it("offers putting the task away from the latest merge only", () => {
        const merged = changed({ kind: "merged" });
        const items = toItems([merged, changed({ kind: "approved", by: ["bob"] }), merged], words);
        expect(latestMerge(items)).toBe(2);
        expect(latestMerge(toItems([changed({ kind: "closed" })], words))).toBeNull();
    });
});

describe("shownLines", () => {
    // Claude Code says what it loaded at the start of every turn.
    const init: AgentEvent = {
        type: "init",
        agent_session_id: "abc",
        model: "claude-opus-5-5",
        permission_mode: "default",
        api_key_source: "none",
        mcp_servers: [],
        skills: 91,
        slash_commands: [],
    };
    const ask = (text: string): AgentEvent => ({ type: "user_message", text });
    const say = (text: string): AgentEvent => ({ type: "text", text });
    const done = (cost: number, isError = false): AgentEvent => ({
        type: "turn_done",
        is_error: isError,
        result: null,
        cost_usd: cost,
    });
    // The turns of the issue: two answers, a sub-agent's report read by itself, and then a
    // turn the agent took by itself that came to nothing at all.
    const events = [
        ask("wait 30 seconds in a sub-agent"),
        init,
        say("Started it."),
        done(1),
        init,
        say("The subagent finished its 30-second wait and replied: done"),
        done(1.04),
        init,
        done(1.04),
    ];
    const lines = (shown: ReturnType<typeof toItems>) =>
        shown.map((item) => (item.kind === "turn" ? `turn ${item.costUsd}` : item.kind));

    it("draws the session line once, at the top, and a turn's end only after something", () => {
        expect(lines(shownLines(toItems(events), true))).toEqual([
            "user",
            "session",
            "text",
            "turn 1",
            "text",
            "turn 1.04",
        ]);
    });

    it("keeps the end of a turn with nothing in it that spent more", () => {
        const spent = [...events.slice(0, 4), init, done(1.2)];
        expect(lines(shownLines(toItems(spent), true))).toEqual([
            "user",
            "session",
            "text",
            "turn 1",
            "turn 1.2",
        ]);
    });

    it("draws no end lines when off, but for a turn that failed or was stopped", () => {
        const failed = [
            ...events,
            ask("again"),
            init,
            say("Trying."),
            done(1.5, true),
            init,
            done(1.5, true),
        ];
        expect(lines(shownLines(toItems(failed), false))).toEqual([
            "user",
            "session",
            "text",
            "text",
            "user",
            "text",
            "turn 1.5",
            "turn 1.5",
        ]);
    });

    it("counts a turn of tool calls as one that showed something, whatever shows of them", () => {
        const tool: AgentEvent = {
            type: "tool_use",
            id: "t1",
            name: "Bash",
            input: { command: "ls" },
        };
        const ran = [ask("list"), init, tool, done(1), init, tool, done(1)];
        const shown = shownTools(shownLines(toItems(ran), true), "hidden");
        expect(lines(shown)).toEqual(["user", "session", "turn 1", "turn 1"]);
    });
});

describe("shownTools", () => {
    const plan: AgentEvent = {
        type: "tool_use",
        id: "p",
        name: "ExitPlanMode",
        input: { plan: "1. Fix it" },
    };
    const turn = [
        { type: "user_message", text: "fix the build" },
        toolUse("a", "ls"),
        toolResult("a", "src"),
        toolUse("b", "cargo build"),
        toolResult("b", "error", true),
        { type: "text", text: "It fails; looking closer." },
        toolUse("c", "cat src/main.rs"),
        plan,
        toolUse("d", "cargo test"),
    ] satisfies AgentEvent[];
    const items = toItems(turn);
    const kinds = (shown: ReturnType<typeof toItems>) => shown.map((item) => item.kind);

    it("leaves every call on its own line when all are shown", () => {
        expect(shownTools(items, "all")).toBe(items);
    });

    it("folds the calls that follow each other into one line, keyed by the first", () => {
        const folded = shownTools(items, "folded");
        expect(kinds(folded)).toEqual(["user", "tools", "text", "tools", "tool", "tools"]);
        const first = folded[1];
        expect(first?.kind === "tools" && first.calls.map((call) => call.key)).toEqual([1, 3]);
        expect(first?.key).toBe(1);
    });

    it("puts what the agent thought after a call into the call's run, without breaking it", () => {
        const thought = (text: string): AgentEvent => ({ type: "thinking", text });
        const thinking = [
            { type: "user_message", text: "fix the build" },
            thought("Where does it fail?"),
            toolUse("a", "ls"),
            thought("The build script."),
            toolUse("b", "cargo build"),
            thought("A missing import."),
            { type: "text", text: "It needs an import." },
        ] satisfies AgentEvent[];
        const folded = shownTools(toItems(thinking), "folded");
        expect(kinds(folded)).toEqual(["user", "thinking", "tools", "text"]);
        const run = folded[2];
        if (run?.kind !== "tools") {
            throw new Error("expected a folded run");
        }
        expect(run.calls.map((call) => call.key)).toEqual([2, 4]);
        expect(run.steps.map((step) => step.kind)).toEqual([
            "tool",
            "thinking",
            "tool",
            "thinking",
        ]);
        // Shown or hidden, every call has its own line, and so does every thought.
        expect(kinds(shownTools(toItems(thinking), "hidden"))).toEqual([
            "user",
            "thinking",
            "thinking",
            "thinking",
            "text",
        ]);
    });

    it("keeps calls that talk to the user, and leaves out the rest when hidden", () => {
        const hidden = shownTools(items, "hidden");
        expect(kinds(hidden)).toEqual(["user", "text", "tool"]);
        expect(hidden[2]).toMatchObject({ name: "ExitPlanMode" });
    });

    it("sums a run up by how many, the last, how many failed, and whether it still runs", () => {
        const folded = shownTools(items, "folded");
        const first = folded[1];
        const last = folded[5];
        if (first?.kind !== "tools" || last?.kind !== "tools") {
            throw new Error("expected folded runs");
        }
        expect(toolRunSummary(first.calls)).toMatchObject({
            count: 2,
            last: { name: "Bash", input: { command: "cargo build" } },
            failed: 1,
            running: false,
        });
        expect(toolRunSummary(last.calls)).toMatchObject({ count: 1, running: true });
    });
});

describe("Remote Control in the transcript", () => {
    const at = "https://claude.ai/code/cse_1";
    const report = (state: RemoteState, url: string | null = at, detail: string | null = null) =>
        ({ type: "remote_control", state, url, remote_id: "cse_1", detail }) as const;

    it("marks what was typed on claude.ai, and says once where the session can be reached", () => {
        const items = toItems([
            report("starting", null),
            report("on", null),
            report("on"),
            { type: "user_message", text: "from my phone", remote: true },
            { type: "text", text: "answered here" },
            // The agent started again and attached to the same session: nothing new to say.
            report("paused"),
            report("starting"),
            report("on"),
            { type: "user_message", text: "typed here" },
            report("off"),
            report("starting"),
            report("failed", null, "sign in again"),
        ]);
        expect(items.map((item) => item.kind)).toEqual([
            "remote",
            "user",
            "text",
            "user",
            "remote",
            "remote",
        ]);
        expect(items[0]).toMatchObject({ state: "on", url: at });
        expect(items[1]).toMatchObject({ text: "from my phone", remote: true });
        expect(items[3]).toMatchObject({ text: "typed here", remote: false });
        expect(items[4]).toMatchObject({ state: "off" });
        expect(items[5]).toMatchObject({ state: "failed", detail: "sign in again" });
    });

    it("says it is on again after it was turned off", () => {
        const kinds = toItems([report("on"), report("off"), report("on")]).map(
            (item) => item.kind === "remote" && item.state,
        );
        expect(kinds).toEqual(["on", "off", "on"]);
    });
});

describe("a conversation taken in from outside Swarmed", () => {
    it("marks what was typed outside Swarmed, and where the session's own begins", () => {
        const items = toItems([
            { type: "user_message", text: "make the export faster", outside: true },
            { type: "text", text: "found it" },
            { type: "turn_done", is_error: false, result: null, cost_usd: null },
            { type: "taken_in", agent: "claude", conversation: "5f0c", cost_before: 0.84 },
            { type: "user_message", text: "now add a test" },
        ]);
        expect(items.map((item) => item.kind)).toEqual([
            "user",
            "text",
            "turn",
            "taken-in",
            "user",
        ]);
        expect(items[0]).toMatchObject({ text: "make the export faster", outside: true });
        expect(items[2]).toMatchObject({ costUsd: null });
        expect(items[3]).toEqual({ kind: "taken-in", key: 3, agent: "claude", from: null });
        expect(items[4]).toMatchObject({ text: "now add a test" });
        expect(items[4]).not.toHaveProperty("outside");
    });

    it("draws the line for an agent that replayed it without a cost", () => {
        const items = toItems([
            { type: "user_message", text: "check the cookie", outside: true },
            { type: "taken_in", agent: "codex", conversation: "019a" },
        ]);
        expect(items[1]).toEqual({ kind: "taken-in", key: 1, agent: "codex", from: null });
    });

    it("carries the folder a copy came from to its line", () => {
        const items = toItems([
            { type: "user_message", text: "say why the card was declined", outside: true },
            {
                type: "taken_in",
                agent: "claude",
                conversation: "c41e",
                from: "/Users/you/code/storefront",
                left_changes: true,
            },
        ]);
        expect(items[1]).toEqual({
            kind: "taken-in",
            key: 1,
            agent: "claude",
            from: "/Users/you/code/storefront",
        });
    });
});

describe("going on when a usage limit resets", () => {
    const limit = (key: number, resetsAt: number | null): LimitItem => ({
        kind: "limit",
        key,
        text: "Usage limit reached (5-hour).",
        resetsAt,
    });
    const said = (key: number) => ({
        kind: "user" as const,
        key,
        text: "go on",
        files: [],
        sessions: [],
        github: [],
        elements: [],
        remote: false,
        atReset: false,
    });
    const peer = { kind: "peer" as const, key: 9, from: 3, title: "", text: "done" };

    it("is offered on the latest refused turn's line, until something is written", () => {
        expect(latestLimit([limit(1, 50), limit(4, 60)])).toBe(4);
        expect(latestLimit([limit(1, 50), said(2)])).toBeNull();
        expect(latestLimit([limit(1, 50), peer])).toBeNull();
        expect(latestLimit([said(2), limit(3, 50)])).toBe(3);
        expect(latestLimit([said(2)])).toBeNull();
    });

    it("offers Go on under the latest exit with an error, until something is written", () => {
        const exit = (key: number) => ({
            kind: "notice" as const,
            key,
            tone: "error" as const,
            text: "The agent stopped with exit code 1.",
            exited: true as const,
        });
        const other = { kind: "notice" as const, key: 7, tone: "error" as const, text: "No." };
        expect(latestExit([exit(1), exit(4)])).toBe(4);
        expect(latestExit([exit(1), said(2)])).toBeNull();
        expect(latestExit([exit(1), peer])).toBeNull();
        expect(latestExit([said(2), exit(3)])).toBe(3);
        // A notice of anything else offers nothing.
        expect(latestExit([said(2), other])).toBeNull();
        expect(latestExit([exit(1), other])).toBe(1);
    });

    it("offers the reset still to come, and says when it is set", () => {
        const now = 100;
        expect(continueOffer(limit(1, 200), true, null, now)).toEqual({
            state: "offered",
            at: 200,
        });
        expect(continueOffer(limit(1, 200), false, null, now)).toBeNull();
        // A reset that has passed is nothing to wait for; one unknown neither.
        expect(continueOffer(limit(1, 100), true, null, now)).toBeNull();
        expect(continueOffer(limit(1, null), true, null, now)).toBeNull();
        // Set, the time it goes is the session's, which the core has the last word on.
        expect(continueOffer(limit(1, 200), true, 300, now)).toEqual({ state: "set", at: 300 });
        expect(continueOffer(limit(1, 50), true, 300, now)).toEqual({ state: "set", at: 300 });
    });
});

describe("a session taken back", () => {
    const user = (text: string): AgentEvent => ({ type: "user_message", text });
    const said = (text: string): AgentEvent => ({ type: "text", text });
    const rewound = (to: number, files = false): AgentEvent => ({
        type: "rewound",
        to,
        files,
        resume_at: null,
        commits_since: files ? 2 : null,
    });
    const kinds = (items: Item[]) => items.map((item) => item.kind);

    it("folds what it dropped under its line, and goes on after it", () => {
        const events = [user("one"), said("1"), user("two"), said("2"), rewound(1), user("again")];
        const items = toItems(events);
        expect(kinds(items)).toEqual(["user", "text", "rewound", "user"]);
        const line = items[2];
        expect(line?.kind === "rewound" && kinds(line.dropped)).toEqual(["user", "text"]);
        expect(line?.kind === "rewound" && line.message).toBe("two");
        // Messages keep the numbers they had: the next is the third sent.
        expect(messageNumber(events, 5)).toBe(2);
    });

    it("folds a part dropped earlier with the later part that holds it", () => {
        const events = [user("one"), user("two"), rewound(1), user("three"), rewound(0)];
        const items = toItems(events);
        expect(kinds(items)).toEqual(["rewound"]);
        const outer = items[0];
        expect(outer?.kind === "rewound" && kinds(outer.dropped)).toEqual([
            "user",
            "rewound",
            "user",
        ]);
    });

    it("offers to put the files back on the latest rewind that took them, until they are", () => {
        const events = [
            user("one"),
            user("two"),
            user("three"),
            rewound(2, true),
            user("four"),
            rewound(1),
        ];
        const items = toItems(events);
        // Folded under a later rewind of the conversation alone, still the one to put back.
        expect(latestFilesRewind(items)).toBe(3);
        const folded = items.find((item) => item.kind === "rewound");
        const inner = folded?.kind === "rewound" ? folded.dropped[1] : undefined;
        expect(inner?.kind === "rewound" && inner.commitsSince).toBe(2);
        const putBack = toItems([...events, { type: "files_put_back", to: 2 }]);
        expect(latestFilesRewind(putBack)).toBeNull();
        expect(latestFilesRewind(toItems([user("one"), rewound(0)]))).toBeNull();
    });

    it("counts as written since a limit's line, which then offers nothing", () => {
        const limit: AgentEvent = {
            type: "rate_limit",
            status: "rejected",
            resets_at: 2_000_000_000,
            raw: { status: "rejected", rateLimitType: "five_hour" },
        };
        const items = toItems([user("one"), limit, rewound(0)]);
        expect(latestLimit(items)).toBeNull();
    });
});

describe("an app an MCP server attached to a call", () => {
    const app: AgentEvent = {
        type: "app",
        tool_use_id: "m1",
        server: "invoices",
        tool: "chart",
        uri: "ui://invoices/chart",
        document: "/data/attachments/3/app-0123456789abcdef.html",
        note: null,
        csp: { connect: ["https://api.example.com"], resources: [], frames: [], base_uris: [] },
        permissions: [],
        prefers_border: true,
        callable: ["chart", "refresh"],
        result: { content: [{ type: "text", text: "Drew 6 bars." }], structuredContent: { n: 6 } },
    };
    const call: AgentEvent = {
        type: "tool_use",
        id: "m1",
        name: "mcp__invoices__chart",
        input: { months: 6 },
    };

    it("stands under its call with what the call was given and returned", () => {
        const items = toItems([call, toolResult("m1", "Drew 6 bars."), app]);
        expect(items.map((item) => item.kind)).toEqual(["tool", "app"]);
        expect(items[1]).toMatchObject({
            kind: "app",
            toolUseId: "m1",
            server: "invoices",
            document: "/data/attachments/3/app-0123456789abcdef.html",
            callable: ["chart", "refresh"],
            input: { months: 6 },
            result: { structuredContent: { n: 6 } },
        });
    });

    it("is told the call's text where its result was not kept", () => {
        const items = toItems([call, toolResult("m1", "Drew 6 bars."), { ...app, result: null }]);
        expect(items[1]).toMatchObject({
            result: { content: [{ type: "text", text: "Drew 6 bars." }] },
        });
    });

    it("shows whatever the setting for tool calls says, as a view does", () => {
        const items = toItems([call, toolResult("m1", "Drew 6 bars."), app]);
        expect(shownTools(items, "hidden").map((item) => item.kind)).toEqual(["app"]);
        expect(shownTools(items, "folded").map((item) => item.kind)).toEqual(["tools", "app"]);
    });

    it("leaves a context that is shown apart from what the user typed", () => {
        const sent = 'What now?\n\n<app_context server="invoices">\nMarch is up\n</app_context>';
        const [item] = toItems([{ type: "user_message", text: sent }]);
        expect(item).toMatchObject({
            kind: "user",
            text: "What now?",
            contexts: [{ server: "invoices", text: "March is up" }],
        });
    });
});

describe("a compaction", () => {
    const said = (text: string): AgentEvent => ({ type: "user_message", text });
    const done = (result: string | null = null): AgentEvent => ({
        type: "turn_done",
        is_error: false,
        result,
        cost_usd: null,
    });
    const report = (used: number): AgentEvent => ({
        type: "context_usage",
        used,
        max: 400_000,
        categories: [],
    });
    const words = wordsFor("plain");
    const compactions = (items: Item[]) => items.filter((item) => item.kind === "compacted");

    it("is a line where it happened, by you, its tokens after from the report after it", () => {
        const events: AgentEvent[] = [
            said("/compact"),
            { type: "compacting", running: true },
            { type: "compacting", running: false },
            { type: "compacted", auto: false, before: 120_000 },
            done(),
            // Claude Code's report comes just after the turn's end.
            report(18_000),
        ];
        const items = toItems(events);
        // Saying it compacts makes no line of its own.
        expect(items.map((item) => item.kind)).toEqual(["user", "compacted", "turn"]);
        const [line] = compactions(items);
        expect(line).toEqual({
            kind: "compacted",
            key: 3,
            auto: false,
            before: 120_000,
            after: 18_000,
        });
        expect(line && compactedSaid(line, words)).toBe("Compacted by you: 120k → 18k");
    });

    it("is the agent's when it compacted by itself, its report's figure over its own", () => {
        // The agent's own figure counts its messages alone; the report, the whole context.
        const events: AgentEvent[] = [
            said("read everything"),
            { type: "compacted", auto: true, before: 368_412, after: 24_671 },
            report(41_230),
            done(),
            report(52_000),
        ];
        const [line] = compactions(toItems(events));
        expect(line).toMatchObject({ auto: true, before: 368_412, after: 41_230 });
        expect(line && compactedSaid(line, words)).toBe("Compacted by the agent: 368k → 41.2k");
    });

    it("takes its report after a message sent before the report came", () => {
        const events: AgentEvent[] = [
            said("/compact"),
            { type: "compacted", auto: false, before: 120_000, after: 9_000 },
            done(),
            // Queued while the agent compacted, sent as its turn ended.
            said("and on"),
            report(18_000),
            done(),
            report(25_000),
        ];
        const [line] = compactions(toItems(events));
        expect(line?.after).toBe(18_000);
        // While the report is awaited, the agent's own figure, of its messages alone, is not said.
        const [waiting] = compactions(toItems(events.slice(0, 4)));
        expect(waiting && compactedSaid(waiting, words)).toBe("Compacted by you, from 120k");
    });

    it("keeps the agent's own figure, or none, where no report came before the next turn ended", () => {
        const events: AgentEvent[] = [
            said("go"),
            { type: "compacted", auto: true, before: 368_412, after: 24_671 },
            done(),
            said("and on"),
            done(),
            report(90_000),
        ];
        const [line] = compactions(toItems(events));
        expect(line?.after).toBe(24_671);
        const unsaid = events.map(
            (event): AgentEvent =>
                event.type === "compacted"
                    ? { type: "compacted", auto: true, before: 368_412 }
                    : event,
        );
        const [bare] = compactions(toItems(unsaid));
        expect(bare?.after).toBeNull();
        expect(bare && compactedSaid(bare, words)).toBe("Compacted by the agent, from 368k");
    });

    it("waits through the first turn's end only where it came within a turn", () => {
        // Between turns, as a compaction told after its turn's end: the next turn's end is the last.
        const events: AgentEvent[] = [
            said("go"),
            done(),
            { type: "compacted", auto: true, before: 368_412 },
            said("and on"),
            done(),
            report(90_000),
        ];
        expect(compactions(toItems(events))[0]?.after).toBeNull();
    });

    it("says only what it knows", () => {
        const bare = { kind: "compacted" as const, key: 0, auto: false, before: null, after: null };
        expect(compactedSaid(bare, words)).toBe("Compacted by you");
        expect(compactedSaid({ ...bare, after: 18_000 }, words)).toBe("Compacted by you, to 18k");
    });

    it("makes no line where the /compact compacted nothing: the agent's reply says why", () => {
        const events: AgentEvent[] = [
            said("/compact"),
            { type: "text", text: "Error: No messages to compact" },
            done("Error: No messages to compact"),
        ];
        expect(toItems(events).map((item) => item.kind)).toEqual(["user", "text", "turn"]);
    });
});
