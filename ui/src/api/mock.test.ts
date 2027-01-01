import { afterEach, describe, expect, it, vi } from "vitest";
import { CHATS } from "../chats";
import { parseDiff, splitDiff } from "../diff";
import { cutDiff, guideOutOfDate, guideSteps, stopFiles } from "../guide";
import { takenInto } from "../outside";
import { PLAIN_TASK } from "../schedules";
import { contextUsage } from "../statusline";
import { compactedSaid, PLAN_TOOL, toItems } from "../transcript";
import { wordsFor } from "../wording";
import { type Api, ON_THE_MAC } from "./client";
import { tooLargeSaid } from "./http";
import { createMockApi, suggestedTitle } from "./mock";
import { ACTION_RUN_WAIT } from "./mockActionRuns";
import { CONTINUE_MESSAGE } from "./mockContinuation";
import {
    BOOTS_IN,
    CHOICES_READ_IN,
    MADE_IN,
    SAMPLE_BOOTED_AFTER,
    UNREADABLE_FOR,
} from "./mockDevices";
import { FILE_READS_IN } from "./mockFiles";
import {
    commandOf,
    MockPairing,
    SAMPLE_PAIRING_CODE,
    SAMPLE_REMOTE_PORT,
    SERVED,
    SHELL,
} from "./mockPairing";
import { WRITES_IN } from "./mockReviews";
import { MOCK_SCREENSHOT } from "./mockScreenshot";
import { SECRET_IN_A_CHAT } from "./mockSecrets";
import { SITE_WAIT } from "./mockSites";
import { VERSION_READS_IN } from "./mockVersions";
import type {
    AccountChoice,
    AgentEvent,
    BrowserEvent,
    Changes,
    DeviceEvent,
    Older,
    OutsideSession,
    SessionEvent,
    TaskStart,
} from "./types";

// The sample `Api` the UI runs on in a plain browser. These tests are about the mock alone:
// what the store makes of an `Api` is tested with the store.

const sessionOf = async (api: ReturnType<typeof createMockApi>, id: number) =>
    (await api.overview())
        .flatMap((project) => project.tasks)
        .flatMap((task) => task.sessions)
        .find((session) => session.id === id);

describe("the mock's compactions", () => {
    afterEach(() => vi.useRealTimers());

    const settings = { model: null, supervision: "ask" as const, effort: null };
    const lines = async (api: ReturnType<typeof createMockApi>, id: number) =>
        toItems((await api.sessionEvents(id)).events).flatMap((item) =>
            item.kind === "compacted" ? [compactedSaid(item, wordsFor("plain"))] : [],
        );

    it("has nothing to compact in a fresh session, and says so as Claude Code does", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        expect((await api.slashCommands(11)).some((command) => command.name === "compact")).toBe(
            true,
        );
        await api.sessionSend(11, "/compact");
        await vi.advanceTimersByTimeAsync(2000);
        const events = (await api.sessionEvents(11)).events;
        expect(events.some((event) => event.type === "compacted")).toBe(false);
        expect(events.at(-2)).toEqual({ type: "text", text: "Error: No messages to compact" });
        expect((await sessionOf(api, 11))?.status).toBe("idle");
    });

    it("compacts after a turn, a while at work, then reports less in use", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.sessionSend(11, "hello");
        await vi.advanceTimersByTimeAsync(5000);
        const before = contextUsage((await api.sessionEvents(11)).events);
        expect(before).toMatchObject({ max: 400_000, compact_at: 367_000, auto_compact: true });
        await api.sessionSend(11, "/compact keep the plan");
        await vi.advanceTimersByTimeAsync(1000);
        expect((await sessionOf(api, 11))?.status).toBe("working");
        await vi.advanceTimersByTimeAsync(5000);
        const events = (await api.sessionEvents(11)).events;
        // As Claude Code tells it: the whole context before, its messages alone after.
        expect(events.find((event) => event.type === "compacted")).toEqual({
            type: "compacted",
            auto: false,
            before: before?.used,
            after: 4000,
        });
        // Said while it ran, and never kept.
        expect(events.some((event) => event.type === "compacting")).toBe(false);
        // What is always loaded stays: the system prompt, its tools and the skills. The report
        // after the turn's end says what the context came to, which the line takes.
        expect(contextUsage(events)?.used).toBe(20_559);
        expect(events.at(-1)?.type).toBe("context_usage");
        expect(before?.used).toBe(30_188);
        expect(await lines(api, 11)).toEqual(["Compacted by you: 30.2k → 20.6k"]);
        expect((await sessionOf(api, 11))?.status).toBe("idle");
    });

    it("compacts by itself in the middle of `fill`, at the session's window", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.sessionConfigure(11, { ...settings, compact_window: 1_000_000 });
        expect((await sessionOf(api, 11))?.compact_window).toBe(1_000_000);
        await api.sessionSend(11, "fill");
        await vi.advanceTimersByTimeAsync(6000);
        // The line's after is the report's at the turn's end, the turn's work since included.
        expect(await lines(api, 11)).toEqual(["Compacted by the agent: 968k → 153k"]);
        expect(contextUsage((await api.sessionEvents(11)).events)).toMatchObject({
            max: 1_000_000,
            compact_at: 967_000,
        });
        // The report after the turn's end leaves it idle.
        expect((await sessionOf(api, 11))?.status).toBe("idle");
    });

    it("keeps a session's window through a fork on its agent, and not on another", async () => {
        const api = createMockApi();
        await api.sessionConfigure(10, { ...settings, compact_window: 200_000 });
        expect((await api.sessionFork(10, null)).compact_window).toBe(200_000);
        expect((await api.sessionFork(10, null, "codex")).compact_window).toBeNull();
        expect((await api.sessionSetAgent(10, "codex")).compact_window).toBeNull();
    });

    it("has a sample near its compaction, compacted by itself once before", async () => {
        const api = createMockApi();
        const events = (await api.sessionEvents(10)).events;
        expect(contextUsage(events)).toMatchObject({ used: 352_000, max: 400_000 });
        expect(events.find((event) => event.type === "compacted")).toMatchObject({
            after: 24_671,
        });
        expect(await lines(api, 10)).toEqual(["Compacted by the agent: 368k → 41.2k"]);
    });
});

describe("the mock's revised plans", () => {
    afterEach(() => vi.useRealTimers());

    it("stops a pending plan, delivers feedback once ahead of the queue, and waits for approval again", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.sessionConfigure(3, {
            supervision: "plan",
            model: null,
            effort: null,
            compact_window: null,
        });
        await api.sessionSend(3, "add login");
        await vi.advanceTimersByTimeAsync(5000);
        await api.sessionEnqueue(3, "after approval");
        for (const feedback of ["check invalid passwords", "test expired sessions too"]) {
            await api.sessionMessageNow(3, feedback);
            await vi.advanceTimersByTimeAsync(5000);
            const events = (await api.sessionEvents(3)).events;
            const open = toItems(events).filter((item) => item.kind === "permission");
            expect(open).toHaveLength(1);
            expect(open[0]).toMatchObject({
                toolName: PLAN_TOOL,
                input: { plan: expect.stringContaining(feedback) },
            });
            expect(
                events.filter((event) => event.type === "user_message" && event.text === feedback),
            ).toHaveLength(1);
            expect(events.some((event) => event.type === "supervision_changed")).toBe(false);
            expect((await sessionOf(api, 3))?.supervision).toBe("plan");
            expect((await api.sessionQueue(3)).map((message) => message.text)).toEqual([
                "after approval",
            ]);
        }
        const plan = toItems((await api.sessionEvents(3)).events).findLast(
            (item) => item.kind === "permission",
        );
        expect(plan?.kind).toBe("permission");
        if (plan?.kind !== "permission") {
            throw new Error("the revised plan must await approval");
        }
        await api.sessionAllow(3, plan.requestId);
        await vi.advanceTimersByTimeAsync(10000);
        expect((await sessionOf(api, 3))?.supervision).toBe("auto");
        expect(
            (await api.sessionEvents(3)).events.some(
                (event) => event.type === "text" && event.text === "Starting on the plan.",
            ),
        ).toBe(true);
        expect(await api.sessionQueue(3)).toEqual([]);
    });

    it("lets a plan be stopped only once its request is shown, so none arrives after its turn", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.sessionConfigure(3, {
            supervision: "plan",
            model: null,
            effort: null,
            compact_window: null,
        });
        await api.sessionSend(3, "add login");
        // Sent at once while the plan is still on its way: it waits for the request.
        await vi.advanceTimersByTimeAsync(100);
        await api.sessionMessageNow(3, "check invalid passwords");
        await vi.advanceTimersByTimeAsync(5000);
        const events = (await api.sessionEvents(3)).events;
        expect(events.some((event) => event.type === "permission_withdrawn")).toBe(false);
        const open = toItems(events).filter((item) => item.kind === "permission");
        expect(open).toHaveLength(1);
        expect(open[0]).toMatchObject({
            toolName: PLAN_TOOL,
            input: { plan: expect.stringContaining("add login") },
        });
        expect((await sessionOf(api, 3))?.status).toBe("waiting");
        expect((await api.sessionQueue(3)).map((message) => message.text)).toEqual([
            "check invalid passwords",
        ]);
    });
});

describe("the mock's conversations from a terminal", () => {
    afterEach(() => vi.useRealTimers());

    /** What `api.outsideSessions` lists, once its moment has passed. */
    const read = async (
        api: ReturnType<typeof createMockApi>,
        project: string | null,
        before: Older | null = null,
    ) => {
        const listed = api.outsideSessions(project, before);
        await vi.advanceTimersByTimeAsync(2000);
        return listed;
    };

    /** What `api.sessionTakeIn` makes, once its moment has passed. */
    const taken = async (
        api: ReturnType<typeof createMockApi>,
        one: OutsideSession,
        changes: Changes = "copied",
    ) => {
        const { project, task } = takenInto(one.goes);
        const taking = api.sessionTakeIn(project, one.agent, one.id, task, changes);
        await vi.advanceTimersByTimeAsync(2000);
        return taking;
    };

    it("lists storefront's, moves one in with what was said, and leaves it off the list", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const { sessions, problems, older } = await read(api, "storefront");
        expect(sessions.map((one) => [one.agent, one.goes.kind, one.open_elsewhere])).toEqual([
            ["claude", "task", true],
            ["claude", "new_task", true],
            ["claude", "task", false],
            ["claude", "in_task", false],
            ["claude", "new_task", false],
            ["codex", "task", null],
        ]);
        expect(sessions[5]).toMatchObject({ messages: null, first_message: null });
        expect(problems).toEqual(["OpenCode did not answer in time"]);
        expect(older).toBeNull();

        const csv = sessions.find((one) => one.id === "5f0c2a8e-csv-speed");
        if (!csv) {
            throw new Error("the sample lists the CSV conversation");
        }
        expect(csv.goes).toEqual({ kind: "task", project: "storefront", task: "invoice-export" });
        const made = await taken(api, csv);
        expect(made).toMatchObject({
            agent: "claude",
            title: "Speed up the CSV export",
            agent_session_id: csv.id,
        });
        expect(await sessionOf(api, made.id)).toBeDefined();
        const events = (await api.sessionEvents(made.id)).events;
        expect(events[0]).toMatchObject({ type: "user_message", outside: true });
        expect(events.map((event) => event.type)).toEqual(
            expect.arrayContaining(["thinking", "tool_use", "tool_result", "text", "turn_done"]),
        );
        expect(events.filter((event) => event.type === "turn_done")).toEqual(
            expect.arrayContaining([expect.objectContaining({ cost_usd: null })]),
        );
        expect(events.at(-1)).toEqual({
            type: "taken_in",
            agent: "claude",
            conversation: csv.id,
            cost_before: 0.84,
        });
        expect((await read(api, "storefront")).sessions.map((one) => one.id)).not.toContain(csv.id);
    });

    it("refuses one open in a terminal, and moves it in once it was closed there", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const open = (await read(api, "storefront")).sessions.find(
            (one) => one.open_elsewhere === true && one.goes.kind === "task",
        );
        if (!open) {
            throw new Error("the sample lists one open in a terminal");
        }
        await expect(
            api.sessionTakeIn("storefront", open.agent, open.id, "shop-142", "copied"),
        ).rejects.toThrow(
            "This conversation is open in a terminal: close it there, then take it in.",
        );
        // Asked again, it was closed there since.
        const again = (await read(api, "storefront")).sessions.find((one) => one.id === open.id);
        expect(again?.open_elsewhere).toBe(false);
        const made = await taken(api, open);
        expect(made).toMatchObject({ agent: "claude", agent_session_id: open.id });
        expect((await api.sessionEvents(made.id)).events.at(-1)).toMatchObject({
            type: "taken_in",
            cost_before: 0.12,
        });
    });

    it("copies one from storefront's checkout into a new task, open in a terminal or not", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const checkout = (await read(api, "storefront")).sessions.find(
            (one) => one.folder === "/Users/you/code/storefront",
        );
        if (!checkout) {
            throw new Error("the sample lists one from storefront's checkout");
        }
        expect(checkout).toMatchObject({ open_elsewhere: true, goes: { kind: "new_task" } });
        const made = await taken(api, checkout, "left_out");
        // A copy holds no id of the agent's until its first start forks the conversation.
        expect(made).toMatchObject({ agent: "claude", agent_session_id: null });
        const storefront = (await api.overview()).find((one) => one.name === "storefront");
        const task = storefront?.tasks.find((one) => one.sessions.some((s) => s.id === made.id));
        expect(task?.name).toBe("say-why-a-card-was-declined-at-checkout");
        expect((await api.sessionEvents(made.id)).events.at(-1)).toEqual({
            type: "taken_in",
            agent: "claude",
            conversation: checkout.id,
            cost_before: 0.31,
            from: "/Users/you/code/storefront",
            left_changes: true,
        });
    });

    it("refuses a copy into a repository or task it does not go into", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const worktree = (await read(api, "storefront")).sessions.find(
            (one) => one.goes.kind === "new_task" && one.folder.includes(".claude/worktrees"),
        );
        if (!worktree) {
            throw new Error("the sample lists one from a Claude Code worktree");
        }
        await expect(
            api.sessionTakeIn("fsum", "claude", worktree.id, null, "copied"),
        ).rejects.toThrow(
            /goes a copy into a new task of storefront, not into the repository fsum/,
        );
        await expect(
            api.sessionTakeIn("storefront", "claude", worktree.id, "shop-142", "copied"),
        ).rejects.toThrow(/not into the task shop-142/);
    });

    it("lists every one of Claude Code's on this machine, a page at a time", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const first = await read(api, null);
        expect(first.sessions).toHaveLength(25);
        expect(first.sessions.every((one) => one.agent === "claude")).toBe(true);
        expect(first.problems).toEqual([]);
        expect(first.older).not.toBeNull();
        const kinds = new Set(first.sessions.map((one) => one.goes.kind));
        expect(kinds).toEqual(new Set(["task", "in_task", "new_task", "new_repository", "chat"]));
        const second = await read(api, null, first.older);
        expect(second.older).toBeNull();
        expect(second.sessions.length).toBeGreaterThan(0);
        const ids = [...first.sessions, ...second.sessions].map((one) => one.id);
        expect(new Set(ids).size).toBe(ids.length);
        const changed = [...first.sessions, ...second.sessions].map((one) => one.changed_at ?? 0);
        expect(changed).toEqual([...changed].sort((a, b) => b - a));
    });

    it("adds the repository a copy ran in, and takes one from home into a new chat", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const { sessions } = await read(api, null);
        const added = sessions.find((one) => one.goes.kind === "new_repository");
        const home = sessions.find((one) => one.goes.kind === "chat");
        if (!(added && home)) {
            throw new Error("the sample lists a new repository's and a home folder's");
        }
        const inAdded = await taken(api, added);
        const tree = await api.overview();
        const recipes = tree.find((one) => one.name === "recipe-box");
        expect(recipes?.repo_path).toBe("/Users/you/code/recipe-box");
        expect(recipes?.tasks[0]?.sessions.map((one) => one.id)).toEqual([inAdded.id]);
        expect((await api.sessionEvents(inAdded.id)).events.at(-1)).toMatchObject({
            from: "/Users/you/code/recipe-box",
        });

        const inChat = await taken(api, home);
        const chats = (await api.overview()).find((one) => one.name === CHATS);
        expect(chats?.tasks.some((one) => one.sessions.some((s) => s.id === inChat.id))).toBe(true);
        const last = (await api.sessionEvents(inChat.id)).events.at(-1);
        expect(last).toMatchObject({ type: "taken_in", from: "/Users/you" });
        expect(last).not.toHaveProperty("left_changes");
    });

    it("lists older ones for fsum, and refuses a chat", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const fsum = await read(api, "fsum");
        expect(fsum.problems).toEqual([]);
        expect(fsum.sessions.every((one) => one.folder === "/Users/you/code/fsum")).toBe(true);
        await expect(api.outsideSessions(CHATS, null)).rejects.toThrow(/no repository/);
    });
});

describe("the mock's notes", () => {
    it("are kept per repository and per task, and marked in the tree", async () => {
        const api = createMockApi();
        await api.setNote("bonsai-lint", "rust-support", "token: abc");
        expect(await api.note("bonsai-lint", "rust-support")).toBe("token: abc");
        expect(await api.note("bonsai-lint", null)).toBe("");
        const marked = (await api.overview()).find((project) => project.name === "bonsai-lint");
        expect(marked?.has_note).toBe(false);
        expect(marked?.tasks[0]?.has_note).toBe(true);

        await api.setNote("bonsai-lint", "rust-support", "  ");
        const cleared = (await api.overview()).find((project) => project.name === "bonsai-lint");
        expect(cleared?.tasks[0]?.has_note).toBe(false);
    });
});

