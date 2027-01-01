import { describe, expect, it } from "vitest";
import type { AgentEvent, Project, Session, Task } from "./api/types";
import {
    errorSaid,
    inbox,
    inboxCount,
    inboxKeys,
    pickUpSessions,
    requestsSaid,
    standsSince,
    waitedSaid,
    waitingOn,
} from "./inbox";
import { PLAN_TOOL } from "./transcript";

const NOW = Date.UTC(2026, 10, 28, 12);

const session = (
    id: number,
    status: Session["status"],
    unread = false,
    snoozedUntil = null as number | null,
    activeAt = 0,
) =>
    ({
        id,
        status,
        unread,
        waits_on: null,
        title: `s${id}`,
        snoozed_until: snoozedUntil,
        active_at: activeAt,
        status_since: activeAt,
    }) as Session;
const task = (
    name: string,
    sessions: Session[],
    archived = false,
    doneAt = null as number | null,
) => ({ name, sessions, archived, done_at: doneAt }) as Task;
const project = (name: string, tasks: Task[]) => ({ name, tasks }) as Project;

describe("inbox", () => {
    const projects = [
        project("storefront", [
            task("one", [session(1, "idle", true), session(2, "working"), session(3, "errored")]),
            task("old", [session(4, "waiting")], true),
        ]),
        project("fsum", [task("two", [session(5, "waiting"), session(6, "idle")])]),
    ];

    it("lists what waits, the most urgent kind first", () => {
        const items = inbox(projects, NOW);
        expect(items.map((item) => [item.session.id, item.kind])).toEqual([
            [5, "waiting"],
            [3, "errored"],
            [1, "unread"],
        ]);
        expect(items[0]).toMatchObject({ project: "fsum", task: "two" });
    });

    it("leaves out busy and idle sessions, and archived tasks", () => {
        const ids = inbox(projects, NOW).map((item) => item.session.id);
        expect(ids).not.toContain(2);
        expect(ids).not.toContain(6);
        expect(ids).not.toContain(4);
    });

    it("counts a busy session's unread flag for nothing", () => {
        expect(inbox([project("p", [task("t", [session(7, "working", true)])])], NOW)).toEqual([]);
    });

    it("leaves out a snoozed session until its time, whatever it waits for", () => {
        const later = NOW / 1000 + 3600;
        const asleep = [
            project("p", [
                task("t", [
                    session(8, "idle", true, later),
                    session(9, "waiting", false, later),
                    session(10, "errored", false, later),
                    session(11, "idle", true, NOW / 1000 - 1),
                ]),
            ]),
        ];
        expect(inbox(asleep, NOW).map((item) => item.session.id)).toEqual([11]);
        // Once its time has come, it is back where it belongs.
        const woken = inbox(asleep, (later + 1) * 1000).map((item) => item.session.id);
        expect(woken).toEqual([9, 10, 8, 11]);
    });

    it("is empty when nothing waits", () => {
        expect(inbox([], NOW)).toEqual([]);
    });
});

describe("inboxCount", () => {
    const later = NOW / 1000 + 3600;
    const projects = [
        project("storefront", [
            task("one", [
                session(1, "idle", true),
                session(2, "waiting"),
                session(3, "errored", true),
                // At work again on its own, with its earlier answer not looked at.
                session(4, "working", true),
            ]),
            task("old", [session(5, "waiting"), session(6, "idle", true)], true),
        ]),
        project("fsum", [task("two", [session(7, "idle", true), session(8, "idle", true, later)])]),
    ];

    it("counts what the inbox lists, a failed agent as needing you", () => {
        expect(inboxCount(projects, NOW, [])).toEqual({ needYou: 2, unread: 2 });
        const listed = inbox(projects, NOW).length;
        const { needYou, unread } = inboxCount(projects, NOW, []);
        expect(needYou + unread).toBe(listed);
    });

    it("leaves out a busy session's unread flag, archived tasks and snoozed sessions", () => {
        const busy = [project("p", [task("t", [session(4, "working", true)])])];
        expect(inboxCount(busy, NOW, [])).toEqual({ needYou: 0, unread: 0 });
        const old = [project("p", [task("t", [session(5, "waiting")], true)])];
        expect(inboxCount(old, NOW, [])).toEqual({ needYou: 0, unread: 0 });
        const asleep = [project("p", [task("t", [session(8, "idle", true, later)])])];
        expect(inboxCount(asleep, NOW, [])).toEqual({ needYou: 0, unread: 0 });
        expect(inboxCount(asleep, (later + 1) * 1000, [])).toEqual({ needYou: 0, unread: 1 });
    });

    it("leaves out the session on screen, whatever it waits for", () => {
        expect(inboxCount(projects, NOW, [1])).toEqual({ needYou: 2, unread: 1 });
        expect(inboxCount(projects, NOW, [2])).toEqual({ needYou: 1, unread: 2 });
        expect(inboxCount(projects, NOW, [3])).toEqual({ needYou: 1, unread: 2 });
        // With only the one on screen to read, there is no count to click.
        const alone = [project("p", [task("t", [session(9, "idle", true)])])];
        expect(inboxCount(alone, NOW, [9])).toEqual({ needYou: 0, unread: 0 });
        expect(inboxCount(alone, NOW, [10])).toEqual({ needYou: 0, unread: 1 });
    });

    it("leaves out every session on screen side by side", () => {
        expect(inboxCount(projects, NOW, [1, 2])).toEqual({ needYou: 1, unread: 1 });
        expect(inboxCount(projects, NOW, [1, 2, 3, 7])).toEqual({ needYou: 0, unread: 0 });
        // One that waits for nothing takes nothing off the count.
        expect(inboxCount(projects, NOW, [2, 6])).toEqual({ needYou: 1, unread: 2 });
    });
});

describe("pickUpSessions", () => {
    const later = NOW / 1000 + 3600;
    const projects = [
        project("storefront", [
            task("one", [session(1, "idle"), session(2, "working"), session(3, "waiting")]),
            task("old", [session(4, "idle")], true),
        ]),
        project("fsum", [
            task("two", [session(5, "idle", false, later), session(6, "idle", true)]),
            task("done", [session(7, "idle")], false, NOW / 1000 - 3600),
        ]),
    ];
    const ids = (limit: number) =>
        pickUpSessions(projects, NOW, limit).map((item) => item.session.id);

    it("lists what waits first, then the rest in the sidebar's order", () => {
        expect(ids(10)).toEqual([3, 6, 1, 2]);
        expect(pickUpSessions(projects, NOW, 1)[0]).toMatchObject({
            project: "storefront",
            task: "one",
        });
    });

    it("leaves out snoozed sessions, and removed tasks and those put away, and stops at the limit", () => {
        expect(ids(10)).not.toContain(4);
        expect(ids(10)).not.toContain(5);
        expect(ids(10)).not.toContain(7);
        expect(ids(3)).toEqual([3, 6, 1]);
    });

    it("lists the rest by when each was last active, the latest first, across repositories", () => {
        const at = (minutesAgo: number) => NOW / 1000 - minutesAgo * 60;
        const across = [
            project("storefront", [
                task("one", [session(1, "idle", false, null, at(90)), session(2, "waiting")]),
                task("two", [session(3, "idle", false, null, at(5))]),
            ]),
            project("fsum", [
                task("three", [
                    session(4, "working", false, null, at(30)),
                    session(5, "idle", false, null, at(30)),
                ]),
            ]),
        ];
        const listed = pickUpSessions(across, NOW, 10).map((item) => item.session.id);
        // What waits stays first; 4 and 5 were active at once, and keep the sidebar's order.
        expect(listed).toEqual([2, 3, 4, 5, 1]);
    });
});

describe("waitedSaid", () => {
    it("says how long a session has stood as it does, in a few letters", () => {
        const since = (minutesAgo: number) => NOW / 1000 - minutesAgo * 60;
        expect(waitedSaid({ status_since: since(20), active_at: since(1) }, NOW)).toBe("20 min");
        expect(waitedSaid({ status_since: since(125), active_at: since(1) }, NOW)).toBe("2h");
    });

    it("counts from when the session was last active where the core does not know", () => {
        const older = { status_since: null, active_at: NOW / 1000 - 3 * 3600 };
        expect(standsSince(older)).toBe(older.active_at);
        expect(waitedSaid(older, NOW)).toBe("3h");
    });
});