describe("the mock's issues", () => {
    it("lists a repository's issues by the filters, and says why where there are none", async () => {
        const api = createMockApi();
        const filter = { who: "anyone", state: "open", search: "", limit: 50 } as const;
        const open = await api.projectIssues("storefront", filter);
        expect(open.unavailable).toBeNull();
        expect(open.issues.map((issue) => issue.number)).toContain(142);
        const mine = await api.projectIssues("storefront", { ...filter, who: "assigned" });
        expect(mine.issues.map((issue) => issue.number)).toEqual([428, 142]);
        const closed = await api.projectIssues("storefront", { ...filter, state: "closed" });
        expect(closed.issues.every((issue) => issue.state === "closed")).toBe(true);
        const off = await api.projectIssues("fsum", filter);
        expect(off.issues).toEqual([]);
        expect(off.unavailable).toContain("GitHub host");
    });

    it("reads an issue whole, and a task's issue", async () => {
        const api = createMockApi();
        const detail = await api.projectIssue("storefront", 428);
        expect(detail.body).toContain("<script>");
        expect(detail.comments.some((comment) => comment.hidden === "spam")).toBe(true);
        await expect(api.projectIssue("storefront", 1)).rejects.toThrow("Could not resolve");
        expect((await api.taskIssue("storefront", "shop-142"))?.number).toBe(142);
        expect(await api.taskIssue("storefront", "invoice-export")).toBeNull();
    });

    it("lists bonsai-lint's issues from its Linear team, by their keys", async () => {
        const api = createMockApi();
        expect(await api.projectIssueSource("bonsai-lint")).toEqual({
            kind: "linear",
            team: "BON",
        });
        expect(await api.projectIssueSource("storefront")).toEqual({ kind: "github" });
        const filter = { who: "anyone", state: "open", search: "", limit: 50 } as const;
        const open = await api.projectIssues("bonsai-lint", filter);
        expect(open.source.kind).toBe("linear");
        expect(open.total).toBeNull();
        expect(open.issues.map((issue) => issue.key)).toContain("BON-12");
        expect(open.issues.every((issue) => issue.comment_count === null)).toBe(true);
        // Marked the user's only in a list of their own, as the core marks a tracker's.
        expect(open.issues.some((issue) => issue.assigned_to_me)).toBe(false);
        const mine = await api.projectIssues("bonsai-lint", { ...filter, who: "assigned" });
        expect(mine.issues.map((issue) => [issue.key, issue.assigned_to_me])).toEqual([
            ["BON-12", true],
        ]);
        const asked = await api.projectIssues("bonsai-lint", { ...filter, who: "mentioned" });
        expect(asked.unavailable).toContain("Linear lists");
    });

    it("reads a tracker's issue by its key, and a task's, and GitHub's by its number", async () => {
        const api = createMockApi();
        const detail = await api.projectIssue("bonsai-lint", "BON-12");
        expect(detail.title).toContain("Rule engine");
        expect(detail.url).toContain("linear.app");
        await expect(api.projectIssue("bonsai-lint", "BON-99")).rejects.toThrow("not found");
        await expect(api.projectIssue("storefront", "BON-12")).rejects.toThrow("on GitHub");
        expect((await api.taskIssue("bonsai-lint", "rule-engine"))?.key).toBe("BON-12");
        // Started for GitHub's #57 before the repository moved to Linear: still read there.
        expect((await api.taskIssue("bonsai-lint", "issue-57"))?.number).toBe(57);
        expect((await api.projectIssue("bonsai-lint", 57)).key).toBeNull();
        // Its repository back on GitHub: the task's issue is still read, the view refuses its key.
        await api.projectIssueSourceSet("bonsai-lint", { kind: "github" });
        const kept = await api.taskIssue("bonsai-lint", "rule-engine");
        expect(kept?.url).toContain("linear.app/example/issue/BON-12");
        await expect(api.projectIssue("bonsai-lint", "BON-12")).rejects.toThrow("on GitHub");
    });

    it("sets a repository's source, refusing what the core refuses", async () => {
        const api = createMockApi();
        const site = "example.atlassian.net";
        const jira = { kind: "jira", site, project: "SHOP", jql: null } as const;
        await api.projectIssueSourceSet("storefront", jira);
        expect(await api.projectIssueSource("storefront")).toEqual(jira);
        const byJql = {
            kind: "jira",
            site,
            project: null,
            jql: "project = OPS ORDER BY created",
        } as const;
        await expect(api.projectIssueSourceSet("storefront", byJql)).rejects.toThrow("ORDER BY");
        const key = { kind: "jira", site, project: "9 lives", jql: null } as const;
        await expect(api.projectIssueSourceSet("storefront", key)).rejects.toThrow("project's key");
        const host = { ...jira, site: "not a host" };
        await expect(api.projectIssueSourceSet("storefront", host)).rejects.toThrow("hostname");
        const team = { kind: "linear", team: "  " } as const;
        await expect(api.projectIssueSourceSet("storefront", team)).rejects.toThrow("not named");
        await expect(api.projectIssueSourceSet(CHATS, { kind: "github" })).rejects.toThrow(
            "no repository",
        );
    });

    it("lists a tracker's issues only once signed in to it, as the sign-in comes back", async () => {
        // The sample's browser comes back after a second and a half, and each list takes a while.
        const api = createMockApi();
        const site = "example.atlassian.net";
        const jira = { kind: "jira", site, project: "SHOP", jql: null } as const;
        expect(await api.trackerSignIns()).toEqual([
            { tracker: "linear", who: "Ada Sample" },
            { tracker: "jira", who: null },
        ]);
        await expect(api.jiraSites()).rejects.toThrow("not signed in to Jira");
        await api.projectIssueSourceSet("storefront", jira);
        const filter = { who: "authored", state: "open", search: "", limit: 50 } as const;
        const out = await api.projectIssues("storefront", filter);
        expect(out).toMatchObject({ issues: [], sign_in: "jira" });
        await expect(api.projectIssue("storefront", "SHOP-98")).rejects.toThrow("signed in");

        const begun = await api.trackerSignInStart("jira");
        expect(begun.url).toContain("example.com");
        expect(await api.trackerSignInFinish(begun.id)).toEqual({
            tracker: "jira",
            who: "Ada Sample",
        });
        await expect(api.trackerSignInFinish(begun.id)).rejects.toThrow("no sign-in");
        expect((await api.jiraSites()).map((one) => one.url)).toContain(`https://${site}`);
        const mine = await api.projectIssues("storefront", filter);
        expect(mine.sign_in).toBeNull();
        expect(mine.issues.map((issue) => [issue.key, issue.url])).toEqual([
            ["SHOP-98", `https://${site}/browse/SHOP-98`],
        ]);

        await api.trackerSignOut("linear");
        const bonsai = await api.projectIssues("bonsai-lint", { ...filter, who: "anyone" });
        expect(bonsai.sign_in).toBe("linear");
    }, 10_000);

    it("matches the words typed as the core asks Jira: starts of words, a key or an address", async () => {
        const api = createMockApi();
        const site = "example.atlassian.net";
        await api.projectIssueSourceSet("storefront", {
            kind: "jira",
            site,
            project: "SHOP",
            jql: null,
        });
        await api.trackerSignInFinish((await api.trackerSignInStart("jira")).id);
        const keys = async (search: string) => {
            const filter = { who: "anyone", state: "open", search, limit: 50 } as const;
            const list = await api.projectIssues("storefront", filter);
            return list.issues.map((issue) => issue.key);
        };
        expect(await keys("")).toEqual(["SHOP-101", "SHOP-98", "SHOP-95"]);
        expect(await keys("inv")).toEqual(["SHOP-98"]);
        expect(await keys("VAT fie")).toEqual(["SHOP-98"]);
        expect(await keys("business")).toEqual(["SHOP-98"]);
        // Only the start of a word: the window's own match finds this one, Jira does not.
        expect(await keys("voice")).toEqual([]);
        expect(await keys("vat zzqq")).toEqual([]);
        expect(await keys("shop-98")).toEqual(["SHOP-98"]);
        expect(await keys(` https://${site}/browse/SHOP-98?focusedCommentId=1 `)).toEqual([
            "SHOP-98",
        ]);
        expect(await keys(`https://${site}/jira/browse/shop-95/`)).toEqual(["SHOP-95"]);
        // An address's path is read only as Jira writes it, as the core reads it.
        expect(await keys(`https://${site}/JIRA/BROWSE/SHOP-95`)).toEqual([]);
        expect(await keys("https://example-labs.atlassian.net/browse/SHOP-98")).toEqual([]);
        expect(await keys("SHOP-90")).toEqual([]);
    }, 10_000);
});

describe("the mock's removing", () => {
    it("refuses a task with unsaved work until told to remove it anyway", async () => {
        const api = createMockApi();
        await expect(api.taskRemove("storefront", "invoice-export", false)).rejects.toThrow(
            "uncommitted changes",
        );
        await api.taskRemove("storefront", "invoice-export", true);
        const storefront = (await api.overview()).find((project) => project.name === "storefront");
        expect(storefront?.tasks.map((task) => task.name)).not.toContain("invoice-export");
    });
});

describe("the mock's queue of waiting messages", () => {
    it("can be rewritten and emptied while it waits", async () => {
        const api = createMockApi();
        const [first] = await api.sessionEnqueue(3, "1st");
        await api.sessionEnqueue(3, "second");
        const edited = await api.sessionQueueEdit(3, first?.id ?? 0, "first");
        expect(edited.map((message) => message.text)).toEqual(["first", "second"]);
        const left = await api.sessionQueueEdit(3, first?.id ?? 0, " ");
        expect(left.map((message) => message.text)).toEqual(["second"]);
        await api.sessionSendQueued(3);
        expect(await api.sessionQueue(3)).toEqual([]);
    });

    it("sends the next one when a turn is stopped", async () => {
        const api = createMockApi();
        await api.sessionSend(3, "slow");
        await api.sessionEnqueue(3, "after");
        await api.sessionInterrupt(3);
        expect(await api.sessionQueue(3)).toEqual([]);
        const said = (await api.sessionEvents(3)).events;
        expect(said.at(-1)).toEqual({ type: "user_message", text: "after" });
    });

    it("sends one now ahead of the others", async () => {
        const api = createMockApi();
        await api.sessionEnqueue(3, "first");
        const queue = await api.sessionEnqueue(3, "second");
        await api.sessionSendNow(3, queue[1]?.id ?? 0);
        const left = await api.sessionQueue(3);
        expect(left.map((message) => message.text)).toEqual(["first"]);
        const said = (await api.sessionEvents(3)).events;
        expect(said.at(-1)).toEqual({ type: "user_message", text: "second" });
    });

    it("puts one first, never sending it into a turn it cannot stop", async () => {
        const api = createMockApi();
        await api.sessionSend(3, "hello");
        await api.sessionEnqueue(3, "first");
        const queue = await api.sessionEnqueue(3, "second");
        await api.sessionSendNow(3, queue[1]?.id ?? 0);
        const left = await api.sessionQueue(3);
        expect(left.map((message) => message.text)).toEqual(["second", "first"]);
        const said = (await api.sessionEvents(3)).events;
        expect(said.at(-1)).toEqual({ type: "user_message", text: "hello" });
    });
});

describe("the mock's mentions", () => {
    it("lists what a session can read, and sends a mention checked and listed", async () => {
        const api = createMockApi();
        const projects = await api.overview();
        const homeOf = (id: number) =>
            projects.find((project) =>
                project.tasks.some((task) => task.sessions.some((session) => session.id === id)),
            );
        const listed = await api.sessionReachable(3);
        expect(listed.map((session) => session.id)).not.toContain(3);
        expect(listed.length).toBeGreaterThan(0);
        // A repository's session reads only its own repository's.
        const home = homeOf(3)?.name;
        expect(listed.every((session) => session.project === home)).toBe(true);
        const other = listed[0]?.id ?? 0;
        await api.sessionSend(3, `see [@${other} it]`, [], [other]);
        const said = (await api.sessionEvents(3)).events.find(
            (event) => event.type === "user_message" && event.text.startsWith("see "),
        );
        expect(said).toMatchObject({ text: expect.stringContaining(`- session ${other} (`) });

        // One of another repository is refused before anything goes.
        const elsewhere = projects
            .filter((project) => project.name !== home && !project.chats)
            .flatMap((project) => project.tasks.flatMap((task) => task.sessions))[0];
        const away = elsewhere?.id ?? 0;
        await expect(api.sessionSend(3, "look", [], [away])).rejects.toThrow(
            `session ${away} cannot be mentioned here`,
        );
    });
});

describe("the mock's pull requests and issues", () => {
    it("offers a repository's to # and sends one listed under the message", async () => {
        const api = createMockApi();
        const projects = await api.overview();
        const storefront = projects.find((project) => project.name === "storefront");
        const session = storefront?.tasks.flatMap((task) => task.sessions)[0];
        const id = session?.id ?? 0;
        const listed = await api.projectGithubItems("storefront", "");
        expect(listed.unavailable).toBeNull();
        const kinds = new Set(listed.items.map((item) => item.kind));
        expect(kinds).toEqual(new Set(["pull", "issue"]));
        // GitHub counts both alike: no number twice.
        const numbers = listed.items.map((item) => item.number);
        expect(new Set(numbers).size).toBe(numbers.length);
        const one = await api.projectGithubItems("storefront", "412");
        expect(one.items.map((item) => item.title)).toEqual(["Fix the redirect loop after login"]);

        await api.projectGithubRead("storefront", [412]);
        await api.sessionSend(id, "see [#412 Fix]", [], [], [412]);
        const said = (await api.sessionEvents(id)).events.find(
            (event) => event.type === "user_message" && event.text.startsWith("see [#412"),
        );
        expect(said).toMatchObject({
            text: expect.stringContaining(
                '- pull request #412 ("Fix the redirect loop after login", open',
            ),
        });

        // A repository not on GitHub offers none and says why; a number that is not there is refused.
        const fsum = await api.projectGithubItems("fsum", "");
        expect(fsum.items).toEqual([]);
        expect(fsum.unavailable).toContain("known GitHub host");
        await expect(api.projectGithubRead("storefront", [9999])).rejects.toThrow(
            "#9999 cannot be mentioned",
        );
    });
});

describe("the mock's Claude Code models", () => {
    afterEach(() => {
        vi.useRealTimers();
    });

    it("lists each account's own: the main one's in full, work's shorter, side's unread", async () => {
        const api = createMockApi();
        const claude = (await api.agents()).find((agent) => agent.id === "claude");
        const values = (models: { value: string }[] | undefined) =>
            (models ?? []).map((model) => model.value);
        expect(values(claude?.models)).toEqual([
            "opus",
            "fable",
            "sonnet",
            "haiku",
            "claude-fable-5-1",
            "claude-fable-5",
            "claude-opus-5",
            "claude-opus-4-8",
            "claude-sonnet-5",
            "claude-haiku-4-5-20251001",
        ]);
        expect(claude?.model_default?.value).toBe("default");
        expect(Object.keys(claude?.account_models ?? {})).toEqual(["side", "work"]);
        expect(values(claude?.account_models.work?.models)).toEqual([
            "sonnet",
            "haiku",
            "claude-sonnet-5",
            "claude-haiku-4-5-20251001",
        ]);
        expect(claude?.account_models.side?.models.map((model) => model.name)).toEqual([
            "Opus",
            "Sonnet",
            "Haiku",
            "Fable",
        ]);
        // Haiku 4.5 takes no effort; Opus 4.8 no extra high.
        const haiku = claude?.models.find((model) => model.value === "claude-haiku-4-5-20251001");
        expect(haiku?.efforts).toEqual([]);
        const opus = claude?.models.find((model) => model.value === "claude-opus-4-8");
        expect(opus?.efforts).not.toContain("xhigh");
    });

    it("reads an account's again, after which one not read before lists the main one's", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const asked = api.modelsRefresh("claude", "side");
        await vi.advanceTimersByTimeAsync(1500);
        const read = await asked;
        expect(read.models.map((model) => model.name)).toContain("Fable 5.1");
        const claude = (await api.agents()).find((agent) => agent.id === "claude");
        expect(claude?.account_models.side).toEqual(read);
        // One read before stays as it was.
        const work = api.modelsRefresh("claude", "work");
        await vi.advanceTimersByTimeAsync(1500);
        expect((await work).models).toHaveLength(4);
    });
});

describe("the mock's agent setup", () => {
    it("installs an agent, then lets its models be chosen", async () => {
        const api = createMockApi();
        const setups = await api.agentSetups();
        expect(setups.map((setup) => setup.id)).toEqual([
            "claude",
            "codex",
            "opencode",
            "antigravity",
            "grok",
            "cursor",
        ]);
        expect(setups[2]?.installed).toBeNull();
        const installed = await api.agentInstall("opencode");
        expect(installed.configured).toBe(true);
        const chosen = await api.agentConfigure("opencode", ["openrouter/x-ai/grok-4.7"]);
        expect(chosen.models).toEqual(["openrouter/x-ai/grok-4.7"]);
        expect(chosen.default_model).toBe("openrouter/x-ai/grok-4.7");
        // Asked again without naming models, the choice stands.
        expect((await api.agentConfigure("opencode", null)).models).toEqual(chosen.models);
    });

    it("lets Cursor's default be chosen, and keeps it when its models are read again", async () => {
        const api = createMockApi();
        const cursor = (await api.agentSetups()).find((setup) => setup.id === "cursor");
        expect(cursor?.default_model).toBe("auto");
        const chosen = await api.agentDefaultModel("cursor", "gpt-6.2-sol");
        const others = (cursor?.models ?? []).filter((model) => model !== "gpt-6.2-sol");
        expect(chosen.models).toEqual(["gpt-6.2-sol", ...others]);
        expect(chosen.default_model).toBe("gpt-6.2-sol");
        const read = await api.modelsRefresh("cursor", null);
        expect(read.models.map((model) => model.value)).toEqual(chosen.models);
        await expect(api.agentDefaultModel("cursor", "nope")).rejects.toThrow();
        // Codex keeps its own default: there is none to choose.
        await expect(api.agentDefaultModel("codex", "gpt-6.2-sol")).rejects.toThrow();
    });
});

describe("the mock's MCP servers", () => {
    it("set up here come first, are named by their secrets only, and can be removed", async () => {
        const api = createMockApi();
        const before = await api.mcpServers();
        expect(before.every((server) => server.origin !== "swarmed")).toBe(true);
        const listed = await api.mcpSave({
            name: "tracker",
            command: "npx -y tracker",
            url: "",
            secrets: [["TRACKER_TOKEN", "s3cret"]],
            enabled: true,
        });
        expect(listed[0]).toMatchObject({ name: "tracker", origin: "swarmed", kind: "stdio" });
        expect(JSON.stringify(listed)).not.toContain("s3cret");
        expect(await api.mcpRemove("tracker")).toEqual(before);
    });
});

describe("the mock's built-in repolore", () => {
    afterEach(() => {
        vi.useRealTimers();
    });
    /** What a step returns once its waits have passed, without waiting for them. */
    const done = async <T>(step: Promise<T>): Promise<T> => {
        await vi.advanceTimersByTimeAsync(10_000);
        return step;
    };

    it("walks from not installed through waiting to on, and back off with its copy kept", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const printed: string[] = [];
        await api.onHookOutput((output) => {
            if (output.task === "builtin:repolore") {
                printed.push(output.line);
            }
        });
        const [first] = await done(api.builtinMcpServers());
        expect(first).toMatchObject({ name: "repolore", state: "missing", version: null });

        const off = await done(api.builtinMcpInstall("repolore"));
        expect(printed.at(-1)).toContain("repolore-mcp");
        expect(off).toMatchObject({ state: "off", home_ready: false });
        expect(off.existing?.folders.length).toBeGreaterThan(0);

        // The first copy is refused while a refresh runs; nothing is turned on.
        const refused = expect(api.builtinMcpTurnOn("repolore", true)).rejects.toThrow(
            "a refresh is running; try again when it is done",
        );
        await vi.advanceTimersByTimeAsync(10_000);
        await refused;
        const waiting = await done(api.builtinMcpTurnOn("repolore", true));
        expect(waiting.state).toBe("waiting");
        expect(waiting.registrations.map((each) => [each.client, each.runs_here])).toEqual([
            ["Claude Code", true],
            ["Codex", true],
            ["OpenCode", false],
        ]);
        expect(waiting).toMatchObject({
            old_server: { running: true, pid: 48213, relays: 2 },
            hook: true,
        });
        expect(waiting.sessions).toEqual([expect.objectContaining({ idle: true })]);

        // A step for the user is never run here.
        await expect(
            api.builtinMcpRemoveRegistration("repolore", "opencode:user"),
        ).rejects.toThrow();
        await done(api.builtinMcpRemoveRegistration("repolore", "claude:user"));
        expect(printed.at(-1)).toContain("~/.claude.json");
        const left = await done(api.builtinMcpRemoveRegistration("repolore", "codex:user"));
        expect(left.registrations.map((each) => each.key)).toEqual(["opencode:user"]);

        // The old server runs while the idle session holds it.
        const held = await done(api.builtinMcpCheck("repolore", false));
        expect(held).toMatchObject({ state: "waiting", registrations: [] });
        expect(held.old_server).not.toBeNull();
        const letGo = await done(api.builtinMcpRestartSessions("repolore"));
        expect(letGo.sessions).toEqual([]);
        expect(letGo.old_server).toEqual({ running: true, pid: 48213, relays: 1 });
        // Stopped, it is still in use while the session outside Swarmed is connected to it.
        const stopped = await done(api.builtinMcpCheck("repolore", false));
        expect(stopped).toMatchObject({
            state: "waiting",
            old_server: { running: false, pid: null, relays: 1 },
        });
        const on = await done(api.builtinMcpCheck("repolore", false));
        expect(on).toMatchObject({ state: "on", old_server: null, checked: "offline" });
        expect(on.checks.filter((check) => check.warning)).toHaveLength(1);
        expect(on.checks.every((check) => check.ok)).toBe(true);

        const full = await done(api.builtinMcpCheck("repolore", true));
        expect(full.checked).toBe("full");
        expect(full.checks.length).toBeGreaterThan(on.checks.length);
        await done(api.builtinMcpOpen("repolore"));
        expect((await done(api.builtinMcpServers()))[0]?.page_open).toBe(true);
        expect((await done(api.builtinMcpTrashOld("repolore"))).existing).toBeNull();

        const offAgain = await done(api.builtinMcpTurnOff("repolore"));
        expect(offAgain).toMatchObject({ state: "off", home_ready: true, page_open: false });
    });

    it("starts fresh with nothing chosen, which its page picks before the next check", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await done(api.builtinMcpInstall("repolore"));
        const fresh = await done(api.builtinMcpTurnOn("repolore", false));
        expect(fresh).toMatchObject({ state: "waiting", home_ready: false, page_open: false });
        await done(api.builtinMcpOpen("repolore"));
        const picked = await done(api.builtinMcpCheck("repolore", false));
        expect(picked).toMatchObject({ home_ready: true, page_open: true });
        // Turned off before anything was picked, it offers the copy again.
        const api2 = createMockApi();
        await done(api2.builtinMcpInstall("repolore"));
        await done(api2.builtinMcpTurnOn("repolore", false));
        const off = await done(api2.builtinMcpTurnOff("repolore"));
        expect(off).toMatchObject({ state: "off", home_ready: false });
        expect(off.existing).not.toBeNull();
    });
});

describe("the mock's search", () => {
    const ids = async (api: ReturnType<typeof createMockApi>, query: string) =>
        (await api.sessionsSearch(query)).map((hit) => hit.session_id);

    it("finds words said in a conversation that its title does not hold, and who said them", async () => {
        const api = createMockApi();
        const [hit, ...more] = await api.sessionsSearch("last OUTAGE");
        expect(more).toEqual([]);
        expect(hit).toMatchObject({
            session_id: 1,
            title: "Fix the redirect loop after login",
            project: "storefront",
            task: "fix-login-redirect",
            closed: false,
            by_user: true,
            matches: 1,
        });
        expect(hit?.snippet).toMatch(/^….* my notes from the last outage are in /);
        expect((await api.sessionsSearch("how the login redirect is built"))[0]?.by_user).toBe(
            false,
        );
    });

    it("has one hit for a session, with its newest place and how many there are", async () => {
        const [hit] = await createMockApi().sessionsSearch("a realistic height");
        expect(hit).toMatchObject({ session_id: 5, matches: 2000, by_user: false });
    });

    it("finds what was just said, and closed sessions too, saying so", async () => {
        const api = createMockApi();
        expect(await ids(api, "zebra crossing")).toEqual([]);
        await api.sessionSend(3, "Draw a zebra crossing");
        expect(await ids(api, "zebra crossing")).toEqual([3]);
        await api.sessionClose(3, false);
        expect(await api.sessionsSearch("zebra crossing")).toMatchObject([
            { session_id: 3, closed: true },
        ]);
    });

    it("finds nothing for no words, and nothing in what a tool said", async () => {
        const api = createMockApi();
        expect(await ids(api, "  ")).toEqual([]);
        expect(await ids(api, "Applied 1 edit")).toEqual([]);
    });
});

describe("the mock's tree", () => {
    it("says what the events said: a working session is still working when read again", async () => {
        const api = createMockApi();
        expect((await sessionOf(api, 3))?.status).toBe("idle");
        await api.sessionSend(3, "slow");
        expect((await sessionOf(api, 3))?.status).toBe("working");
        await api.sessionInterrupt(3);
        expect(await sessionOf(api, 3)).toMatchObject({ status: "idle", unread: true });
    });

    it("keeps a new session's title, from its first message and from a renaming", async () => {
        const api = createMockApi();
        const created = await api.sessionNew("storefront", "invoice-export", {
            agent: null,
            model: null,
            supervision: "auto",
            effort: null,
        });
        await api.sessionSend(created.id, "slow");
        expect((await sessionOf(api, created.id))?.title).toBe("slow");
        await api.sessionRename(created.id, "Slow work");
        expect((await sessionOf(api, created.id))?.title).toBe("Slow work");
    });

    it("lists pinned tasks first, and moves each among those pinned as it is", async () => {
        const api = createMockApi();
        // As the sidebar lists them with the others: the task put away is listed apart.
        const tasks = async () =>
            (await api.overview())
                .find((project) => project.name === "storefront")
                ?.tasks.filter((task) => task.done_at === null)
                .map((task) => `${task.name}${task.pinned ? " (pinned)" : ""}`);
        expect(await tasks()).toEqual([
            "fix-login-redirect (pinned)",
            "invoice-export",
            "shop-142",
        ]);
        await api.taskPin("storefront", "shop-142", true);
        await api.taskMove("storefront", "invoice-export", -5);
        expect(await tasks()).toEqual([
            "fix-login-redirect (pinned)",
            "shop-142 (pinned)",
            "invoice-export",
        ]);
        await api.taskPin("storefront", "fix-login-redirect", false);
        expect(await tasks()).toEqual([
            "shop-142 (pinned)",
            "fix-login-redirect",
            "invoice-export",
        ]);
        await api.sessionPin(2, true);
        expect((await sessionOf(api, 2))?.pinned).toBe(true);
    });
});

describe("the mock's agent", () => {
    it("answers `show` with an HTML view, then ends its turn", async () => {
        const api = createMockApi();
        const heard: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => heard.push(published.event));
        await api.sessionSend(3, "show the invoice totals");
        await expect
            .poll(() => heard.some((event) => event.type === "turn_done"), { timeout: 3000 })
            .toBe(true);
        const reply = heard.find((event) => event.type === "text");
        expect(reply?.type === "text" && reply.text).toContain("```html-view\n<style>");
    });

    it("answers `live` with a view under an id, which it then updates in place", async () => {
        vi.useFakeTimers();
        try {
            const api = createMockApi();
            await api.sessionSend(3, "live");
            await vi.advanceTimersByTimeAsync(10_000);
            const events = (await api.sessionEvents(3)).events;
            expect(events.at(-1)?.type).toBe("turn_done");
            const views = events.filter((event) => event.type === "view");
            expect(views.map((view) => view.type === "view" && view.html !== "")).toEqual([
                true,
                false,
                false,
                false,
            ]);
            const shown = toItems(events).filter(
                (item) =>
                    item.kind === "view" || item.kind === "view_updated" || item.kind === "tool",
            );
            const [view] = shown;
            if (view?.kind !== "view") {
                throw new Error("no view");
            }
            expect(view).toMatchObject({ id: "errors", title: "Errors in the last hour" });
            expect(view.html).toContain("swarmed.onData");
            // The calls are stood for by the view and its update lines, one for each update.
            expect(shown.slice(1)).toEqual([
                expect.objectContaining({ kind: "view_updated", of: view.key }),
                expect.objectContaining({ kind: "view_updated", of: view.key }),
                expect.objectContaining({ kind: "view_updated", of: view.key }),
            ]);
            // The view holds the data last sent, in which a new issue came up.
            expect(view.data).toMatchObject({
                issues: expect.arrayContaining([
                    expect.objectContaining({ issue: "Payment webhook signature mismatch" }),
                ]),
            });
            expect(view.dataKey).toBe(events.findLastIndex((event) => event.type === "view"));
        } finally {
            vi.useRealTimers();
        }
    });

    it("answers `screenshot` with a browser check whose last call returns an image", async () => {
        const api = createMockApi();
        const heard: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => heard.push(published.event));
        await api.sessionSend(3, "screenshot");
        await expect
            .poll(() => heard.some((event) => event.type === "turn_done"), { timeout: 5000 })
            .toBe(true);
        const images = heard.flatMap((event) =>
            event.type === "tool_result" ? (event.images ?? []) : [],
        );
        expect(images).toEqual([`${await api.attachmentsRoot()}/3/tool-shot-100-3-1.png`]);
        const [path = ""] = images;
        expect(await api.sessionImage(3, path)).toMatch(/^data:image\/png;base64,iVBORw0KGgo/);
        await expect(api.sessionImage(4, path)).rejects.toThrow("not an image kept");
    });

    it("answers `app` with a call whose server's app shows under it and calls its tools", async () => {
        const api = createMockApi();
        const heard: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => heard.push(published.event));
        await api.sessionSend(3, "app");
        await expect
            .poll(() => heard.some((event) => event.type === "turn_done"), { timeout: 5000 })
            .toBe(true);
        const app = heard.find((event) => event.type === "app");
        if (app?.type !== "app" || app.document === null) {
            throw new Error("no app");
        }
        expect(app.callable).toEqual(["chart", "refresh"]);
        const shown = await api.appUrl(3, app.tool_use_id, app.document, app.csp);
        expect(shown.reaches).toEqual(["https://api.invoices.example.com"]);
        expect(shown.refused).toEqual(["http://plain.example.com (not an https origin)"]);
        const called = await api.sessionAppCall(3, app.tool_use_id, "refresh", { months: 6 });
        expect(called).toMatchObject({ structuredContent: { bars: expect.any(Array) } });
        await expect(api.sessionAppCall(3, app.tool_use_id, "drop", {})).rejects.toThrow(
            "may not call",
        );
    });

    it("is given a better title while it writes its first reply, and only then", async () => {
        const api = createMockApi();
        const heard: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => heard.push(published.event));
        const created = await api.sessionNew("storefront", "invoice-export", {
            agent: null,
            model: null,
            supervision: "auto",
            effort: null,
        });
        const turn = async (message: string) => {
            heard.length = 0;
            await api.sessionSend(created.id, message);
            await expect.poll(() => heard.some((event) => event.type === "turn_done")).toBe(true);
            return heard.map((event) => event.type);
        };

        const first = await turn("fix the login redirect");
        const renamed = first.indexOf("renamed");
        // Between two pieces of the reply: what the store must not lose the text over.
        expect(first.slice(0, renamed)).toContain("text_delta");
        expect(first.slice(renamed, first.indexOf("text"))).toContain("text_delta");
        expect((await sessionOf(api, created.id))?.title).toBe(
            suggestedTitle("fix the login redirect"),
        );

        expect(await turn("and the tests")).not.toContain("renamed");
    });

    it("on Claude Code says how full the context is as a first turn starts, then as it goes", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        expect(contextUsage((await api.sessionEvents(11)).events)).toBeNull();
        const published: SessionEvent[] = [];
        await api.onSessionEvent((one) => published.push(one));
        await api.sessionSend(11, "hello");
        await vi.advanceTimersByTimeAsync(5000);
        const heard = published.filter((one) => one.session_id === 11).map((one) => one.event);
        const ended = heard.findIndex((event) => event.type === "turn_done");
        const during = heard.slice(0, ended);
        const start = contextUsage(during.filter((event) => event.type === "context_usage"));
        expect(start?.used).toBe(22_559);
        // The request's count moves the figure before the turn's end reports again.
        expect(during.some((event) => event.type === "context_now")).toBe(true);
        expect(contextUsage(during)?.used).toBeGreaterThan(22_559);
        // Never kept: the report after the turn's end stands for it.
        const kept = (await api.sessionEvents(11)).events;
        expect(kept.some((event) => event.type === "context_now")).toBe(false);
        expect(kept.filter((event) => event.type === "context_usage")).toHaveLength(2);
    });

    it("on Codex says what a plain reply used only at its end, counting nothing before", async () => {
        const api = createMockApi();
        expect((await sessionOf(api, 2))?.agent).toBe("codex");
        const heard: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => heard.push(published.event));
        await api.sessionSend(2, "fix the loop");
        await expect
            .poll(() => heard.some((event) => event.type === "turn_done"), { timeout: 3000 })
            .toBe(true);
        const done = heard.find((event) => event.type === "turn_done");
        expect(done?.type === "turn_done" && done.tokens).toEqual({ input: 6_480, output: 312 });
        const counting = heard.filter(
            (event) =>
                event.type === "turn_tokens" ||
                (event.type === "sub" && event.event.type === "turn_tokens"),
        );
        expect(counting).toEqual([]);
    });
});

describe("the mock's terminal", () => {
    it("says where its replay ends and where each piece of output starts", async () => {
        const api = createMockApi();
        const offsets: number[] = [];
        let printed = "";
        await api.onTerminalOutput((output) => {
            offsets.push(output.offset);
            printed += output.data;
        });
        expect(await api.terminalOpen(1, 80, 24)).toEqual({
            replay: "",
            end: 0,
            run: 0,
            ended: false,
        });
        await expect.poll(() => printed).not.toBe("");
        await api.terminalWrite(1, "ls");
        expect(offsets).toEqual([0, printed.length - 2]);
        const again = await api.terminalOpen(1, 80, 24);
        expect(again).toEqual({ replay: printed, end: printed.length, run: 0, ended: false });
    });

    it("starts an interactive helper that waits in its terminal, then reports once allowed", async () => {
        const api = createMockApi();
        const heard: SessionEvent[] = [];
        await api.onSessionEvent((event) => heard.push(event));
        await api.sessionSend(3, "helper");
        const helperOf = async () => {
            const tasks = (await api.overview()).flatMap((project) => project.tasks);
            return tasks.flatMap((task) => task.sessions).find((session) => session.interactive);
        };
        await expect.poll(helperOf).toBeDefined();
        const helper = await helperOf();
        expect(helper).toMatchObject({ parent: 3, spawned: true, status: "waiting" });
        const id = helper?.id ?? 0;
        const opened = await api.helperTerminalOpen(id, 80, 24);
        expect(opened.ended).toBe(false);
        expect(opened.replay).toContain("Do you want to let Claude read this artifact?");
        await expect(api.helperTerminalOpen(3, 80, 24)).rejects.toThrow("no interactive helper");
        await api.claudeTerminalWrite(id, "\r");
        const reported = () =>
            heard.some(
                ({ session_id, event }) =>
                    session_id === 3 && event.type === "user_message" && event.from_session === id,
            );
        await expect.poll(reported, { timeout: 3000 }).toBe(true);
        const statuses = heard.filter((event) => event.session_id === id).map((e) => e.status);
        expect(statuses).toEqual(["working", "idle"]);
    });

    it("starts a session beside its starter, and says so on the starter's id without keeping it", async () => {
        const api = createMockApi();
        const heard: SessionEvent[] = [];
        await api.onSessionEvent((event) => heard.push(event));
        await api.sessionSend(3, "beside");
        const told = heard.find(({ event }) => event.type === "beside");
        expect(told?.session_id).toBe(3);
        const id = told?.event.type === "beside" ? told.event.session_id : 0;
        const tasks = (await api.overview()).flatMap((project) => project.tasks);
        const started = tasks.flatMap((task) => task.sessions).find((one) => one.id === id);
        expect(started).toMatchObject({ parent: 3, spawned: true, status: "working" });
        // The tree has the new session before the window is told to show it.
        const treeChanged = heard.findIndex(({ event }) => event.type === "tree_changed");
        expect(treeChanged).toBeGreaterThan(-1);
        expect(treeChanged).toBeLessThan(heard.findIndex(({ event }) => event.type === "beside"));
        const kept = (await api.sessionEvents(3)).events;
        expect(kept.some((event) => event.type === "beside")).toBe(false);
    });

    it("shows a Claude Code again on the same command, and another run on another", async () => {
        const api = createMockApi();
        const heard: { run: number; ended: boolean }[] = [];
        await api.onClaudeTerminalOutput(({ run, ended }) => heard.push({ run, ended }));
        const first = await api.claudeTerminalOpen(1, "vim", 80, 24);
        await expect.poll(() => heard).toEqual([{ run: first.run, ended: false }]);
        expect((await api.claudeTerminalOpen(1, "vim", 80, 24)).run).toBe(first.run);
        const other = await api.claudeTerminalOpen(1, "privacy-settings", 80, 24);
        expect(other.run).not.toBe(first.run);
        await api.claudeTerminalWrite(1, "q");
        expect(heard.at(-1)).toEqual({ run: other.run, ended: true });
    });
});

describe("the mock's pasted images", () => {
    const PNG = "iVBORw0KGgo=";
    afterEach(() => vi.useRealTimers());

    it("keeps them as the session's own, attaches them by path and shows them again", async () => {
        const api = createMockApi();
        const root = await api.attachmentsRoot();
        const [path] = await api.sessionImagesKeep(3, [PNG]);
        expect(path).toBe(`${root}/3/pasted-1.png`);
        expect(await api.sessionImage(3, path ?? "")).toBe(`data:image/png;base64,${PNG}`);
        await expect(api.sessionImage(4, path ?? "")).rejects.toThrow("not an image kept");
        await expect(api.sessionImagesKeep(3, ["SUkqAA=="])).rejects.toThrow("a TIFF image");
    });

    it("reads an image of the session's worktree to draw on, and nothing else", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const projects = await api.overview();
        const home = projects
            .flatMap((project) => project.tasks)
            .find((task) => task.name === "fix-login-redirect");
        const id = home?.sessions[0]?.id ?? 0;
        const worktree = home?.worktree_path ?? "";
        // What a read gives once the sample has taken its time over it, or why it was refused.
        const read = async (path: string) => {
            const done = api.sessionWorktreeImage(id, path).then(
                (address) => address.slice(0, 22),
                (error: unknown) => String(error),
            );
            await vi.advanceTimersByTimeAsync(FILE_READS_IN);
            return done;
        };
        expect(await read(`${worktree}/public/logo.png`)).toBe("data:image/png;base64,");
        // The + button hands it out, so the sample has a file to draw on.
        expect(await api.pickFiles()).toContain(`${worktree}/public/logo.png`);
        expect(await read("/Users/you/Desktop/login-error.png")).toContain(
            "not a path inside the worktree",
        );
        expect(await read(`${worktree}/public/icons/check.svg`)).toContain("agents read only");
        expect(await read(`${worktree}/README.md`)).toBe(
            "Error: `README.md` cannot be attached: agents read only PNG, JPEG, GIF and WebP images",
        );
    });
});

/** What a version's read gives once the sample has taken its time over it. */
const settled = async <T>(read: Promise<T>): Promise<T> => {
    await vi.advanceTimersByTimeAsync(VERSION_READS_IN);
    return read;
};