describe("waitingOn", () => {
    const asking = { id: 1, status: "waiting", interactive: false } as Session;
    const request = (id: string, tool: string, input: unknown): AgentEvent => ({
        type: "permission_request",
        request_id: id,
        tool_name: tool,
        input,
        description: null,
    });

    it("offers Allow for a plain tool request, with what it runs", () => {
        const waiting = waitingOn(asking, [request("r1", "Bash", { command: "git push" })]);
        expect(waiting).toEqual({
            ask: "Allow Bash?",
            detail: "git push",
            allow: "r1",
            count: 1,
        });
    });

    it("never offers Allow for a question, a plan, a proposal or a command's choices", () => {
        const question = request("q", "AskUserQuestion", {
            questions: [{ question: "Which?", header: "", options: [{ label: "A" }] }],
        });
        expect(waitingOn(asking, [question])).toMatchObject({
            ask: "Asks a question",
            allow: null,
        });
        const plan = request("p", PLAN_TOOL, { plan: "Do it" });
        expect(waitingOn(asking, [plan])).toMatchObject({ ask: "Approve this plan?", allow: null });
        const proposal: AgentEvent = {
            type: "config_proposed",
            request_id: "c",
            title: "Add a rule",
            detail: "",
        };
        expect(waitingOn(asking, [proposal])).toMatchObject({
            ask: "Proposes a change to the settings",
            allow: null,
            detail: "Add a rule",
        });
        const choices: AgentEvent = {
            type: "command_asked",
            request_id: "m",
            command: "model",
            questions: [
                {
                    question: "Which model?",
                    header: "Model",
                    options: [{ label: "opus", description: "" }],
                    multiSelect: false,
                },
            ],
        };
        expect(waitingOn(asking, [choices])).toMatchObject({
            ask: "Choices of /model",
            allow: null,
        });
    });

    it("says a site waits to be opened until it is answered, never offering Allow", () => {
        const asked: AgentEvent = {
            type: "site_asked",
            request_id: "w",
            host: "docs.example.com",
            url: "https://docs.example.com/guide",
            tab: "T1",
            local: false,
        };
        expect(waitingOn(asking, [asked])).toEqual({
            ask: "Asks to open a new site",
            detail: "docs.example.com",
            allow: null,
            count: 1,
        });
        const answered: AgentEvent = { type: "site_answered", request_id: "w", answer: "gone" };
        expect(waitingOn(asking, [asked, answered])).toBeNull();
    });

    it("says an agent asks for a secret until it is kept or declined, never offering Allow", () => {
        const asked: AgentEvent = {
            type: "config_proposed",
            request_id: "s",
            title: "Keep the secret `STRIPE_TEST_KEY` for storefront?",
            detail: "The checkout tests call Stripe in test mode.",
            secret: "STRIPE_TEST_KEY",
        };
        expect(waitingOn(asking, [asked])).toEqual({
            ask: "Asks for a secret",
            detail: "Keep the secret `STRIPE_TEST_KEY` for storefront?",
            allow: null,
            count: 1,
        });
        for (const accepted of [true, false]) {
            const answered: AgentEvent = { type: "config_answered", request_id: "s", accepted };
            expect(waitingOn(asking, [asked, answered])).toBeNull();
        }
    });

    it("says a helper waits in its terminal, and nothing before events are read", () => {
        const helper = { ...asking, interactive: true };
        expect(waitingOn(helper, [])).toMatchObject({
            ask: "Waits for you in its terminal",
            allow: null,
        });
        expect(waitingOn(asking, [])).toBeNull();
    });

    it("counts every request that waits, answering the latest", () => {
        const events = [
            request("r1", "Bash", { command: "ls" }),
            request("r2", "Edit", { file_path: "a.ts" }),
            request("r3", "Bash", { command: "rm x" }),
            { type: "permission_answered", request_id: "r2", allowed: true } as AgentEvent,
        ];
        const waiting = waitingOn(asking, events);
        expect(waiting).toMatchObject({ allow: "r3", detail: "rm x", count: 2 });
        expect(waiting && requestsSaid(waiting)).toBe("2 requests");
        expect(requestsSaid({ ask: "", detail: null, allow: null, count: 1 })).toBe("1 request");
    });
});

describe("errorSaid", () => {
    it("says how the agent stopped, its first line apart", () => {
        const events: AgentEvent[] = [{ type: "exited", code: 1, stderr: "boom\nat line 3" }];
        expect(errorSaid(events)).toEqual({
            line: "The agent stopped with exit code 1.",
            all: "The agent stopped with exit code 1.\nboom\nat line 3",
        });
        const killed: AgentEvent = { type: "exited", code: null, stderr: "", signal: 9 };
        expect(errorSaid([killed])).toEqual({
            line: "The agent was ended from outside, not by Swarmed.",
            all:
                "The agent was ended from outside, not by Swarmed.\n" +
                "The system can do this when memory runs low, and so can another program.",
        });
        expect(errorSaid([{ type: "exited", code: 0, stderr: "" }])).toBeNull();
        expect(errorSaid([{ type: "exited", code: null, stderr: "" }])).toBeNull();
        expect(errorSaid([])).toBeNull();
    });
});

describe("inboxKeys", () => {
    it("lists moving and opening, and allowing with the app's own shortcut where a row offers it", () => {
        expect(inboxKeys(false)).toEqual([
            { keys: ["↑↓"], does: "move" },
            { keys: ["↩"], does: "open" },
        ]);
        expect(inboxKeys(true).at(-1)).toEqual({ keys: ["⌘↩"], does: "allow a tool request" });
    });
});