describe("the mock's changed files, as they were and as they are", () => {
    afterEach(() => vi.useRealTimers());

    it("lists images changed, added and deleted, a changed page, README and TIFF", async () => {
        const api = createMockApi();
        const changes = await api.taskChanges("storefront", "fix-login-redirect");
        expect(changes.map((change) => [change.path, change.kind])).toEqual(
            expect.arrayContaining([
                ["public/logo.png", "modified"],
                ["public/icons/check.svg", "added"],
                ["public/index.html", "modified"],
                ["README.md", "modified"],
                ["docs/scan.tiff", "modified"],
                ["public/favicon.png", "deleted"],
            ]),
        );
    });

    it("gives each text file a diff that agrees with its counts and its versions", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const changes = await api.taskChanges("storefront", "fix-login-redirect");
        for (const path of ["public/index.html", "README.md", "public/icons/check.svg"]) {
            const change = changes.find((one) => one.path === path);
            const lines = parseDiff((await api.taskDiff("storefront", "x", path)).text);
            const count = (kind: string) => lines.filter((line) => line.kind === kind).length;
            expect([count("added"), count("removed")]).toEqual([change?.added, change?.removed]);
            // The file as it is, read again from its diff: the lines kept and those added.
            const after = lines
                .filter((line) => line.kind === "context" || line.kind === "added")
                .map((line) => `${line.text}\n`)
                .join("");
            const now = await settled(api.taskChangeVersion("storefront", "x", path, "new"));
            const written = now.kind === "image" ? atob(now.address.split(",")[1] ?? "") : now;
            expect(now.kind === "text" ? now.text : written).toBe(after);
        }
        const binary = (path: string) => api.taskDiff("storefront", "x", path);
        expect((await binary("public/logo.png")).text).toContain("Binary files");
        expect((await binary("docs/scan.tiff")).text).toContain("Binary files");
        const favicon = await api.taskDiff("storefront", "x", "public/favicon.png");
        const removed = parseDiff(favicon.text).filter((line) => line.kind === "removed");
        expect(removed.map((line) => line.text)).toEqual(["logo.png"]);
    });

    it("reads the logo's two versions as checked images of their own", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const read = (side: "old" | "new") =>
            settled(
                api.taskChangeVersion("storefront", "fix-login-redirect", "public/logo.png", side),
            );
        const [old, now] = [await read("old"), await read("new")];
        expect(old.kind === "image" && old.address.startsWith("data:image/png;base64,")).toBe(true);
        expect(now.kind === "image" && now.bytes > 0).toBe(true);
        expect(old).not.toEqual(now);
    });

    it("has no old SVG, a new one as an image, and the page and README as text", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const read = (path: string, side: "old" | "new") =>
            settled(api.taskChangeVersion("storefront", "fix-login-redirect", path, side));
        expect(await read("public/icons/check.svg", "old")).toEqual({ kind: "absent" });
        const icon = await read("public/icons/check.svg", "new");
        expect(icon.kind === "image" && icon.address.startsWith("data:image/svg+xml;")).toBe(true);
        const page = await read("public/index.html", "new");
        expect(page.kind === "text" && page.text.includes('href="styles.css"')).toBe(true);
        const before = await read("public/index.html", "old");
        expect(before.kind === "text" && before.text.includes("styles.css")).toBe(false);
        const readme = await read("README.md", "new");
        expect(readme.kind === "text" && readme.text.startsWith("# Storefront\n")).toBe(true);
    });

    it("reads the logo of turn 1 of the first session, and refuses a turn with no checkpoints", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const turn = await settled(api.sessionTurnVersion(1, 1, "public/logo.png", "new"));
        const task = await settled(
            api.taskChangeVersion("storefront", "fix-login-redirect", "public/logo.png", "new"),
        );
        expect(turn).toEqual(task);
        await expect(api.sessionTurnVersion(1, 9, "public/logo.png", "old")).rejects.toThrow(
            "keeps no checkpoints",
        );
        await expect(api.sessionTurnOpen(1, 9, "public/logo.png", "old")).rejects.toThrow(
            "keeps no checkpoints",
        );
    });

    it("refuses a path out of the worktree, as the core does, reading or opening", async () => {
        const api = createMockApi();
        const outside = "is not a path inside the worktree";
        await expect(
            api.taskChangeVersion("storefront", "x", "../secrets.txt", "new"),
        ).rejects.toThrow(outside);
        await expect(api.sessionTurnVersion(1, 1, "public/../../x", "old")).rejects.toThrow(
            outside,
        );
        await expect(api.taskChangeOpen("storefront", "x", "/etc/passwd", "old")).rejects.toThrow(
            outside,
        );
        await expect(api.sessionTurnOpen(1, 1, "a/../../b", "new")).rejects.toThrow(outside);
        await expect(
            api.taskChangeOpen("storefront", "x", "public/logo.png", "old"),
        ).resolves.toBeUndefined();
        await expect(api.sessionTurnOpen(1, 1, "public/logo.png", "new")).resolves.toBeUndefined();
    });
});

describe("the mock's changed files, opened in the system's viewer", () => {
    afterEach(() => vi.useRealTimers());

    it("says which versions the viewer opens, as the core sets `opens`", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const read = (path: string, side: "old" | "new") =>
            settled(api.taskChangeVersion("storefront", "fix-login-redirect", path, side));
        for (const side of ["old", "new"] as const) {
            expect(await read("docs/scan.tiff", side)).toMatchObject({
                kind: "other",
                what: "a TIFF image",
                opens: true,
            });
            expect(await read("README.md", side)).toMatchObject({ kind: "text", opens: false });
            expect(await read("public/index.html", side)).toMatchObject({ opens: false });
        }
        // A link with an image's name is no file's contents.
        expect(await read("public/favicon.png", "old")).toEqual({
            kind: "other",
            what: "a link",
            bytes: 8,
            opens: false,
        });
        expect(await read("public/favicon.png", "new")).toEqual({ kind: "absent" });
    });

    it("opens only an image's or a PDF's file, refusing the rest in the core's words", async () => {
        const api = createMockApi();
        const open = (path: string, side: "old" | "new") =>
            api.taskChangeOpen("storefront", "fix-login-redirect", path, side);
        await expect(open("docs/scan.tiff", "old")).resolves.toBeUndefined();
        await expect(open("docs/scan.tiff", "new")).resolves.toBeUndefined();
        const named = "only an image or a PDF is opened in the system's viewer";
        await expect(open("README.md", "new")).rejects.toThrow(
            `could not open README.md: ${named}`,
        );
        await expect(open("public/icons/check.svg", "new")).rejects.toThrow(named);
        await expect(api.sessionTurnOpen(1, 1, "README.md", "old")).rejects.toThrow(named);
        await expect(open("public/favicon.png", "old")).rejects.toThrow(
            "could not open public/favicon.png: it is a link, not a file",
        );
        // The worktree's file is looked for there, not in a version.
        await expect(open("public/favicon.png", "new")).rejects.toThrow(
            /^could not open public\/favicon\.png: there is no such file$/,
        );
        await expect(open("public/icons/check.png", "old")).rejects.toThrow(
            "there is no such file in that version",
        );
    });
});

describe("the mock's browsers", () => {
    const view = { width: 640, height: 480, scale: 1 };

    it("start with the pane, draw the tab shown, follow where it goes and stop", async () => {
        const api = createMockApi();
        const tasks = (await api.overview()).flatMap((project) => project.tasks);
        const running = tasks.find((task) => task.browser);
        const idle = tasks.find((task) => !(task.browser || task.archived || task.done_at));
        if (!(running && idle)) {
            throw new Error(
                "the sample data has a task whose browser runs, and one whose does not",
            );
        }
        expect((await api.browserState(running.id)).running).toBe(true);
        const heard: BrowserEvent[] = [];
        await api.onBrowserEvent((event) => heard.push(event));

        const shown = await api.browserShow(idle.id, null, view);
        const tab = shown.shown ?? "";
        expect(shown.running).toBe(true);
        expect(heard.some((event) => event.kind === "frame" && event.tab === tab)).toBe(true);
        await api.browserGo(idle.id, tab, { address: "localhost:3000/console" });
        const lines = await api.browserConsole(idle.id, tab);
        expect(lines.map((line) => line.text)).toEqual([
            "hello from http://localhost:3000/console",
        ]);
        await expect(
            api.browserGo(idle.id, tab, { address: "localhost:9/refused" }),
        ).rejects.toThrow("ERR_CONNECTION_REFUSED");
        const marked = (await api.overview()).flatMap((project) => project.tasks);
        expect(marked.find((task) => task.id === idle.id)?.browser).toBe(true);

        // Hidden and shown again, the pane is on the tab it was on, not back on the first.
        const second = await api.browserTabNew(idle.id, null);
        await api.browserShow(idle.id, second, view);
        heard.length = 0;
        await api.browserHide(idle.id);
        // Said once it hid the tab, so that a pane in another window shows it again.
        expect(heard).toEqual([
            expect.objectContaining({ kind: "state", task_id: idle.id, shown: null }),
        ]);
        heard.length = 0;
        await api.browserHide(idle.id);
        expect(heard).toEqual([]);
        expect((await api.browserShow(idle.id, null, view)).shown).toBe(second);

        await api.browserStop(idle.id);
        expect((await api.browserState(idle.id)).running).toBe(false);
        await expect(api.browserText(idle.id, "late")).rejects.toThrow("not running");
    });

    it("are acted in by the agent's tools on `browse`, in a tab the pane follows", async () => {
        const api = createMockApi();
        const session = 3;
        const task = (await api.overview())
            .flatMap((project) => project.tasks)
            .find((one) => one.sessions.some((known) => known.id === session));
        if (!task) {
            throw new Error("the sample session has a task");
        }
        const heard: BrowserEvent[] = [];
        await api.onBrowserEvent((event) => heard.push(event));
        const said: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => said.push(published.event));
        await api.browserShow(task.id, null, view);
        await api.sessionSend(session, "browse");
        await expect
            .poll(() => said.some((event) => event.type === "turn_done"), { timeout: 5000 })
            .toBe(true);
        const asked = heard.find((event) => event.kind === "show");
        expect(asked?.kind === "show" && asked.session_id).toBe(session);
        const state = await api.browserState(task.id);
        const own = state.tabs.filter((tab) => tab.acted_by === session);
        expect(own.map((tab) => tab.url)).toEqual(["http://localhost:5173/products"]);
        expect(state.shown).toBe(own[0]?.id);
        const failed = said.some((event) => event.type === "tool_result" && event.is_error);
        expect(failed).toBe(false);
    });

    it("pick a part of the page with a click and list it under a message to the session", async () => {
        const api = createMockApi();
        const session = 3;
        const task = (await api.overview())
            .flatMap((project) => project.tasks)
            .find((one) => one.sessions.some((known) => known.id === session));
        if (!task) {
            throw new Error("the sample session has a task");
        }
        const state = await api.browserShow(task.id, null, view);
        await api.browserGo(task.id, state.shown ?? "", { address: "localhost:3000/shop" });
        const ended = api.browserPick(task.id, session);
        await api.browserPickEnd(task.id);
        expect(await ended).toBeNull();

        const picking = api.browserPick(task.id, session);
        const move = { kind: "move" as const, button: "none" as const, buttons: 0, click_count: 0 };
        const held = { alt: false, ctrl: false, meta: false, shift: false };
        const at = { x: 40, y: 180, delta_x: 0, delta_y: 0, modifiers: held };
        await api.browserMouse(task.id, { ...at, ...move });
        await api.browserMouse(task.id, {
            ...at,
            kind: "down",
            button: "left",
            buttons: 1,
            click_count: 1,
        });
        const element = await picking;
        expect(element).toMatchObject({
            number: 1,
            tag: "li",
            label: 'li "Linen shirt: 49 €" on /shop',
        });
        expect(await api.sessionElements(session, [1])).toEqual([element]);
        await expect(api.sessionElements(session, [2])).rejects.toThrow("element 2 was not picked");

        const said: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => said.push(published.event));
        await api.sessionSend(session, "make it blue [Element 1: li]", [], [], [], [1]);
        const sent = said.find((event) => event.type === "user_message");
        expect(sent?.type === "user_message" && sent.text).toContain(
            '- element 1: li "Linen shirt',
        );
    });

    it("offer to install one when the program set is missing", async () => {
        const api = createMockApi();
        const settings = await api.settings();
        await api.setSettings({ ...settings, browser_program: "/missing/chrome" });
        expect((await api.browserSetup()).name).toBeNull();
        const task = (await api.overview())[0]?.tasks[0];
        await expect(api.browserOpen(task?.id ?? 0)).rejects.toThrow("no Google Chrome");
    });
});

describe("the mock's devices", () => {
    afterEach(() => vi.useRealTimers());

    const tasksOf = async (api: Api) => (await api.overview()).flatMap((project) => project.tasks);
    const named = async (api: Api, name: string) => {
        const found = (await tasksOf(api)).find((task) => task.name === name);
        if (!found) {
            throw new Error(`the sample data has ${name}`);
        }
        return found;
    };

    it("run one booted and one booting in the sample, the booting one booted a minute on", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const redirect = await named(api, "fix-login-redirect");
        expect(redirect.devices).toEqual([{ platform: "ios", ready: true, windowed: true }]);
        const ios = await api.deviceState(redirect.id, "ios");
        expect(ios).toMatchObject({ made: true, running: true, ready: true });
        expect(ios.name).toBe("storefront/fix-login-redirect (Swarmed)");
        expect((await named(api, "shop-142")).devices).toEqual([
            { platform: "android", ready: false, windowed: false },
        ]);
        await vi.advanceTimersByTimeAsync(SAMPLE_BOOTED_AFTER);
        expect((await named(api, "shop-142")).devices).toEqual([
            { platform: "android", ready: true, windowed: false },
        ]);
    });

    it("start one made, then booting, said by the tree, resolve once booted, and stop it", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const told: SessionEvent[] = [];
        await api.onSessionEvent((event) => told.push(event));
        const idle = await named(api, "rule-engine");
        expect((await api.deviceState(idle.id, "android")).made).toBe(false);

        const opened = api.deviceOpen(idle.id, "android");
        // Written down as being made at once, as the core does: booting, not made, no id.
        await vi.advanceTimersByTimeAsync(0);
        expect((await named(api, "rule-engine")).devices).toEqual([
            { platform: "android", ready: false, windowed: false },
        ]);
        expect(told.at(-1)).toMatchObject({ session_id: 0, event: { type: "tree_changed" } });
        expect(await api.deviceState(idle.id, "android")).toMatchObject({
            running: true,
            ready: false,
            made: false,
            id: null,
        });
        await vi.advanceTimersByTimeAsync(MADE_IN);
        expect(await api.deviceState(idle.id, "android")).toMatchObject({
            made: true,
            id: "emulator-5554",
        });
        await vi.advanceTimersByTimeAsync(BOOTS_IN);
        expect(await opened).toMatchObject({ running: true, ready: true, id: "emulator-5554" });
        expect((await named(api, "rule-engine")).devices).toEqual([
            { platform: "android", ready: true, windowed: false },
        ]);

        await api.deviceStop(idle.id, "android");
        const stopped = await api.deviceState(idle.id, "android");
        expect(stopped).toMatchObject({ made: true, running: false, id: "emulator-5554" });
        expect((await named(api, "rule-engine")).devices).toEqual([]);

        // Made already, it only boots.
        const again = api.deviceOpen(idle.id, "android");
        await vi.advanceTimersByTimeAsync(BOOTS_IN);
        expect(await again).toMatchObject({ running: true, ready: true });
    });

    it("refuse a start stopped while its device was made, which stays unmade", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const idle = await named(api, "rule-engine");
        const opened = api.deviceOpen(idle.id, "ios");
        const refusal = expect(opened).rejects.toThrow("it was stopped while it was made");
        await vi.advanceTimersByTimeAsync(MADE_IN / 2);
        await api.deviceStop(idle.id, "ios");
        expect((await named(api, "rule-engine")).devices).toEqual([]);
        await vi.advanceTimersByTimeAsync(MADE_IN);
        await refusal;
        expect(await api.deviceState(idle.id, "ios")).toMatchObject({
            made: false,
            running: false,
            id: null,
        });
    });

    it("start a device once at a time, a second start waiting on the first", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const idle = await named(api, "rule-engine");
        const first = api.deviceOpen(idle.id, "ios");
        const second = api.deviceOpen(idle.id, "ios");
        await vi.advanceTimersByTimeAsync(MADE_IN + BOOTS_IN);
        expect(await first).toMatchObject({ ready: true });
        expect(await second).toMatchObject({ ready: true });
        expect((await named(api, "rule-engine")).devices).toEqual([
            { platform: "ios", ready: true, windowed: true },
        ]);
    });

    it("refuse a start past the settings' count, for a platform not picked, and in a chat", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const one = await named(api, "rule-engine");
        const opened = api.deviceOpen(one.id, "ios");
        await vi.advanceTimersByTimeAsync(MADE_IN + BOOTS_IN);
        await opened;
        const other = await named(api, "rust-support");
        await expect(api.deviceOpen(other.id, "ios")).rejects.toThrow(
            "the iOS device of `rust-support`: the settings allow 4 at once, and as many run already: stop one, or allow more in Settings",
        );

        await api.deviceStop(one.id, "ios");
        const settings = await api.settings();
        await api.setSettings({ ...settings, ios_device_type: "" });
        await expect(api.deviceOpen(other.id, "ios")).rejects.toThrow(
            "no device is picked for it: pick one in Settings",
        );
        const chat = (await api.overview()).find((project) => project.chats)?.tasks[0];
        await expect(api.deviceOpen(chat?.id ?? 0, "android")).rejects.toThrow(
            "a chat has no device",
        );
    });

    it("offer what to pick after a moment, or why a platform offers nothing", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const asked = api.deviceChoices();
        await vi.advanceTimersByTimeAsync(CHOICES_READ_IN);
        const choices = await asked;
        expect(choices.ios?.device_types.map((one) => one.name)).toContain("iPhone 17 Pro");
        expect(choices.android?.avds).toContain("Pixel_9_API_36");
        expect(choices.ios_missing).toBeNull();

        const settings = await api.settings();
        await api.setSettings({ ...settings, android_sdk: "/opt/missing-sdk" });
        const missing = api.deviceChoices();
        await vi.advanceTimersByTimeAsync(CHOICES_READ_IN);
        expect(await missing).toMatchObject({
            android: null,
            android_missing: expect.stringContaining("no Android emulator is in /opt/missing-sdk"),
            ios_missing: null,
        });
        const shop = await named(api, "rule-engine");
        await expect(api.deviceOpen(shop.id, "android")).rejects.toThrow("no Android emulator");

        await api.setSettings({ ...settings, android_sdk: "/bare" });
        const bare = api.deviceChoices();
        await vi.advanceTimersByTimeAsync(CHOICES_READ_IN);
        expect(await bare).toMatchObject({
            ios: null,
            ios_missing: "Xcode was not found: the iOS Simulator comes with it",
            android: null,
        });
    });

    it("say how each emulator runs: as it started while it runs, else as the settings say", async () => {
        const api = createMockApi();
        const windowed = await named(api, "invoice-export");
        expect(windowed.devices).toEqual([{ platform: "android", ready: true, windowed: true }]);
        expect(await api.deviceState(windowed.id, "android")).toMatchObject({
            running: true,
            windowed: true,
        });
        const shop = await named(api, "shop-142");
        expect((await api.deviceState(shop.id, "android")).windowed).toBe(false);
        const idle = await named(api, "rule-engine");
        expect((await api.deviceState(idle.id, "android")).windowed).toBe(false);
        expect((await api.deviceState(idle.id, "ios")).windowed).toBe(true);
        const settings = await api.settings();
        await api.setSettings({ ...settings, android_display: "window" });
        expect((await api.deviceState(idle.id, "android")).windowed).toBe(true);
        expect((await api.deviceState(shop.id, "android")).windowed).toBe(false);
        // Its mark in the tree says the same, whatever the settings say now.
        expect((await named(api, "shop-142")).devices[0]?.windowed).toBe(false);
    });

    it("start an emulator with a window in window display, its mark saying so", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const settings = await api.settings();
        await api.setSettings({ ...settings, android_display: "window" });
        const idle = await named(api, "rule-engine");
        const opened = api.deviceOpen(idle.id, "android");
        await vi.advanceTimersByTimeAsync(MADE_IN + BOOTS_IN);
        await opened;
        expect((await named(api, "rule-engine")).devices).toEqual([
            { platform: "android", ready: true, windowed: true },
        ]);
        // Turned back to the pane, the one that runs keeps its window.
        await api.setSettings({ ...settings, android_display: "pane" });
        expect((await api.deviceState(idle.id, "android")).windowed).toBe(true);
    });

    it("fail to read an emulator for a while on `device unread`, then read it again", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const shop = await named(api, "shop-142");
        const created = await api.sessionNew("storefront", "shop-142", {
            agent: null,
            model: null,
            supervision: "auto",
            effort: null,
        });
        await api.sessionSend(created.id, "device unread");
        await vi.advanceTimersByTimeAsync(0);
        const read = () =>
            api.deviceState(shop.id, "android").then(
                () => "read",
                (error: unknown) => String(error),
            );
        // However often it is read meanwhile, as a pane shown again may read it twice.
        expect(await read()).toContain("its record could not be read");
        expect(await read()).toContain("its record could not be read");
        await vi.advanceTimersByTimeAsync(UNREADABLE_FOR);
        expect(await read()).toBe("read");
    });

    it("draw an emulator in the pane only between show and hide, and refuse as the core", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const frames: number[] = [];
        await api.onDeviceEvent((event) => event.kind === "frame" && frames.push(event.task_id));
        const shop = await named(api, "shop-142");
        const viewport = { width: 360, height: 800, scale: 2 };
        await api.deviceShow(shop.id, viewport);
        expect(frames).toEqual([shop.id]);
        await api.deviceTouch(shop.id, { id: 0, x: 0.5, y: 0.5, down: true });
        await api.deviceTouch(shop.id, { id: 0, x: 0.5, y: 0.5, down: false });
        await api.deviceKey(shop.id, { key: "GoHome", down: true });
        await api.deviceText(shop.id, "linen");
        await api.deviceWheel(shop.id, { x: 0.5, y: 0.5, dx: 0, dy: 0.05 });
        expect(frames.length).toBe(6);
        await api.deviceHide(shop.id);
        await api.deviceKey(shop.id, { key: "GoHome", down: false });
        await vi.advanceTimersByTimeAsync(2000);
        expect(frames.length).toBe(6);

        const windowed = await named(api, "invoice-export");
        await expect(api.deviceShow(windowed.id, viewport)).rejects.toThrow(
            "the Android device of `invoice-export`: it runs in a window of its own",
        );
        const idle = await named(api, "rule-engine");
        await expect(api.deviceShow(idle.id, viewport)).rejects.toThrow(
            "the Android device of `rule-engine`: it is not running: start it first",
        );
        await expect(api.deviceTouch(idle.id, { id: 0, x: 0, y: 0, down: true })).rejects.toThrow(
            "it is not running",
        );
    });

    it("send pictures in their own pixels: the room times its scale, never past the phone's", async () => {
        const api = createMockApi();
        const sizes: [number, number][] = [];
        await api.onDeviceEvent(
            (event) => event.kind === "frame" && sizes.push([event.width, event.height]),
        );
        const shop = await named(api, "shop-142");
        await api.deviceShow(shop.id, { width: 360, height: 800, scale: 2 });
        await api.deviceShow(shop.id, { width: 1000, height: 3000, scale: 2 });
        expect(sizes).toEqual([
            [720, 1600],
            [1080, 2400],
        ]);
    });

    it("take the wheel as a finger dragged, lifted 150 ms after the last scroll", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const frames: number[] = [];
        await api.onDeviceEvent((event) => event.kind === "frame" && frames.push(event.task_id));
        const shop = await named(api, "shop-142");
        await api.deviceShow(shop.id, { width: 360, height: 800, scale: 1 });
        await vi.advanceTimersByTimeAsync(1000);
        const scroll = { x: 0.5, y: 0.6, dx: 0, dy: 0.01 };
        // Pressed at the third, past a tap's slop, then held past the ripple of its press.
        for (let at = 0; at < 8; at += 1) {
            await api.deviceWheel(shop.id, scroll);
            await vi.advanceTimersByTimeAsync(100);
        }
        await api.deviceWheel(shop.id, scroll);
        const drawn = frames.length;
        await vi.advanceTimersByTimeAsync(100);
        expect(frames.length).toBe(drawn);
        await vi.advanceTimersByTimeAsync(60);
        expect(frames.length).toBeGreaterThan(drawn);
    });

    it("say an emulator's pictures were hidden, once there were some, for another window to ask again", async () => {
        const api = createMockApi();
        const said: DeviceEvent[] = [];
        await api.onDeviceEvent((event) => event.kind !== "frame" && said.push(event));
        const shop = await named(api, "shop-142");
        await api.deviceHide(shop.id);
        expect(said).toEqual([]);
        await api.deviceShow(shop.id, { width: 360, height: 800, scale: 1 });
        await api.deviceHide(shop.id);
        expect(said).toEqual([{ kind: "hidden", task_id: shop.id }]);
    });

    it("lose an emulator's picture on `device lost`, until it is shown again", async () => {
        const api = createMockApi();
        const events: DeviceEvent[] = [];
        await api.onDeviceEvent((event) => events.push(event));
        const shop = await named(api, "shop-142");
        const created = await api.sessionNew("storefront", "shop-142", {
            agent: null,
            model: null,
            supervision: "auto",
            effort: null,
        });
        const viewport = { width: 360, height: 800, scale: 1 };
        await api.deviceShow(shop.id, viewport);
        await api.sessionSend(created.id, "device lost");
        await expect.poll(() => events.some((event) => event.kind === "lost")).toBe(true);
        expect(events.find((event) => event.kind === "lost")).toMatchObject({
            task_id: shop.id,
            reason: "the link to the emulator reset and did not come back",
        });
        const frames = () => events.filter((event) => event.kind === "frame").length;
        const before = frames();
        await api.deviceKey(shop.id, { key: "GoHome", down: true });
        expect(frames()).toBe(before);
        await api.deviceShow(shop.id, viewport);
        expect(frames()).toBe(before + 1);
    });

    it("stop the pictures of an emulator that stops", async () => {
        const api = createMockApi();
        const frames: number[] = [];
        await api.onDeviceEvent((event) => event.kind === "frame" && frames.push(event.task_id));
        const shop = await named(api, "shop-142");
        await api.deviceShow(shop.id, { width: 360, height: 800, scale: 1 });
        await api.deviceStop(shop.id, "android");
        await expect(api.deviceKey(shop.id, { key: "a", down: true })).rejects.toThrow(
            "it is not running",
        );
        expect(frames).toEqual([shop.id]);
    });

    it("open the pane for an agent's emulator in pane display, as it starts", async () => {
        const api = createMockApi();
        const session = 3;
        const shown: DeviceEvent[] = [];
        await api.onDeviceEvent((event) => event.kind === "show" && shown.push(event));
        await api.sessionSend(session, "device android");
        await expect.poll(() => shown.length, { timeout: 5000 }).toBe(1);
        expect(shown[0]).toMatchObject({ kind: "show", session_id: session });
    }, 15_000);

    it("are started by the agent on `device`, whose call answers with the simulator's id", async () => {
        const api = createMockApi();
        const session = 3;
        const said: SessionEvent["event"][] = [];
        await api.onSessionEvent((published) => said.push(published.event));
        await api.sessionSend(session, "device");
        await expect
            .poll(() => said.some((event) => event.type === "turn_done"), {
                timeout: MADE_IN + BOOTS_IN + 5000,
            })
            .toBe(true);
        const result = said.find((event) => event.type === "tool_result");
        expect(result?.type === "tool_result" && result.is_error).toBe(false);
        expect(result?.type === "tool_result" && result.content).toContain(
            "xcodebuild -destination id=",
        );
    }, 15_000);
});

describe("the mock's sites in the tasks' browsers", () => {
    afterEach(() => vi.useRealTimers());
    const session = 3;

    /** Sends `text` to the sample session, and what it published from then on. */
    const started = async (text: string, before?: (api: Api) => Promise<void>) => {
        vi.useFakeTimers();
        const api = createMockApi();
        await before?.(api);
        const heard: SessionEvent[] = [];
        await api.onSessionEvent((published) => heard.push(published));
        await api.sessionSend(session, text);
        await vi.advanceTimersByTimeAsync(3000);
        const task = (await api.overview())
            .flatMap((project) => project.tasks)
            .find((one) => one.sessions.some((known) => known.id === session));
        if (!task) {
            throw new Error("the sample session has a task");
        }
        return { api, heard, task };
    };
    const askedIn = (heard: SessionEvent[]) =>
        heard.flatMap((published) =>
            published.event.type === "site_asked" ? [{ ...published.event, ...published }] : [],
        );
    const answersIn = (heard: SessionEvent[]) =>
        heard.flatMap(({ event }) => (event.type === "site_answered" ? [event.answer] : []));
    const resultsIn = (heard: SessionEvent[]) =>
        heard.flatMap(({ event }) => (event.type === "tool_result" ? [event] : []));

    it("hold `site`'s navigation until it is answered, and keep it for the task", async () => {
        const { api, heard, task } = await started("site");
        const [asked] = askedIn(heard);
        expect(asked).toMatchObject({
            session_id: session,
            status: "waiting",
            host: "docs.example.com",
            url: "https://docs.example.com/guide/install",
            local: false,
        });
        expect((await sessionOf(api, session))?.status).toBe("waiting");
        expect(heard.some(({ event }) => event.type === "turn_done")).toBe(false);
        const requestId = asked?.request_id ?? "";
        await expect(api.browserSiteAnswer(session + 1, requestId, "once")).rejects.toThrow(
            "no longer asked about",
        );

        await api.browserSiteAnswer(session, requestId, "task");
        await vi.advanceTimersByTimeAsync(2000);
        expect(answersIn(heard)).toEqual(["task"]);
        const changed = heard.find(({ event }) => event.type === "config_changed");
        expect(changed).toMatchObject({
            session_id: 0,
            event: { type: "config_changed", kind: "browser_sites" },
        });
        const kept = (await api.browserSites()).filter((one) => one.host === "docs.example.com");
        expect(kept).toMatchObject([{ allowed: true, project_id: null, task_id: task.id }]);
        expect(resultsIn(heard).every((result) => !result.is_error)).toBe(true);
        expect(heard.at(-1)).toMatchObject({ status: "idle", event: { type: "turn_done" } });
        const tabs = (await api.browserState(task.id)).tabs;
        const own = tabs.find((tab) => tab.acted_by === session);
        expect(own?.url).toBe("https://docs.example.com/guide/install?from=readme");
        await expect(api.browserSiteAnswer(session, requestId, "once")).rejects.toThrow(
            "no longer asked about",
        );

        // Kept for the task, it opens there again without asking.
        await api.sessionSend(session, "site");
        await vi.advanceTimersByTimeAsync(4000);
        expect(askedIn(heard)).toHaveLength(1);
    });

    it("fail a refused site, keeping nothing, and tell the agent why", async () => {
        const { api, heard } = await started("site");
        const before = await api.browserSites();
        await api.browserSiteAnswer(session, askedIn(heard)[0]?.request_id ?? "", "refuse");
        await vi.advanceTimersByTimeAsync(2000);
        expect(answersIn(heard)).toEqual(["refused"]);
        const failed = resultsIn(heard).filter((result) => result.is_error);
        expect(failed.map((result) => result.content)).toEqual([
            expect.stringContaining("net::ERR_BLOCKED_BY_CLIENT: the user refused this site"),
        ]);
        expect(await api.browserSites()).toEqual(before);
    });

    it("keep a site allowed for the repository or everywhere on that list", async () => {
        const { api, heard, task } = await started("site");
        await api.browserSiteAnswer(session, askedIn(heard)[0]?.request_id ?? "", "repository");
        const local = await started("site local");
        const [asked] = askedIn(local.heard);
        expect(asked).toMatchObject({ host: "192.168.1.20", local: true });
        await local.api.browserSiteAnswer(session, asked?.request_id ?? "", "everywhere");
        expect(
            (await api.browserSites()).find((one) => one.host === "docs.example.com"),
        ).toMatchObject({
            project_id: task.project_id,
            task_id: null,
        });
        expect(
            (await local.api.browserSites()).find((one) => one.host === "192.168.1.20"),
        ).toMatchObject({ project_id: null, task_id: null });
    });

    it("let the local network through without asking where that is chosen", async () => {
        const { heard } = await started("site local", async (api) => {
            const settings = await api.settings();
            await api.setSettings({ ...settings, browser_local_network: "allow" });
        });
        expect(askedIn(heard)).toEqual([]);
        expect(resultsIn(heard).every((result) => !result.is_error)).toBe(true);
    });

    it("leave a question gone with its tab, or its browser, and let it through once asking is off", async () => {
        const closed = await started("site");
        const tab = askedIn(closed.heard)[0]?.tab ?? "";
        await closed.api.browserTabClose(closed.task.id, tab);
        expect(answersIn(closed.heard)).toEqual(["gone"]);

        const stopped = await started("site");
        await stopped.api.browserStop(stopped.task.id);
        expect(answersIn(stopped.heard)).toEqual(["gone"]);

        const off = await started("site");
        const settings = await off.api.settings();
        await off.api.setSettings({ ...settings, browser_sites: "open" });
        await vi.advanceTimersByTimeAsync(2000);
        expect(answersIn(off.heard)).toEqual(["setting_off"]);
        expect(resultsIn(off.heard).every((result) => !result.is_error)).toBe(true);
    });

    it("say a question nobody answered in time did not open", async () => {
        const { heard } = await started("site");
        await vi.advanceTimersByTimeAsync(SITE_WAIT);
        expect(answersIn(heard)).toEqual(["not_answered"]);
        expect(resultsIn(heard).some((result) => result.is_error)).toBe(true);
    });

    it("open anything without asking while asking is off", async () => {
        const { heard } = await started("site", async (api) => {
            const settings = await api.settings();
            await api.setSettings({ ...settings, browser_sites: "open" });
        });
        expect(askedIn(heard)).toEqual([]);
        expect(resultsIn(heard).every((result) => !result.is_error)).toBe(true);
    });

    it("add and remove sites on the lists, refusing a host that cannot be one", async () => {
        const api = createMockApi();
        const heard: SessionEvent[] = [];
        await api.onSessionEvent((published) => heard.push(published));
        const sample = await api.browserSites();
        expect(sample.map((one) => one.host)).toContain("github.com");
        const storefront = (await api.overview()).find((one) => one.name === "storefront");
        const added = await api.browserSiteAdd(
            " Example.ORG ",
            false,
            storefront?.id ?? null,
            null,
        );
        expect(added).toMatchObject({ host: "example.org", allowed: false, task_id: null });
        expect(await api.browserSites()).toContainEqual(added);
        await api.browserSiteRemove(added.id);
        expect(await api.browserSites()).toEqual(sample);
        expect(heard.filter(({ session_id }) => session_id === 0)).toHaveLength(2);
        await expect(api.browserSiteAdd("https://x.example/a", true, null, null)).rejects.toThrow(
            "write its host alone",
        );
        await expect(api.browserSiteAdd("not a host", true, null, null)).rejects.toThrow(
            "cannot be a host",
        );
        await expect(api.browserSiteRemove(added.id)).rejects.toThrow("no site");
    });
});

describe("the mock's agent that asks by itself", () => {
    afterEach(() => vi.useRealTimers());

    it("is read for only what waits, and for how one stopped, as the core has it", async () => {
        const api = createMockApi();
        const types = async (id: number) =>
            (await api.sessionEvents(id, true)).events.map((event) => event.type);
        expect(await types(1)).toEqual(["permission_request"]);
        expect(await types(4)).toEqual(["exited"]);
        expect(await types(3)).toEqual([]);
        expect((await api.sessionEvents(1)).events.length).toBeGreaterThan(1);
    });

    it("ends its turn, asks twice, and waits until both are answered", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const statusNow = async () => (await sessionOf(api, 11))?.status;
        const asked = async () =>
            (await api.sessionEvents(11)).events.flatMap((event) =>
                event.type === "permission_request" ? [event.request_id] : [],
            );
        await api.sessionSend(11, "ask later");
        await vi.advanceTimersByTimeAsync(2000);
        expect(await statusNow()).toBe("idle");
        expect(await asked()).toEqual([]);

        await vi.advanceTimersByTimeAsync(5000);
        expect(await statusNow()).toBe("waiting");
        expect(await asked()).toHaveLength(1);

        await vi.advanceTimersByTimeAsync(3000);
        const [first = "", second = ""] = await asked();
        await api.sessionAllow(11, second);
        expect(await statusNow()).toBe("waiting");

        await vi.advanceTimersByTimeAsync(5000);
        expect(await statusNow()).toBe("waiting");
        await api.sessionAllow(11, first);
        expect(await statusNow()).toBe("working");
        await vi.advanceTimersByTimeAsync(5000);
        expect(await statusNow()).toBe("idle");
    });
});

describe("the mock's switch to another account after a limit", () => {
    afterEach(() => vi.useRealTimers());

    /** An idle Claude Code session on the main account, and the switch turned on or off. */
    const ready = async (on: boolean) => {
        const api = createMockApi();
        await api.setSettings({ ...(await api.settings()), switch_account_after_limit: on });
        const sessions = (await api.overview())
            .flatMap((project) => project.tasks)
            .flatMap((task) => task.sessions);
        const first = sessions.find(
            (one) => one.agent === "claude" && one.account === null && one.status === "idle",
        );
        return { api, id: first?.id ?? 0 };
    };

    it("carries the work on in a fork on the first free account, sent the message", async () => {
        vi.useFakeTimers();
        const { api, id } = await ready(true);
        await api.sessionSend(id, "limit 60");
        await vi.advanceTimersByTimeAsync(10_000);
        const switched = (await api.sessionEvents(id)).events.findLast(
            (event) => event.type === "account_switched",
        );
        // side comes before work, and main is the session's own.
        expect(switched).toMatchObject({ account: "side" });
        const to = switched?.type === "account_switched" ? (switched.to ?? 0) : 0;
        expect(await sessionOf(api, to)).toMatchObject({ account: "side" });
        const forked = (await api.sessionEvents(to)).events;
        expect(forked).toContainEqual({ type: "switched_from", from: id, account: "side" });
        const sent = { type: "user_message", text: CONTINUE_MESSAGE, at_reset: true };
        expect(forked).toContainEqual(expect.objectContaining(sent));
        // The fork's message says where it came from, not a reset.
        const message = toItems(forked).findLast((item) => item.kind === "user");
        expect(message).toMatchObject({ atReset: true, switched: true });
    });

    it("leaves a session a limit stopped as it is with the setting off", async () => {
        vi.useFakeTimers();
        const { api, id } = await ready(false);
        const before = (await api.overview()).flatMap((project) => project.tasks).length;
        await api.sessionSend(id, "limit 60");
        await vi.advanceTimersByTimeAsync(10_000);
        const events = (await api.sessionEvents(id)).events;
        expect(events.some((event) => event.type === "account_switched")).toBe(false);
        expect((await api.overview()).flatMap((project) => project.tasks).length).toBe(before);
    });
});

describe("the mock's snoozes", () => {
    const inSeconds = (seconds: number) => Math.floor(Date.now() / 1000) + seconds;

    it("start with one sample session snoozed for a minute", async () => {
        const api = createMockApi();
        const until = (await sessionOf(api, 5))?.snoozed_until ?? 0;
        expect(until - Date.now() / 1000).toBeGreaterThan(55);
        expect(until - Date.now() / 1000).toBeLessThanOrEqual(60);
    });

    it("are set and taken off, and refused for a time past or a closed session", async () => {
        const api = createMockApi();
        const told: SessionEvent[] = [];
        await api.onSessionEvent((event) => told.push(event));
        const until = inSeconds(3600);
        await api.sessionSnooze(3, until);
        expect((await sessionOf(api, 3))?.snoozed_until).toBe(until);
        expect(told.at(-1)).toMatchObject({ session_id: 0, event: { type: "tree_changed" } });
        await api.sessionSnooze(3, null);
        expect((await sessionOf(api, 3))?.snoozed_until).toBeNull();
        await expect(api.sessionSnooze(3, inSeconds(-60))).rejects.toThrow("passed");
        await api.sessionClose(8, false);
        await expect(api.sessionSnooze(8, until)).rejects.toThrow("closed");
    });

    it("move as the core moves them: one moved goes among the rows drawn, which pass it over", async () => {
        const api = createMockApi();
        const order = async () =>
            (await api.overview())
                .flatMap((project) => project.tasks)
                .find((task) => task.name === "invoice-export")
                ?.sessions.map((session) => session.id);
        // invoice-export has sessions 3 and 8; 3 is snoozed, and drawn apart.
        await api.sessionSnooze(3, inSeconds(3600));
        await api.sessionMove(8, -1);
        expect(await order()).toEqual([3, 8]);
        await api.sessionMove(3, 1);
        expect(await order()).toEqual([8, 3]);
    });

    it("wake when the user writes or the session is closed, as the core has it", async () => {
        const api = createMockApi();
        await api.sessionSnooze(3, inSeconds(3600));
        await api.sessionSend(3, "and now?");
        expect((await sessionOf(api, 3))?.snoozed_until).toBeNull();
        await api.sessionSnooze(8, inSeconds(3600));
        await api.sessionClose(8, false);
        await api.sessionReopen(8);
        expect((await sessionOf(api, 8))?.snoozed_until).toBeNull();
    });
});

describe("the mock's schedules", () => {
    afterEach(() => {
        vi.useRealTimers();
    });

    const inSeconds = (seconds: number) => Math.floor(Date.now() / 1000) + seconds;
    const start = { agent: null, model: null, supervision: "auto" as const, effort: null };
    const daily = (sessionId: number, prompt = "Check the build.") => ({
        prompt,
        rule: { kind: "daily" as const, time: "09:00" },
        target: { kind: "session" as const, session_id: sessionId },
    });

    it("start with a one-off due a minute after load, one on weekdays and one paused", async () => {
        const api = createMockApi();
        const [oneOff, weekdays, paused] = await api.schedules();
        expect(oneOff?.rule.kind).toBe("once");
        expect(oneOff?.target).toEqual({ kind: "session", session_id: 3 });
        const due = (oneOff?.next_at ?? 0) - Date.now() / 1000;
        expect(due).toBeGreaterThan(55);
        expect(due).toBeLessThanOrEqual(60);
        expect(weekdays?.rule).toMatchObject({ kind: "weekdays", time: "09:00" });
        expect(weekdays?.missed).toBe(2);
        expect(paused?.paused).toBe("Its session is closed");
        expect(paused?.next_at).toBeNull();
    });

    it("send the one-off into its session a minute after load, marked, and say so", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const told: SessionEvent[] = [];
        await api.onSessionEvent((event) => told.push(event));
        await vi.advanceTimersByTimeAsync(61_000);
        const sent = (await api.sessionEvents(3)).events.findLast(
            (event) => event.type === "user_message",
        );
        expect(sent).toMatchObject({
            type: "user_message",
            scheduled: { schedule: 1, late: false },
        });
        const [oneOff] = await api.schedules();
        expect(oneOff).toMatchObject({ last: "Sent", last_session: 3, next_at: null });
        const changed = { session_id: 0, event: { type: "config_changed", kind: "schedule" } };
        expect(told).toContainEqual(expect.objectContaining(changed));
    });

    it("refuse what the core refuses", async () => {
        const api = createMockApi();
        const once = { kind: "once" as const, at: inSeconds(-60) };
        await expect(api.scheduleAdd({ ...daily(3), rule: once })).rejects.toThrow("passed");
        const newTask = { kind: "new_task" as const, project_id: 1, start };
        await expect(api.scheduleAdd({ ...daily(3), target: newTask })).rejects.toThrow(
            "only for a schedule that runs once",
        );
        await expect(api.scheduleAdd(daily(3, "  "))).rejects.toThrow("empty");
        await api.sessionClose(8, false);
        await expect(api.scheduleAdd(daily(8))).rejects.toThrow("closed");
        const none = { kind: "weekdays" as const, days: [], time: "09:00" };
        await expect(api.scheduleAdd({ ...daily(3), rule: none })).rejects.toThrow("weekday");
    });

    it("are added, changed, paused, resumed and removed, each told as a change", async () => {
        const api = createMockApi();
        const told: SessionEvent[] = [];
        await api.onSessionEvent((event) => told.push(event));
        const added = (await api.scheduleAdd(daily(3))).at(-1);
        const id = added?.id ?? 0;
        expect(added?.where).toBe(
            "Why does the CSV export drop the VAT column? (storefront / invoice-export)",
        );
        expect(added?.next_at).not.toBeNull();
        const edited = await api.scheduleEdit(id, { ...daily(3), prompt: "Check it again." });
        expect(edited.find((one) => one.id === id)?.prompt).toBe("Check it again.");
        const paused = await api.schedulePause(id, true);
        expect(paused.find((one) => one.id === id)).toMatchObject({ next_at: null });
        expect(paused.find((one) => one.id === id)?.paused).not.toBeNull();
        const resumed = await api.schedulePause(id, false);
        expect(resumed.find((one) => one.id === id)).toMatchObject({ paused: null });
        expect((await api.scheduleRemove(id)).some((one) => one.id === id)).toBe(false);
        const changes = told.filter((one) => one.event.type === "config_changed");
        expect(changes).toHaveLength(5);
    });

    it("refuse to resume one whose session is gone", async () => {
        const api = createMockApi();
        await expect(api.schedulePause(3, false)).rejects.toThrow("point the schedule");
    });

    it("skip a run due while the previous one is still busy, and count it", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const hourly = { kind: "every" as const, hours: 1, from: inSeconds(5) };
        const id = (await api.scheduleAdd({ ...daily(3, "slow"), rule: hourly })).at(-1)?.id ?? 0;
        await vi.advanceTimersByTimeAsync(6000);
        expect((await sessionOf(api, 3))?.status).toBe("working");
        await vi.advanceTimersByTimeAsync(3600_000);
        const ran = (await api.schedules()).find((one) => one.id === id);
        expect(ran).toMatchObject({ missed: 1, last: "Skipped: the previous run is still busy" });
    });

    it("run now whatever the previous run does, and end a one-off with it", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        // Run now on the sample one-off: it goes once, at once, and not again at its time.
        await api.scheduleRunNow(1);
        await vi.advanceTimersByTimeAsync(2000);
        const sentByIt = async () =>
            (await api.sessionEvents(3)).events.filter(
                (event) => event.type === "user_message" && event.scheduled?.schedule === 1,
            );
        expect(await sentByIt()).toHaveLength(1);
        expect((await api.schedules())[0]?.next_at).toBeNull();
        await vi.advanceTimersByTimeAsync(61_000);
        expect(await sentByIt()).toHaveLength(1);
        // Busy with its own run, a schedule asked to run now is not skipped.
        const id = (await api.scheduleAdd(daily(3, "slow"))).at(-1)?.id ?? 0;
        await api.scheduleRunNow(id);
        await vi.advanceTimersByTimeAsync(2000);
        await api.scheduleRunNow(id);
        await vi.advanceTimersByTimeAsync(2000);
        const ran = (await api.schedules()).find((one) => one.id === id);
        expect(ran?.missed).toBe(0);
    });

    it("queue a run behind a busy turn, marked, and start a new session for one", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const into = (await api.scheduleAdd(daily(2))).at(-1)?.id ?? 0;
        await api.scheduleRunNow(into);
        await vi.advanceTimersByTimeAsync(2000);
        const queued = await api.sessionQueue(2);
        expect(queued.at(-1)).toMatchObject({ scheduled: { schedule: into } });
        expect((await api.schedules()).find((one) => one.id === into)?.last).toBe(
            "Queued behind a turn",
        );
        const target = { kind: "new_session" as const, task_id: 7, start };
        const fresh = (await api.scheduleAdd({ ...daily(2), target })).at(-1)?.id ?? 0;
        await api.scheduleRunNow(fresh);
        await vi.advanceTimersByTimeAsync(2000);
        const run = (await api.schedules()).find((one) => one.id === fresh);
        expect(run?.last).toMatch(/^Started session \d+$/);
        const started = (await api.sessionEvents(run?.last_session ?? 0)).events;
        expect(started[0]).toMatchObject({ type: "user_message", scheduled: { schedule: fresh } });
    });

    /** What session `id` was sent and has waiting, as one text. */
    const told = async (api: ReturnType<typeof createMockApi>, id: number) => {
        const sent = (await api.sessionEvents(id)).events.flatMap((event) =>
            event.type === "user_message" ? [event.text] : [],
        );
        const queued = (await api.sessionQueue(id)).map((message) => message.text);
        return [...sent, ...queued].join("\n");
    };

    it("start the one-off from New task's task with all it was set up with", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const sample = (await api.schedules()).find((one) => one.id === 4);
        expect(sample?.target).toMatchObject({
            kind: "new_task",
            start: { role: "reviewer" },
            task: { issue: 142, environment: { named: "staging" }, images: ["pasted-1.png"] },
        });
        // For no tracker issue, which the core leaves out of the setup it writes.
        expect(sample?.target).not.toHaveProperty("task.tracker_issue");
        await api.scheduleRunNow(4);
        // Run now goes after a second and a half, and making the worktree takes more.
        await vi.advanceTimersByTimeAsync(5000);
        const ran = (await api.schedules()).find((one) => one.id === 4);
        expect(ran?.last).toMatch(/^Started session \d+$/);
        // Its images went with it, into the new session's folder.
        expect(ran?.target).toMatchObject({ task: { images: [] } });
        const session = ran?.last_session ?? 0;
        const task = (await api.overview())
            .flatMap((project) => project.tasks)
            .find((one) => one.sessions.some((each) => each.id === session));
        expect(task).toMatchObject({ issue: 142, tracker_issue: null, environment: "staging" });
        expect((await sessionOf(api, session))?.role).toBe("reviewer");
        const first = await told(api, session);
        expect(first).toContain("/Users/you/code/storefront/src/export/csv.ts");
        expect(first).toContain(`/${session}/pasted-1.png`);
    });

    it("keep a new task's pasted images by name, and refuse what the core refuses of them", async () => {
        const api = createMockApi();
        const once = { kind: "once" as const, at: inSeconds(3600) };
        const target = {
            kind: "new_task" as const,
            project_id: 1,
            start,
            task: { ...PLAIN_TASK, issue: 142 },
        };
        const made = { prompt: "Fix the export.", rule: once, target };
        const added = (await api.scheduleAdd({ ...made, images: [MOCK_SCREENSHOT] })).at(-1);
        expect(added).not.toHaveProperty("images");
        const kept = added?.target.kind === "new_task" ? (added.target.task?.images ?? []) : [];
        expect(kept).toHaveLength(1);
        // Changed with its images named, it keeps them; with none named, they go.
        const id = added?.id ?? 0;
        const named = { ...made, target: { ...target, task: { ...target.task, images: kept } } };
        const edited = (await api.scheduleEdit(id, named)).find((one) => one.id === id);
        expect(edited?.target).toMatchObject({ task: { images: kept } });
        const dropped = (await api.scheduleEdit(id, made)).find((one) => one.id === id);
        expect(dropped?.target).toMatchObject({ task: { images: [] } });
        await expect(api.scheduleEdit(id, named)).rejects.toThrow("no image kept");
        await expect(api.scheduleAdd({ ...daily(3), images: [MOCK_SCREENSHOT] })).rejects.toThrow(
            "only a schedule into a new task keeps pasted images",
        );
        const both = { ...target.task, branch: "feature/vat-export", pull: 433 };
        await expect(
            api.scheduleAdd({ ...made, target: { ...target, task: both } }),
        ).rejects.toThrow("choose the branch or the pull request");
    });

    it("pause a one-off whose new task cannot start, keeping its images", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const once = { kind: "once" as const, at: inSeconds(3600) };
        // It mentions a session that is not there.
        const task = { ...PLAIN_TASK, sessions: [9999] };
        const target = { kind: "new_task" as const, project_id: 1, start, task };
        const made = { prompt: "Go on from there.", rule: once, target, images: [MOCK_SCREENSHOT] };
        const id = (await api.scheduleAdd(made)).at(-1)?.id ?? 0;
        await api.scheduleRunNow(id);
        await vi.advanceTimersByTimeAsync(2000);
        const paused = (await api.schedules()).find((one) => one.id === id);
        expect(paused).toMatchObject({ paused_kind: "start_failed", last_kind: "not_sent" });
        expect(paused?.target).toMatchObject({ task: { images: [expect.any(String)] } });
    });
});

describe("the mock's watches", () => {
    const start = { agent: null, model: null, supervision: "auto" as const, effort: null };
    const issues = (prompt = "Look at {{issue.title}}") => ({
        project_id: 2,
        looks_for: { kind: "issues" as const, label: "bug" },
        prompt,
        target: { kind: "new_task" as const, project_id: 2, start },
        per_hour: 3,
    });

    it("start with one that started a task, its first message marked, and one paused", async () => {
        const api = createMockApi();
        const [bugs, failed] = await api.watches();
        expect(bugs).toMatchObject({ project: "bonsai-lint", where: "A new task in bonsai-lint" });
        expect(bugs?.started).toHaveLength(1);
        expect(bugs?.started[0]).toMatchObject({ went: "Started task issue-57", task_id: 9 });
        const task = (await api.overview())
            .flatMap((project) => project.tasks)
            .find((one) => one.id === bugs?.started[0]?.task_id);
        expect(task).toMatchObject({ name: "issue-57", issue: 57 });
        const [first] = (await api.sessionEvents(bugs?.started[0]?.session_id ?? 0)).events;
        // Recorded as the prompt was written, places and all, with what started it.
        expect(first).toMatchObject({
            type: "user_message",
            text: expect.stringContaining("{{issue.title}}"),
            watched: { watch: 1, kind: "issue", number: 57 },
        });
        expect(failed?.paused).toBe("Paused by you");
    });

    it("refuse what the core refuses", async () => {
        const api = createMockApi();
        await expect(api.watchAdd(issues("  "))).rejects.toThrow("empty");
        await expect(api.watchAdd(issues("Fix {{run.url}}"))).rejects.toThrow(
            "is not a place this watch can fill in",
        );
        await expect(api.watchAdd({ ...issues(), per_hour: 21 })).rejects.toThrow("1 to 20");
        const elsewhere = { kind: "session" as const, session_id: 3 };
        await expect(api.watchAdd({ ...issues(), target: elsewhere })).rejects.toThrow(
            "only within the repository",
        );
    });

    it("are added, changed, paused, resumed and removed, each told as a change", async () => {
        const api = createMockApi();
        const told: SessionEvent[] = [];
        await api.onSessionEvent((event) => told.push(event));
        const added = (await api.watchAdd(issues())).at(-1);
        const id = added?.id ?? 0;
        expect(added).toMatchObject({ looked_at: null, look: null, started: [] });
        const labelled = { kind: "issues" as const, label: "crash" };
        const edited = await api.watchEdit(id, { ...issues(), looks_for: labelled });
        expect(edited.find((one) => one.id === id)?.looks_for).toEqual(labelled);
        const paused = await api.watchPause(id, true);
        expect(paused.find((one) => one.id === id)?.paused).toBe("Paused by you");
        const resumed = (await api.watchPause(id, false)).find((one) => one.id === id);
        expect(resumed).toMatchObject({ paused: null, look: expect.stringContaining("stock") });
        expect((await api.watchRemove(id)).some((one) => one.id === id)).toBe(false);
        const changed = { session_id: 0, event: { type: "config_changed", kind: "watch" } };
        expect(told.filter((event) => JSON.stringify(event).includes('"watch"'))).toHaveLength(5);
        expect(told).toContainEqual(expect.objectContaining(changed));
    });
});

describe("the mock's pull requests to review", () => {
    afterEach(() => vi.useRealTimers());

    it("lists each kind, and none for a repository not on GitHub", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const numbers = async (project: string, kind: "requested" | "mine" | "open") => {
            const asked = api.projectReviewList(project, kind);
            await vi.advanceTimersByTimeAsync(1000);
            return (await asked).pulls.map((pull) => pull.number);
        };
        expect(await numbers("storefront", "requested")).toEqual([433]);
        expect(await numbers("storefront", "mine")).toEqual([412]);
        expect(await numbers("storefront", "open")).toEqual([433, 434, 412]);
        expect(await numbers("bonsai-lint", "mine")).toEqual([]);
        const uncounted = api.projectReviewList("bonsai-lint", "open");
        await vi.advanceTimersByTimeAsync(1000);
        const bonsai = await uncounted;
        expect(bonsai.pulls.map((pull) => [pull.number, pull.checks])).toEqual([
            [92, null],
            [93, null],
        ]);
        expect(bonsai.checks_unread).toMatch(/504/);
        const fsum = api.projectReviewList("fsum", "open");
        await vi.advanceTimersByTimeAsync(1000);
        expect((await fsum).unavailable).toMatch(/GitHub host/);
    });

    it("holds a review back once its head moved, then keeps it on the new head", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const answer = async <T>(asked: Promise<T>) => {
            await vi.advanceTimersByTimeAsync(1000);
            return asked;
        };
        const read = await answer(api.projectReviewPull("storefront", 433));
        const line = { path: "src/cart/discount.ts", line: 12, side: "right" as const, body: "Hm" };
        const review = {
            head_oid: read.head_oid,
            verdict: "comment" as const,
            summary: "it moved",
            comments: [line],
        };
        const held = await answer(api.projectReviewSend("storefront", 433, review));
        expect(held.kind).toBe("head_moved");
        const now = await answer(api.projectReviewHead("storefront", 433));
        expect(held).toEqual({ kind: "head_moved", now });
        const sent = await answer(
            api.projectReviewSend("storefront", 433, { ...review, head_oid: now }),
        );
        expect(sent.kind).toBe("sent");
        const after = await answer(api.projectReviewPull("storefront", 433));
        expect(after.conversation.at(-1)).toMatchObject({ author: "you", body: "it moved" });
        expect(after.threads.at(-1)).toMatchObject({ path: line.path, line: 12, side: "right" });
        // Another sample starts afresh.
        const other = createMockApi();
        const untouched = await answer(other.projectReviewPull("storefront", 433));
        expect(untouched.head_oid).toBe(read.head_oid);
    });

    it("tells the task on a pull request's branch, and none for a fork's", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const own = api.projectReviewWork("storefront", 412);
        const fork = api.projectReviewWork("storefront", 434);
        await vi.advanceTimersByTimeAsync(1000);
        expect(await own).toEqual({
            head: "you/fix-login-redirect",
            fork: false,
            task: "fix-login-redirect",
        });
        expect(await fork).toEqual({ head: "patch-1", fork: true, task: null });
    });
});

describe("the mock's pull request guides", () => {
    afterEach(() => vi.useRealTimers());

    /** What `asked` answers once the sample's agent has had time to write. */
    async function answer<T>(asked: Promise<T>): Promise<T> {
        await vi.advanceTimersByTimeAsync(WRITES_IN + 1000);
        return asked;
    }

    it("has none for #433 until one is written, on the head read, by the settings' writer", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        expect(await answer(api.projectReviewGuide("storefront", 433))).toBeNull();
        await api.setSettings({ ...(await api.settings()), guide_model: "opus" });
        const pull = await answer(api.projectReviewPull("storefront", 433));
        const written = await answer(api.projectReviewGuideWrite("storefront", 433));
        expect(written.head).toBe(pull.head_oid);
        expect(written.writer).toEqual({ agent: "claude", model: "opus" });
        expect(written.stops.some((stop) => stop.look_closely)).toBe(true);
        expect(guideSteps(written).map((step) => step.kind)).toEqual([
            "stop",
            "stop",
            "stop",
            "mechanical",
            "not_covered",
        ]);
        // Every file it changes is under a stop, a group, or not covered.
        const named = new Set([
            ...written.stops.flatMap((stop) => stop.places.map((place) => place.path)),
            ...written.mechanical.flatMap((group) => group.files),
            ...written.not_covered,
            ...written.unread,
        ]);
        expect(pull.files.map((file) => file.path).filter((path) => !named.has(path))).toEqual([]);
        expect(await answer(api.projectReviewGuide("storefront", 433))).toEqual(written);
    });

    it("points every stop at lines its diff holds", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        for (const [project, number] of [
            ["storefront", 433],
            ["storefront", 434],
            ["storefront", 412],
            ["bonsai-lint", 92],
        ] as const) {
            const pull = await answer(api.projectReviewPull(project, number));
            const diffs = new Map(splitDiff(pull.diff).map((diff) => [diff.path, diff.text]));
            const written = await answer(api.projectReviewGuideWrite(project, number));
            for (const file of written.stops.flatMap(stopFiles)) {
                const text = diffs.get(file.path) ?? "";
                expect(text, `${project}#${number} ${file.path}`).not.toBe("");
                for (const range of file.ranges ?? []) {
                    const drawn = parseDiff(cutDiff(text, [range])).filter(
                        (line) =>
                            (line.kind === "added" || line.kind === "context") &&
                            range.from <= line.newLine &&
                            line.newLine <= range.to,
                    );
                    expect(drawn.length, `${file.path}:${range.from}`).toBeGreaterThan(0);
                }
            }
        }
    });

    it("keeps #92's from the start, with a file that did not fit and the cut said", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const kept = await answer(api.projectReviewGuide("bonsai-lint", 92));
        expect(kept?.unread).toEqual(["test/__snapshots__/folders.test.ts.snap"]);
        expect(kept?.cut).toMatch(/1 of its 3 files was not read, and is listed as not covered\./);
        expect(kept?.not_covered).toEqual(["README.md"]);
    });

    it("refuses #93's, whose diff GitHub would not give, saying why", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const asked = api.projectReviewGuideWrite("bonsai-lint", 93);
        const refused = expect(asked).rejects.toThrow(/nothing to write a guide from: .*300/);
        await vi.advanceTimersByTimeAsync(WRITES_IN + 1000);
        await refused;
    });

    it("is out of date once a `moved` review moved the head, and written again on the new one", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const pull = await answer(api.projectReviewPull("storefront", 433));
        const before = await answer(api.projectReviewGuideWrite("storefront", 433));
        const review = {
            head_oid: pull.head_oid,
            verdict: "comment" as const,
            summary: "moved",
            comments: [],
        };
        await answer(api.projectReviewSend("storefront", 433, review));
        const now = await answer(api.projectReviewHead("storefront", 433));
        expect(guideOutOfDate(before, now)).toBe(true);
        const again = await answer(api.projectReviewGuideWrite("storefront", 433));
        expect(guideOutOfDate(again, now)).toBe(false);
    });
});

describe("the mock's background actions", () => {
    afterEach(() => vi.useRealTimers());

    const pressed = async (api: ReturnType<typeof createMockApi>, name: string) => {
        const run = api.actionRun(1, name);
        await vi.advanceTimersByTimeAsync(ACTION_RUN_WAIT);
        return run;
    };

    it("completes Dashboard at once, and fails Migrate with its code", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        expect(await pressed(api, "Dashboard")).toMatchObject({ state: "completed", code: 0 });
        const failed = await pressed(api, "Migrate");
        expect(failed).toMatchObject({ state: "failed", code: 1 });
        expect((await api.actionRunOutput(failed.id, null))?.text).toContain("already exists");
        const listed = await api.taskBackground("storefront", "fix-login-redirect");
        expect(listed.find((task) => task.run === failed.id)).toMatchObject({
            kind: "action",
            summary: "ended with code 1",
        });
    });

    it("keeps Watch tests running and counted until it is stopped, and refuses it again meanwhile", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const heard: SessionEvent[] = [];
        await api.onSessionEvent((event) => heard.push(event));
        const run = await pressed(api, "Watch tests");
        expect(run.state).toBe("running");
        expect((await sessionOf(api, 1))?.background.commands).toBeGreaterThan(0);
        await expect(api.actionRun(1, "Watch tests")).rejects.toThrow(/still running/);
        const before = (await sessionOf(api, 1))?.background.commands ?? 0;
        await api.actionRunStop(run.id);
        expect((await sessionOf(api, 1))?.background.commands).toBe(before - 1);
        expect(heard.map((event) => event.event)).toEqual([
            { type: "action_run", run: run.id, state: "running" },
            { type: "action_run", run: run.id, state: "stopped" },
        ]);
        // Never stored: the history holds neither.
        const history = (await api.sessionEvents(1)).events;
        expect(history.some((event) => event.type === "action_run")).toBe(false);
    });

    it("refuses an action that does not run in the background", async () => {
        const api = createMockApi();
        await expect(api.actionRun(1, "Tests")).rejects.toThrow(/no action that runs/);
    });
});

describe("the mock's new tasks", () => {
    afterEach(() => vi.useRealTimers());

    const lowestFree = (slots: number[]) => {
        let slot = 1;
        while (slots.includes(slot)) {
            slot += 1;
        }
        return slot;
    };

    it("take the lowest slot no task holds, so their addresses are small and never another task's", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const tasks = async () => (await api.overview()).flatMap((project) => project.tasks);
        for (const name of ["csv-export", "csv-import"]) {
            const free = lowestFree((await tasks()).map((task) => task.slot));
            const making = api.taskNew("storefront", name, null, "default", "default");
            await vi.advanceTimersByTimeAsync(60_000);
            const made = await making;
            expect(made.slot).toBe(free);
            expect(made.urls).toEqual([`http://localhost:${3000 + free * 100}`]);
        }
        const addresses = (await tasks()).flatMap((task) => task.urls);
        expect(new Set(addresses).size).toBe(addresses.length);
    });
});

describe("the mock's pull request news sent by itself", () => {
    afterEach(() => vi.useRealTimers());

    it("holds a paused task, which Resume clears and says so in its session", async () => {
        const api = createMockApi();
        const paused = await api.taskPullFixes("bonsai-lint", "issue-57");
        expect(paused).toMatchObject({ paused: true, per_hour: 3, sent_last_hour: 3 });
        const said = (await api.sessionEvents(15)).events.filter(
            (event) => event.type === "user_message" && event.pull_fix !== undefined,
        );
        expect(said).toHaveLength(1);
        expect(await api.taskPullResume("bonsai-lint", "issue-57")).toBeNull();
        expect(await api.taskPullFixes("bonsai-lint", "issue-57")).toBeNull();
        expect((await api.sessionEvents(15)).events.at(-1)).toMatchObject({
            type: "pull_changed",
            change: { kind: "fixes_resumed" },
        });
    });

    it("queues a failed check's news for the busy session, marked as Swarmed's", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        expect(await api.taskPullFixes("storefront", "fix-login-redirect")).toMatchObject({
            paused: false,
            sent_last_hour: 0,
        });
        await vi.advanceTimersByTimeAsync(16_000);
        const [queued] = await api.sessionQueue(1);
        expect(queued).toMatchObject({
            text: "Sent by Swarmed: 1 failed check on pull request #412",
            pull_fix: { number: 412, checks: 1, conflicts: false, remarks: 0 },
        });
        expect(await api.taskPullFixes("storefront", "fix-login-redirect")).toMatchObject({
            sent_last_hour: 1,
        });
    });

    it("puts a conflict into the message box, with failed checks or alone", async () => {
        const api = createMockApi();
        // Paused at the cap, #96's conflict went unsent: its session says it last.
        expect((await api.sessionEvents(15)).events.at(-1)).toMatchObject({
            type: "pull_changed",
            change: { kind: "conflicts" },
        });
        const both = await api.taskPullFailure("bonsai-lint", "issue-57", null);
        expect(both).toContain("These checks failed on pull request #96");
        expect(both).toContain('its base, <github_data field="pull.base">main</github_data>.');
        expect(both).toMatch(/how you resolved the conflicts\. Do not push\.$/);
        const alone = await api.taskPullFailure("storefront", "shop-142", null);
        expect(alone).toContain("On pull request #415");
        expect(alone).not.toContain("These checks failed");
        await expect(api.taskPullFailure("bonsai-lint", "rule-docs", null)).rejects.toThrow(
            "no check of #90 failed, and it does not conflict",
        );
    });

    /** The sample with agents asked to push what they fix. */
    const pushing = async () => {
        const api = createMockApi();
        await api.setSettings({ ...(await api.settings()), push_pull_request_fixes: true });
        return api;
    };

    it("asks for no push unless the setting is on, and only on an open pull request", async () => {
        const off = createMockApi();
        expect((await off.settings()).push_pull_request_fixes).toBe(false);
        const today = await off.taskPullFailure("bonsai-lint", "issue-57", null);
        expect(today).toMatch(/ Do not push\.$/);

        const api = await pushing();
        const asked = await api.taskPullFailure("bonsai-lint", "issue-57", null);
        const push =
            "Commit what you changed in this worktree, and push it to the pull request's branch with an ordinary `git push`. Never force a push, push to another branch or merge the pull request, and do not reply on GitHub. If the push is refused, say why.";
        expect(asked).toBe(today.replace(/Do not push\.$/, push));

        const head = (await api.taskPull("bonsai-lint", "issue-57"))?.head ?? "";
        await api.taskPullMerge("bonsai-lint", "issue-57", "squash", "force", head);
        const merged = await api.taskPullFailure("bonsai-lint", "issue-57", null);
        expect(merged).toContain("These checks failed on pull request #96");
        expect(merged).toMatch(/ Do not push\.$/);
    });

    it("has the agent answer that it pushed only when it was asked to", async () => {
        vi.useFakeTimers();
        for (const [api, said] of [
            [createMockApi(), /I have not pushed or replied on GitHub\.$/],
            [await pushing(), /pushed it to the pull request's branch, and have not replied/],
        ] as const) {
            // Its session waits on a permission: once that is answered, the news queued for it goes.
            await vi.advanceTimersByTimeAsync(16_000);
            await api.sessionAllow(1, "sample-request");
            await vi.advanceTimersByTimeAsync(10_000);
            const { events } = await api.sessionEvents(1);
            const sent = events.findIndex(
                (event) => event.type === "user_message" && event.pull_fix,
            );
            expect(sent).toBeGreaterThan(-1);
            const answer = events.slice(sent).find((event) => event.type === "text");
            expect(answer).toMatchObject({ text: expect.stringMatching(said) });
        }
    });

    it("says nothing and sends nothing with the setting off", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const settings = await api.settings();
        await api.setSettings({ ...settings, fix_pull_requests: false });
        expect(await api.taskPullFixes("bonsai-lint", "issue-57")).toBeNull();
        await vi.advanceTimersByTimeAsync(16_000);
        expect(await api.sessionQueue(1)).toEqual([]);
    });
});

describe("the mock's find", () => {
    it("finds a task by its own branch", async () => {
        const found = await createMockApi().find("you/rule-engine");
        expect(found).toEqual([
            expect.objectContaining({
                kind: "task",
                project: "bonsai-lint",
                task: "rule-engine",
                branch: "you/rule-engine",
            }),
        ]);
    });

    it("finds a task by its pull request's number", async () => {
        const found = await createMockApi().find("412");
        expect(found).toEqual([
            expect.objectContaining({
                kind: "task",
                task: "fix-login-redirect",
                pull: 412,
                pull_title: "Fix the redirect loop after login",
            }),
        ]);
    });

    it("finds a task by a branch its worktree was on, and says that branch", async () => {
        const found = await createMockApi().find("spike");
        expect(found).toEqual([
            expect.objectContaining({ task: "rule-engine", branch: "you/rule-engine-spike" }),
        ]);
    });

    it("finds a closed session, marked closed, after the open ones", async () => {
        const found = await createMockApi().find("draft");
        const closed = found.find((one) => one.session_id === 14);
        expect(closed).toMatchObject({
            kind: "session",
            title: "Draft the release notes",
            closed: true,
        });
        expect(found.at(-1)).toBe(closed);
    });

    it("lists a repository for its name, not each of its tasks", async () => {
        const found = await createMockApi().find("Storefront");
        expect(found.map((one) => [one.kind, one.title])).toEqual([["project", "storefront"]]);
    });

    it("needs every word, one of them in what the place is called", async () => {
        const api = createMockApi();
        // The task by its name, and its session by its title, each with the repository around.
        const found = await api.find("storefront login");
        expect(found.map((one) => [one.kind, one.title])).toEqual([
            ["task", "fix-login-redirect"],
            ["session", "Fix the redirect loop after login"],
        ]);
        expect(await api.find("login nothing-like-it")).toEqual([]);
        expect(await api.find("   ")).toEqual([]);
    });
});

describe("the mock's find, among closed sessions", () => {
    it("lists a task's closed sessions in the core's order, not the order they were closed in", async () => {
        const api = createMockApi();
        await api.sessionClose(3, false);
        await api.sessionClose(8, false);
        const found = await api.find("export");
        expect(found.map((one) => [one.kind, one.session_id, one.closed])).toEqual([
            ["task", null, false],
            ["session", 3, true],
            ["session", 8, true],
        ]);
    });

    it("leaves out a closed interactive helper, which cannot be reopened", async () => {
        const api = createMockApi();
        await api.sessionSend(3, "helper");
        const helperOf = async () => {
            const found = await api.find("pricing");
            return found.find((one) => one.kind === "session");
        };
        await expect.poll(helperOf).toBeDefined();
        const helper = await helperOf();
        expect(helper).toMatchObject({ title: "Read the pricing artifact", closed: false });
        await api.sessionClose(helper?.session_id ?? 0, false);
        expect(await api.find("pricing")).toEqual([]);
    });
});

describe("the mock's repository secrets", () => {
    afterEach(() => vi.useRealTimers());

    const secretAsked = async (api: ReturnType<typeof createMockApi>, id: number) =>
        (await api.sessionEvents(id)).events.find(
            (event): event is Extract<SessionEvent["event"], { type: "config_proposed" }> =>
                event.type === "config_proposed" && event.secret !== undefined,
        );

    it("asks for a secret by name, keeps it only with a value, and lists its name", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const heard: SessionEvent[] = [];
        await api.onSessionEvent((event) => heard.push(event));
        await api.sessionSend(3, "secret");
        await vi.advanceTimersByTimeAsync(3000);
        const asked = await secretAsked(api, 3);
        expect(asked).toMatchObject({
            secret: "STRIPE_TEST_KEY",
            title: "Keep the secret `STRIPE_TEST_KEY` for storefront?",
        });
        const requestId = asked?.request_id ?? "";
        // Accepted without a value, and kept with an empty one, it stays open.
        await expect(api.configAnswer(requestId, true)).rejects.toThrow("value the user types");
        await expect(api.configAnswerSecret(requestId, "  ")).rejects.toThrow("cannot be empty");
        expect(await api.projectSecrets("storefront")).toEqual([]);
        const value = "made-up-test-value";
        await api.configAnswerSecret(requestId, value);
        expect(await api.projectSecrets("storefront")).toEqual(["STRIPE_TEST_KEY"]);
        expect(await api.projectSecrets("bonsai-lint")).toEqual([]);
        const told = heard.filter((one) => one.session_id === 3).map((one) => one.event);
        expect(told).toContainEqual({ type: "config_changed", kind: "secret" });
        expect(JSON.stringify((await api.sessionEvents(3)).events)).not.toContain(value);
        expect(JSON.stringify(heard)).not.toContain(value);
        await expect(api.configAnswerSecret(requestId, value)).rejects.toThrow("no longer open");
    });

    it("says nothing changed when a secret is declined", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const heard: SessionEvent[] = [];
        await api.onSessionEvent((event) => heard.push(event));
        await api.sessionSend(3, "secret");
        await vi.advanceTimersByTimeAsync(3000);
        await api.configAnswer((await secretAsked(api, 3))?.request_id ?? "", false);
        const told = heard.map((one) => one.event);
        expect(told).toContainEqual({
            type: "config_answered",
            request_id: expect.any(String),
            accepted: false,
        });
        expect(told.some((event) => event.type === "config_changed")).toBe(false);
        expect(await api.projectSecrets("storefront")).toEqual([]);
    });

    it("replaces and removes a repository's secret by its trimmed name, as the core does", async () => {
        const api = createMockApi();
        await api.setProjectSecret("storefront", " STAGING_TOKEN ", "made-up-one");
        await api.setProjectSecret("storefront", "STAGING_TOKEN", "made-up-two");
        expect(await api.projectSecrets("storefront")).toEqual(["STAGING_TOKEN"]);
        await api.deleteProjectSecret("storefront", "STAGING_TOKEN ");
        expect(await api.projectSecrets("storefront")).toEqual([]);
        // Removing one that is not there is no error.
        await api.deleteProjectSecret("storefront", "STAGING_TOKEN");
    });

    it("refuses what the core refuses, in its words", async () => {
        const api = createMockApi();
        const set = (project: string, name: string, value = "made-up") =>
            api.setProjectSecret(project, name, value);
        await expect(set("storefront", "swarmed_x")).rejects.toThrow(
            "`swarmed_x` is Swarmed's own: a secret's name cannot start with SWARMED_",
        );
        await expect(set("storefront", "9KEY")).rejects.toThrow(
            "`9KEY` cannot be the name of a variable: use letters, digits and underscores",
        );
        await expect(set("storefront", "KEY", "  ")).rejects.toThrow("a secret cannot be empty");
        await expect(set("nowhere", "KEY")).rejects.toThrow("project `nowhere` not found");
        await expect(set(CHATS, "KEY")).rejects.toThrow("a chat has no repository");
        // The chats have none to list or remove.
        expect(await api.projectSecrets(CHATS)).toEqual([]);
        await api.deleteProjectSecret(CHATS, "KEY");
    });

    it("refuses to ask for a secret in a chat", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.sessionSend(6, "secret");
        await vi.advanceTimersByTimeAsync(3000);
        expect(await secretAsked(api, 6)).toBeUndefined();
        const events = (await api.sessionEvents(6)).events;
        expect(events).toContainEqual(
            expect.objectContaining({
                type: "tool_result",
                content: SECRET_IN_A_CHAT,
                is_error: true,
            }),
        );
    });
});

describe("the mock's accounts", () => {
    afterEach(() => vi.useRealTimers());

    const taskOf = async (api: ReturnType<typeof createMockApi>, name: string) =>
        (await api.overview())
            .flatMap((project) => project.tasks)
            .find((task) => task.name === name);

    it("has two of Claude Code's, storefront's default, and a task and its sessions on one", async () => {
        const api = createMockApi();
        const accounts = await api.accounts();
        expect(accounts.map((account) => [account.name, account.dir])).toEqual([
            ["side", "/Users/you/.claude-side"],
            ["work", "/Users/you/.claude-work"],
        ]);
        expect(accounts[1]?.sign_in).toBe("CLAUDE_CONFIG_DIR=/Users/you/.claude-work claude");
        expect(await api.accountDefault("storefront")).toBe("work");
        expect(await api.accountDefault("bonsai-lint")).toBeNull();
        expect((await taskOf(api, "invoice-export"))?.account).toBe("work");
        expect((await sessionOf(api, 3))?.account).toBe("work");
        expect((await sessionOf(api, 1))?.account).toBeNull();
    });

    it("adds and removes one as the core does, refusing what it refuses", async () => {
        const api = createMockApi();
        const add = (name: string, dir: string, agent = "claude") =>
            api.accountAdd(name, agent, dir);
        await expect(add("main", "/x")).rejects.toThrow("Claude Code's own sign-in");
        await expect(add("Bad Name", "/x")).rejects.toThrow("not a valid name");
        await expect(add("home", "~/.claude-home")).rejects.toThrow("in full");
        await expect(add("home", "/x", "codex")).rejects.toThrow("Claude Code only");
        await expect(add("work", "/x")).rejects.toThrow("already");
        await expect(add("home", "/Users/you/.claude-side")).rejects.toThrow("account `side`");
        const home = await add("home", "/Users/you/.claude-home");
        expect(home.sign_in).toBe("CLAUDE_CONFIG_DIR=/Users/you/.claude-home claude");
        expect((await api.accounts()).map((account) => account.name)).toEqual([
            "home",
            "side",
            "work",
        ]);

        // Not while a task runs on it, which is said; a default naming it goes with it.
        await expect(api.accountRemove("work")).rejects.toThrow(
            "account `work` is used by storefront/invoice-export: remove those first",
        );
        await api.accountSetDefault("bonsai-lint", "home");
        expect(await api.accountDefault("bonsai-lint")).toBe("home");
        await expect(api.accountSetDefault("bonsai-lint", "gone")).rejects.toThrow("gone");
        await api.accountRemove("home");
        expect(await api.accountDefault("bonsai-lint")).toBeNull();
        await expect(api.accountRemove("home")).rejects.toThrow("no account");

        // Nor while a schedule's new task is to run on it, which is said by its number.
        const target = {
            kind: "new_task" as const,
            project_id: 1,
            start: { agent: null, model: null, supervision: "auto" as const, effort: null },
            task: { ...PLAIN_TASK, account: { named: "side" } },
        };
        const at = Math.floor(Date.now() / 1000) + 3600;
        const kept = await api.scheduleAdd({
            prompt: "Tidy the CSS",
            rule: { kind: "once", at },
            target,
        });
        const id = kept.at(-1)?.id;
        await expect(api.accountRemove("side")).rejects.toThrow(
            `account \`side\` is used by schedule ${id}: remove those first`,
        );
        await api.scheduleRemove(id ?? 0);
        await api.accountRemove("side");
    });

    it("puts a new task on the account chosen, and its first session where it is for its agent", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const made = async (name: string, account: AccountChoice) => {
            const making = api.taskNew("storefront", name, null, "default", account);
            await vi.advanceTimersByTimeAsync(60_000);
            return (await making).account;
        };
        expect(await made("on-default", "default")).toBe("work");
        expect(await made("on-main", "main")).toBeNull();
        expect(await made("on-side", { named: "side" })).toBe("side");
        // Refused before anything is made.
        const gone = api.taskNew("storefront", "on-gone", null, "default", { named: "gone" });
        await expect(gone).rejects.toThrow("no account `gone`");

        const start = (agent: string | null): TaskStart => ({
            branch: null,
            environment: "default",
            account: { named: "side" },
            setup: { agent, model: null, supervision: "auto", effort: null, fast: false },
            title: null,
            prompt: "Tidy the CSS",
            files: [],
            sessions: [],
            github: [],
            images: [],
            issue: null,
            tracker_issue: null,
            pull: null,
        });
        const started = async (name: string, agent: string | null) => {
            const starting = api.taskStart("storefront", name, start(agent));
            await vi.advanceTimersByTimeAsync(60_000);
            const { task, session } = await starting;
            return [task.account, session.account];
        };
        expect(await started("tidy", null)).toEqual(["side", "side"]);
        expect(await started("tidy-codex", "codex")).toEqual(["side", null]);
    });

    it("keeps each account's usage apart, and a session's refresh asks its own", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const usages = await api.accountUsages();
        expect(usages.map((entry) => [entry.agent, entry.account])).toEqual([
            ["claude", null],
            ["claude", "side"],
            ["claude", "work"],
            ["codex", null],
        ]);
        const used = (account: string | null) =>
            usages.find((entry) => entry.agent === "claude" && entry.account === account)?.usage
                .windows[0]?.used;
        expect(used("work")).toBeGreaterThan(used(null) ?? 1);
        expect(used("side")).toBeLessThan(used(null) ?? 0);

        const heard: SessionEvent[] = [];
        await api.onSessionEvent((published) => heard.push(published));
        await api.sessionUsageRefresh(3);
        await vi.advanceTimersByTimeAsync(5_000);
        const told = heard.filter((one) => one.event.type === "account_usage");
        expect(told.length).toBeGreaterThan(0);
        expect(told.every((one) => one.session_id === 0)).toBe(true);
        expect(told.map((one) => one.event)).toContainEqual(
            expect.objectContaining({ type: "account_usage", account: "work" }),
        );
        const after = await api.accountUsages();
        const work = after.find((entry) => entry.account === "work")?.usage;
        const main = after.find((entry) => entry.agent === "claude" && entry.account === null);
        expect(work?.windows.find((window) => window.kind === "five_hour")?.used).toBe(0.84);
        expect(main?.usage.windows.find((window) => window.kind === "five_hour")?.used).toBe(0.12);
    });
});

describe("the mock's remote access", () => {
    it("lists where it listens, while it is on", async () => {
        const api = createMockApi();
        const status = await api.remoteStatus();
        expect(status.on).toBe(true);
        expect(status.addresses).toEqual([
            `http://127.0.0.1:${SAMPLE_REMOTE_PORT}`,
            `http://100.101.12.34:${SAMPLE_REMOTE_PORT}`,
        ]);
        expect(status.tailscale).toBe("found");
        expect(status.views_port).toBe(SAMPLE_REMOTE_PORT + 1);
    });

    it("hands out a code with its address and a square QR code", async () => {
        const started = await createMockApi().pairingStart();
        expect(started.code).toBe(SAMPLE_PAIRING_CODE);
        expect(started.url).toContain(`#pair=${SAMPLE_PAIRING_CODE}`);
        expect(started.expires_at).toBeGreaterThan(Date.now() / 1000);
        expect(started.qr.length).toBe(29);
        expect(started.qr.every((row) => row.length === 29 && /^[01]+$/.test(row))).toBe(true);
    });

    it("revokes a paired device", async () => {
        const api = createMockApi();
        expect((await api.pairingDevices()).map((device) => device.name)).toEqual([
            "iPad",
            "iPhone",
        ]);
        expect((await api.pairingRevoke(2)).map((device) => device.name)).toEqual(["iPad"]);
        expect((await api.pairingDevices()).map((device) => device.name)).toEqual(["iPad"]);
    });

    it("tells how remote access stands changed when it is turned off or moved, on session 0", async () => {
        const api = createMockApi();
        const told: SessionEvent[] = [];
        await api.onSessionEvent((event) => {
            if (event.event.type === "config_changed") {
                told.push(event);
            }
        });
        const settings = await api.settings();
        await api.setSettings({ ...settings, remote_access: false });
        await api.setSettings({ ...settings, remote_access: false, remote_port: 24_300 });
        // Saved again as it is, nothing changed.
        await api.setSettings({ ...settings, remote_access: false, remote_port: 24_300 });
        await vi.waitFor(() =>
            expect(told.map(({ session_id, event }) => [session_id, event])).toEqual([
                [0, { type: "config_changed", kind: "remote_access" }],
                [0, { type: "config_changed", kind: "remote_access" }],
            ]),
        );
        expect((await api.remoteStatus()).addresses).toEqual([]);
    });

    it("is a window of the Mac's own without ?remote", () => {
        expect(createMockApi("").remote).toBeUndefined();
    });

    it("pairs a browser elsewhere by the sample's code, typed any way", async () => {
        const api = createMockApi("?remote=pair");
        const link = api.remote;
        if (link === undefined) {
            throw new Error("no link");
        }
        const heard: boolean[] = [];
        link.onPaired((paired) => heard.push(paired));
        expect(link.paired()).toBe(false);
        await link.pair("k7pq-3mwx", "Phone");
        expect(link.paired()).toBe(true);
        expect(heard).toEqual([true]);
        // The devices are listed on the Mac alone.
        await expect(api.pairingDevices()).rejects.toBe(ON_THE_MAC);
    });

    it("refuses another code, in words", async () => {
        const link = createMockApi("?remote=pair").remote;
        await expect(link?.pair("ABCD2345", "Phone")).rejects.toMatch(/not valid/);
        expect(link?.paired()).toBe(false);
    });

    it("leaves to the Mac, under ?remote, what it does not serve", async () => {
        const api = createMockApi("?remote");
        expect(api.remote?.paired()).toBe(true);
        expect(api.remote?.offers("session_send")).toBe(true);
        expect(api.remote?.offers("session_delete")).toBe(false);
        await expect(api.sessionDelete(3)).rejects.toBe(ON_THE_MAC);
        expect(api.remote?.offers("task_remove")).toBe(false);
        const removing = api.taskRemove("storefront", "invoice-export", true);
        await expect(removing).rejects.toBe(ON_THE_MAC);
        expect((await sessionOf(api, 3))?.id).toBe(3);
        // Of a task's worktree its changes are read, and not its files.
        expect(await api.taskChanges("storefront", "fix-login-redirect")).not.toEqual([]);
        await expect(api.taskFiles("storefront", "fix-login-redirect", "")).rejects.toBe(
            ON_THE_MAC,
        );
        expect((await api.overview()).length).toBeGreaterThan(0);
    });

    it("tidies under ?remote what can be brought back: a session, and its task", async () => {
        const api = createMockApi("?remote");
        const taskNamed = async (name: string) =>
            (await api.overview())
                .flatMap((project) => project.tasks)
                .find((task) => task.name === name);
        await api.sessionRename(3, "The VAT column");
        await api.sessionPin(3, true);
        const until = Math.floor(Date.now() / 1000) + 3600;
        await api.sessionSnooze(3, until);
        expect(await sessionOf(api, 3)).toMatchObject({
            title: "The VAT column",
            pinned: true,
            snoozed_until: until,
        });
        await api.sessionSnooze(3, null);
        await api.sessionPin(3, false);
        expect(await sessionOf(api, 3)).toMatchObject({ pinned: false, snoozed_until: null });
        expect(await api.sessionClose(3, false)).toEqual([3]);
        expect(await sessionOf(api, 3)).toBeUndefined();
        await api.sessionReopen(3);
        expect((await sessionOf(api, 3))?.title).toBe("The VAT column");

        const elsewhere = await api.taskDescendantsElsewhere("bonsai-lint", "rule-engine");
        expect(elsewhere.map((one) => one.session.id)).toEqual([13]);
        expect(await api.taskDone("bonsai-lint", "rule-engine", false)).toEqual([]);
        expect((await taskNamed("rule-engine"))?.done_at).not.toBeNull();
        await api.taskUndone("bonsai-lint", "rule-engine");
        expect((await taskNamed("rule-engine"))?.done_at).toBeNull();
    });

    it("takes no more under ?remote in one call than its Mac says, as over the network", async () => {
        const api = createMockApi("?remote");
        const most = api.remote?.maxBody() ?? 0;
        expect(most).toBe(8 * 1024 * 1024);
        const image = `/9j/${"A".repeat(most / 2)}`;
        await expect(api.sessionImagesKeep(3, [image])).resolves.toHaveLength(1);
        await expect(api.sessionImagesKeep(3, [image, image])).rejects.toBe(tooLargeSaid(most));
        // The Mac's own window sends nothing over a network.
        await expect(createMockApi("").sessionImagesKeep(3, [image, image])).resolves.toHaveLength(
            2,
        );
    });

    it("shows agents' views, apps and images under ?remote, and takes pasted images", async () => {
        const api = createMockApi("?remote");
        const served = [
            "view_put",
            "app_put",
            "session_app_call",
            "session_image",
            "session_images_keep",
            "attachments_root",
        ];
        expect(served.filter((command) => !api.remote?.offers(command))).toEqual([]);
        // Opening them is for the Mac's own screen.
        expect(api.remote?.offers("view_open")).toBe(false);
        expect(api.remote?.offers("session_image_open")).toBe(false);
        await expect(api.attachmentsRoot()).resolves.toBeTypeOf("string");
        const csp = { connect: [], resources: [], frames: [], base_uris: [] };
        await expect(api.appUrl(3, "toolu_1", "<html></html>", csp)).resolves.toMatchObject({
            reaches: [],
        });
        await expect(api.sessionImageOpen(3, "/tmp/a.png")).rejects.toBe(ON_THE_MAC);
    });

    it("goes by each rule for agents' views that its address asks for", async () => {
        const rule = (search: string) => createMockApi(search).viewRule("somewhere");
        expect(await rule("")).toEqual({ rule: "held" });
        expect(await rule("?remote")).toEqual({ rule: "held" });
        expect(await rule("?views=press")).toEqual({ rule: "after_press" });
        expect(await rule("?touch&remote&views=press")).toEqual({ rule: "after_press" });

        const none = createMockApi("?remote&views=none");
        expect(none.remote?.offers("view_put")).toBe(false);
        expect(none.remote?.offers("app_put")).toBe(false);
        expect(none.remote?.offers("session_image")).toBe(true);
        expect(await none.viewRule("nowhere")).toEqual({ rule: "not_shown" });

        const said = vi.fn();
        createMockApi("?views=wait").viewRule("somewhere").then(said, said);
        await Promise.resolve();
        expect(said).not.toHaveBeenCalled();
    });

    it("keeps terminals and the task's browser off, the switch turning them on and off", async () => {
        const api = createMockApi();
        const settings = await api.settings();
        expect(settings.remote_shell).toBe(false);
        await api.setSettings({ ...settings, remote_shell: true });
        expect((await api.settings()).remote_shell).toBe(true);
        await api.setSettings({ ...settings, remote_shell: false });
        expect((await api.settings()).remote_shell).toBe(false);
    });

    it("leaves terminals, screens' Claude Code, the browser and the device to the Mac under ?remote", async () => {
        const api = createMockApi("?remote");
        expect(SHELL.filter((command) => api.remote?.offers(command))).toEqual([]);
        expect((await api.settings()).remote_shell).toBe(false);
        await expect(api.terminalOpen(1, 80, 24)).rejects.toBe(ON_THE_MAC);
        await expect(api.helperTerminalOpen(1, 80, 24)).rejects.toBe(ON_THE_MAC);
        await expect(api.browserShow(1, null, { width: 640, height: 480, scale: 1 })).rejects.toBe(
            ON_THE_MAC,
        );
        await expect(api.deviceShow(1, { width: 360, height: 800, scale: 1 })).rejects.toBe(
            ON_THE_MAC,
        );
        // Heard over the events, which carry none of them: listening hears nothing.
        const printed: string[] = [];
        const stop = await api.onTerminalOutput((output) => printed.push(output.data));
        for (const listen of [api.onClaudeTerminalOutput, api.onBrowserEvent, api.onDeviceEvent]) {
            (await listen(() => undefined))();
        }
        await api.terminalWrite(1, "ls\r").catch(() => undefined);
        expect(printed).toEqual([]);
        stop();
    });

    it("serves a newer UI a moment after `update ui`, told of once", async () => {
        vi.useFakeTimers();
        try {
            const api = createMockApi("?remote");
            const told = vi.fn();
            api.remote?.onUiChanged(told);
            await api.sessionSend(3, "hello");
            await vi.advanceTimersByTimeAsync(10_000);
            expect(told).not.toHaveBeenCalled();
            await api.sessionSend(3, "update ui");
            await vi.advanceTimersByTimeAsync(10_000);
            expect(told).toHaveBeenCalledTimes(1);
            expect((await sessionOf(api, 3))?.status).toBe("idle");
        } finally {
            vi.useRealTimers();
        }
    });

    it("serves terminals and the task's browser under ?remote=shell, and nothing more", async () => {
        const api = createMockApi("?remote=shell");
        expect(api.remote?.paired()).toBe(true);
        expect([...SERVED, ...SHELL].filter((command) => !api.remote?.offers(command))).toEqual([]);
        expect((await api.settings()).remote_shell).toBe(true);
        // What stays on the Mac all the same: Homebrew, its screen, Settings, what cannot be
        // undone, and the task panel but for its changes.
        for (const command of [
            "browser_install",
            "browser_raise",
            "browser_sites",
            "device_choices",
            "terminal_config_save",
            "session_delete",
            "task_remove",
            "task_files",
            "task_line_authors",
            "task_change_version",
        ]) {
            expect(api.remote?.offers(command)).toBe(false);
        }
        await expect(api.browserInstall()).rejects.toBe(ON_THE_MAC);
        await expect(api.browserRaise(1, null)).rejects.toBe(ON_THE_MAC);
        const printed: string[] = [];
        await api.onTerminalOutput((output) => printed.push(output.data));
        await api.terminalOpen(1, 80, 24);
        await expect.poll(() => printed.join("")).not.toBe("");
    });

    it("answers under ?remote what a window elsewhere does without the Mac", async () => {
        const api = createMockApi("?remote");
        expect(await api.dictationAvailable()).toBe(false);
        expect(await api.linksWaiting()).toEqual([]);
        expect(await api.sessionWindows()).toEqual([]);
        expect(await api.pickFiles()).toEqual([]);
        expect(await api.pickFolder()).toBeNull();
        expect((await api.updateState()).state).toBe("unknown");
        await expect(api.pickSavePath("conversation.md", "markdown")).rejects.toBe(ON_THE_MAC);
    });
});

describe("MockPairing", () => {
    it("refuses a name as the core does: empty, over 60 characters, or with a control character", () => {
        const pairing = new MockPairing(Date.now());
        for (const name of ["  ", "x".repeat(61), "Phone\u0007"]) {
            expect(() => pairing.redeem(SAMPLE_PAIRING_CODE, name, Date.now())).toThrow();
        }
        expect(pairing.redeem(SAMPLE_PAIRING_CODE, "x".repeat(60), Date.now()).name).toHaveLength(
            60,
        );
    });

    it("tells a device paired or revoked, as the core does on session 0", () => {
        const told: AgentEvent[] = [];
        const pairing = new MockPairing(Date.now(), (event) => told.push(event));
        const device = pairing.redeem(SAMPLE_PAIRING_CODE, "Phone", Date.now());
        pairing.revoke(device.id);
        expect(told).toEqual([
            { type: "config_changed", kind: "paired_devices" },
            { type: "config_changed", kind: "paired_devices" },
        ]);
    });
});

describe("commandOf", () => {
    it("names a method's command as the core does", () => {
        expect(commandOf("sessionClose")).toBe("session_close");
        expect(commandOf("overview")).toBe("overview");
        expect(commandOf("viewUrl")).toBe("view_put");
        expect(commandOf("viewRule")).toBe("view_rule");
        expect(commandOf("appUrl")).toBe("app_put");
    });
});
