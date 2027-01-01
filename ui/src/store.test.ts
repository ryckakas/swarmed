import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { usageOf } from "./accounts";
import { newSession, snoozeSession } from "./actions";
import { agentNow } from "./agentsNow";
import { api as moduleApi } from "./api";
import {
    AnswerGone,
    AnswerLost,
    type Api,
    LINK_UP,
    LinkError,
    type LinkStanding,
} from "./api/client";
import { createMockApi, sampleProjects } from "./api/mock";
import { plainAgent } from "./api/mockAgents";
import { BOOTS_IN, MADE_IN } from "./api/mockDevices";
import { type GroupHost, sampleGroupAdd, sampleGroupTaskMade } from "./api/mockGroups";
import type {
    AccountUsage,
    Action,
    ActionRun,
    AgentEvent,
    AgentInfo,
    CleanupRun,
    CustomLayout,
    Guide,
    HookRun,
    LinkOpened,
    PhoneStatus,
    Project,
    PullFixes,
    Session,
    SessionEvent,
    SessionHistory,
    SideAnswer,
    SideTurn,
    Style,
    Unpublished,
    UsageOfAccount,
} from "./api/types";
import { CHATS } from "./chats";
import { NOTHING_HELD } from "./guide";
import { inbox } from "./inbox";
import { appearanceOf, customLayoutOf, type Look, stylesheetOf } from "./look";
import { NO_CHOICES } from "./phoneNew";
import { typeOwn, unanswered } from "./questions";
import { removalKey, removalShown } from "./removal";
import { draftKey, emptyDraft, withDraftComment, withoutReview, withReply } from "./reviewing";
import { NO_DRAFT } from "./sending";
import {
    appendEvent,
    CONVERSATION_SHOWN,
    configProblemsSaid,
    connect,
    connectWindow,
    drainLinks,
    type FileShown,
    heardWhileReading,
    heldAlready,
    keepOnScreen,
    menuChosen,
    type Reading,
    showHeldLink,
    useStore,
    withEvent,
    withHeldEvent,
    withMessageToggled,
    withStreamed,
} from "./store";
import { PLAN_TOOL } from "./transcript";
import { findSession, findSessionHome, withSession } from "./tree";
import { unsentPlaces } from "./unsent";
import { sourceKey } from "./useChanges";
import { wordsFor } from "./wording";

const text = (value: string): AgentEvent => ({ type: "text", text: value });
const published = (sessionId: number, event: AgentEvent): SessionEvent => ({
    session_id: sessionId,
    status: null,
    event,
});

beforeEach(() => {
    useStore.setState({
        projects: [],
        events: {},
        historyUpto: {},
        asked: {},
        halfAnswers: {},
        planRevisions: {},
        selectedSessionId: null,
        panes: [],
        arrangement: "columns",
        onePane: false,
        phoneTab: null,
        windowed: [],
        windowOf: null,
        terminalsOpen: [],
        renameAsked: null,
        subView: null,
        reviewing: null,
        problem: null,
    });
});

describe("counting edits", () => {
    /** The sample, with the group shop of storefront and fsum, its task checkout in session 900. */
    function withGroupSession() {
        const projects = sampleProjects();
        const base = projects[0]?.tasks[0];
        const session = base?.sessions[0];
        if (!(base && session)) {
            throw new Error("the sample has a task with a session");
        }
        let id = 5000;
        const host: GroupHost = {
            projects: () => projects,
            task: (project, name, branch, worktree) => {
                id += 1;
                const made = { ...structuredClone(base), id, project_id: project.id, name, branch };
                return { ...made, worktree_path: worktree, sessions: [], pull: null };
            },
            branch: (name) => `you/${name}`,
            newSession: () => session,
        };
        const group = sampleGroupAdd(projects, "shop", ["storefront", "fsum"]);
        const { task, members } = sampleGroupTaskMade(host, group, "checkout");
        task.sessions = [{ ...session, id: 900, task_id: task.id }];
        return { projects, task, members: members.map((member) => member.task.id), own: base };
    }
    const turnDone: AgentEvent = {
        type: "turn_done",
        is_error: false,
        result: null,
        cost_usd: 0.01,
        duration_ms: 1200,
    };

    it("counts an edit for a group task's session's task and each of its members", () => {
        const { projects, task, members } = withGroupSession();
        useStore.setState({ projects, edits: {} });
        useStore.getState().apply(published(900, turnDone));
        const [storefront, fsum] = members;
        expect(useStore.getState().edits).toEqual({
            [task.id]: 1,
            [storefront ?? -1]: 1,
            [fsum ?? -1]: 1,
        });
        // Text alone edits nothing.
        useStore.getState().apply(published(900, text("Done.")));
        expect(useStore.getState().edits[task.id]).toBe(1);
    });

    it("counts one for a repository's task alone", () => {
        const { projects, task, own } = withGroupSession();
        const session = own.sessions[0]?.id ?? -1;
        useStore.setState({ projects, edits: {} });
        useStore.getState().apply(published(session, turnDone));
        expect(useStore.getState().edits).toEqual({ [own.id]: 1 });
        expect(useStore.getState().edits[task.id]).toBeUndefined();
    });
});

describe("proposing plan changes", () => {
    const plan = (requestId: string): AgentEvent => ({
        type: "permission_request",
        request_id: requestId,
        tool_name: PLAN_TOOL,
        input: { plan: "Read, then change." },
        description: null,
    });
    beforeEach(() => useStore.setState({ events: { 3: [plan("p1")] }, drafts: {} }));

    it("opens the composer without touching its draft or answering, across session switches", async () => {
        const api = createMockApi();
        const draft = { text: "already drafted", files: ["/a"], images: [] };
        useStore.setState({ terminalsOpen: [3, 4], drafts: { 3: draft } });
        useStore.getState().proposePlanChanges(3, "p1");
        expect(useStore.getState().terminalsOpen).toEqual([4]);
        expect(useStore.getState().drafts[3]).toBe(draft);
        expect(useStore.getState().events[3]).toEqual([plan("p1")]);
        const revision = useStore.getState().planRevisions[3];
        await useStore.getState().open(api, 4);
        await useStore.getState().open(api, 3);
        expect(useStore.getState().planRevisions[3]).toBe(revision);
        useStore.getState().proposePlanChanges(3, "p1");
        expect(useStore.getState().planRevisions[3]).not.toBe(revision);
        expect(useStore.getState().drafts[3]).toBe(draft);
        useStore.getState().setPlanRevision(3, null);
        expect(useStore.getState().planRevisions[3]).toBeUndefined();
        expect(useStore.getState().drafts[3]).toBe(draft);
    });

    it("drops stale intent on an answer or a new request, and can revise the next plan", () => {
        useStore.getState().proposePlanChanges(3, "p1");
        useStore
            .getState()
            .apply(published(3, { type: "permission_answered", request_id: "p1", allowed: false }));
        expect(useStore.getState().planRevisions).toEqual({});
        useStore.getState().proposePlanChanges(3, "p1");
        expect(useStore.getState().planRevisions).toEqual({});
        useStore.getState().apply(published(3, plan("p2")));
        useStore.getState().proposePlanChanges(3, "p2");
        expect(useStore.getState().planRevisions[3]?.requestId).toBe("p2");
        useStore.getState().apply(
            published(3, {
                type: "turn_done",
                is_error: true,
                result: null,
                cost_usd: null,
                duration_ms: null,
            }),
        );
        expect(useStore.getState().planRevisions).toEqual({});
    });

    it("forgets revision intent with closed, deleted, and removed sessions", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        for (const id of [3, 4, 5]) {
            useStore.setState((state) => ({ events: { ...state.events, [id]: [plan("p1")] } }));
            useStore.getState().proposePlanChanges(id, "p1");
        }
        await useStore.getState().deleteSession(api, 4);
        expect(Object.keys(useStore.getState().planRevisions)).toEqual(["3", "5"]);
        await useStore.getState().close(api, 5, false);
        expect(Object.keys(useStore.getState().planRevisions)).toEqual(["3"]);
        useStore.getState().forgetTasks([2]);
        expect(useStore.getState().planRevisions).toEqual({});
    });
});

describe("the Compact now line", () => {
    beforeEach(() => useStore.setState({ compactKeeps: {} }));

    it("keeps what it holds per session until sent, and forgets it with the session", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        for (const id of [3, 4, 5]) {
            useStore.getState().editCompactKeep(id, `the plan of ${id}`);
        }
        await useStore.getState().open(api, 3);
        expect(useStore.getState().compactKeeps[4]).toBe("the plan of 4");
        // Sent, it empties, and nothing is kept for it.
        useStore.getState().editCompactKeep(3, "");
        expect(Object.keys(useStore.getState().compactKeeps)).toEqual(["4", "5"]);
        await useStore.getState().deleteSession(api, 4);
        expect(Object.keys(useStore.getState().compactKeeps)).toEqual(["5"]);
        await useStore.getState().close(api, 5, false);
        expect(useStore.getState().compactKeeps).toEqual({});
    });
});

describe("appendEvent", () => {
    it("adds to an open transcript and ignores sessions that are not open", () => {
        const events = { 1: [text("a")] };
        expect(appendEvent(events, published(1, text("b")))).toEqual({ 1: [text("a"), text("b")] });
        expect(appendEvent(events, published(2, text("b")))).toBe(events);
    });

    it("leaves a background action's run out of the transcript", () => {
        const events = { 1: [text("a")] };
        const run: AgentEvent = { type: "action_run", run: 3, state: "running" };
        expect(appendEvent(events, published(1, run))).toBe(events);
    });
});

describe("heldAlready", () => {
    const stored = (sessionId: number, id: number | null): SessionEvent => ({
        ...published(sessionId, text("said")),
        event_id: id,
    });

    it("holds what was stored up to where the session's history read went", () => {
        const upto = { 1: 5 };
        expect(heldAlready(upto, stored(1, 4))).toBe(true);
        expect(heldAlready(upto, stored(1, 5))).toBe(true);
        expect(heldAlready(upto, stored(1, 6))).toBe(false);
    });

    it("holds nothing only shown, of a history never read, or of another session", () => {
        expect(heldAlready({ 1: 5 }, stored(1, null))).toBe(false);
        expect(heldAlready({ 1: 5 }, published(1, text("made up here")))).toBe(false);
        expect(heldAlready({}, stored(1, 4))).toBe(false);
        expect(heldAlready({ 2: 5 }, stored(1, 4))).toBe(false);
    });
});

describe("withHeldEvent", () => {
    const piece: AgentEvent = { type: "text_delta", text: "Rain" };

    it("ends a reply being written for an event that ends one", () => {
        const events = { 1: [text("Rain falls."), piece] };
        const done: AgentEvent = { type: "turn_done", is_error: false, result: null, cost_usd: 0 };
        expect(withHeldEvent(events, published(1, text("Rain falls.")))).toEqual({
            1: [text("Rain falls.")],
        });
        expect(withHeldEvent(events, published(1, done))).toEqual({ 1: [text("Rain falls.")] });
    });

    it("leaves the transcripts as they are otherwise", () => {
        const writing = { 1: [text("a"), piece] };
        const renamed: AgentEvent = { type: "renamed", title: "Rain" };
        expect(withHeldEvent(writing, published(1, renamed))).toBe(writing);
        expect(withHeldEvent(writing, published(2, text("b")))).toBe(writing);
        const written = { 1: [text("a")] };
        expect(withHeldEvent(written, published(1, text("a")))).toBe(written);
    });
});

describe("a background action being started", () => {
    const migrate = {
        name: "Migrate",
        icon: "",
        prompt: "",
        command: "pnpm db:migrate",
        background: true,
        of_project: false,
    };
    // Each press waits on an answer the test gives, as a run that takes its time would.
    const held = () => {
        const answers: ((run: ActionRun) => void)[] = [];
        const api: Api = {
            ...createMockApi(),
            actionRun: () => new Promise<ActionRun>((resolve) => answers.push(resolve)),
        };
        return { api, answers };
    };

    it("waits in the store until its press comes back, and says a quick failure", async () => {
        const { api, answers } = held();
        const pressed = useStore.getState().startAction(api, 4, migrate);
        expect(useStore.getState().actionsStarting).toEqual({ 4: ["Migrate"] });
        answers[0]?.({ id: 1, state: "failed", code: 1 });
        await pressed;
        expect(useStore.getState().actionsStarting).toEqual({});
        expect(useStore.getState().problem).toMatch(/^`Migrate` ended with code 1: /);
    });

    it("goes with its session, closed or deleted, and is not put back when its press comes back", async () => {
        const { api, answers } = held();
        await useStore.getState().refresh(api);
        const first = useStore.getState().startAction(api, 4, migrate);
        const second = useStore.getState().startAction(api, 5, migrate);
        expect(Object.keys(useStore.getState().actionsStarting)).toEqual(["4", "5"]);
        await useStore.getState().deleteSession(api, 4);
        expect(useStore.getState().actionsStarting).toEqual({ 5: ["Migrate"] });
        await useStore.getState().close(api, 5, false);
        expect(useStore.getState().actionsStarting).toEqual({});
        for (const answer of answers) {
            answer({ id: 2, state: "running", code: null });
        }
        await Promise.all([first, second]);
        expect(useStore.getState().actionsStarting).toEqual({});
        expect(useStore.getState().problem).toBeNull();
    });
});

describe("a background action's run", () => {
    it("has the Background lists read again as it starts and ends, and the row's count follow", () => {
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...createMockApi(),
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        useStore.setState({ projects: sampleProjects(), backgroundHeard: 0 });
        const disconnect = connect(api);
        const background = { agents: 0, commands: 1 };
        heard({
            ...published(4, { type: "action_run", run: 3, state: "running" }),
            background,
        });
        heard(published(4, { type: "action_run", run: 3, state: "completed" }));
        expect(useStore.getState().backgroundHeard).toBe(2);
        expect(findSession(useStore.getState().projects, 4)?.background).toEqual(background);
        disconnect();
    });
});

describe("askToHighlight", () => {
    it("opens the palette of one row at a time, with what hid the row unfolded", () => {
        useStore.setState({
            projects: sampleProjects(),
            folded: [],
            foldedTasks: [2],
            doneShown: [],
            highlighting: null,
        });
        // Nothing hides the task's own row: nothing is unfolded for it.
        useStore
            .getState()
            .askToHighlight({ kind: "task", project: "storefront", task: "invoice-export" });
        expect(useStore.getState().highlighting).toEqual({
            kind: "task",
            project: "storefront",
            task: "invoice-export",
        });
        expect(useStore.getState().foldedTasks).toEqual([2]);
        // A session of that folded task brings its rows back into view.
        useStore.getState().askToHighlight({ kind: "session", id: 3 });
        expect(useStore.getState().highlighting).toEqual({ kind: "session", id: 3 });
        expect(useStore.getState().foldedTasks).toEqual([]);
        useStore.getState().askToHighlight(null);
        expect(useStore.getState().highlighting).toBeNull();
    });
});

describe("open", () => {
    it("selects the session and loads its history once", async () => {
        let reads = 0;
        const api: Api = {
            ...createMockApi(),
            sessionEvents: async () => {
                reads += 1;
                return { events: [text("history")], upto: 1 };
            },
        };
        await useStore.getState().open(api, 7);
        await useStore.getState().open(api, 7);

        expect(useStore.getState().selectedSessionId).toBe(7);
        expect(useStore.getState().events[7]).toEqual([text("history")]);
        expect(reads).toBe(1);
    });

    it("reads again when an event arrives while the history is loading", async () => {
        const stored = [text("first")];
        let release: () => void = () => undefined;
        const gate = new Promise<void>((resolve) => {
            release = resolve;
        });
        let reads = 0;
        const api: Api = {
            ...createMockApi(),
            sessionEvents: async () => {
                reads += 1;
                const snapshot = { events: [...stored], upto: stored.length };
                if (reads === 1) {
                    await gate;
                }
                return snapshot;
            },
        };

        const opening = useStore.getState().open(api, 7);
        // The agent says something after the first read started but before it returned.
        stored.push(text("second"));
        useStore.getState().apply(published(7, text("second")));
        release();
        await opening;

        expect(reads).toBe(2);
        expect(useStore.getState().events[7]).toEqual([text("first"), text("second")]);
    });

    it("does not read again for the pieces of a reply, and shows them once it has read", async () => {
        let release: () => void = () => undefined;
        const gate = new Promise<void>((resolve) => {
            release = resolve;
        });
        let reads = 0;
        const api: Api = {
            ...createMockApi(),
            sessionEvents: async () => {
                reads += 1;
                await gate;
                return { events: [text("first")], upto: 1 };
            },
        };
        const delta = (value: string): AgentEvent => ({ type: "text_delta", text: value });

        const opening = useStore.getState().open(api, 7);
        // The agent is in the middle of a reply: its pieces are published and never stored.
        useStore.getState().apply(published(7, delta("Rain ")));
        useStore.getState().apply(published(7, delta("falls")));
        useStore.getState().apply(published(7, { type: "config_changed", kind: "rule" }));
        release();
        await opening;

        expect(reads).toBe(1);
        expect(useStore.getState().events[7]).toEqual([text("first"), delta("Rain falls")]);
        // The rest of the reply joins what was heard while reading.
        useStore.getState().apply(published(7, delta(".")));
        expect(useStore.getState().events[7]).toEqual([text("first"), delta("Rain falls.")]);
    });

    it("shows a message once that the history holds and that is heard only after it", async () => {
        const said: AgentEvent = { type: "user_message", text: "Fix the export" };
        const api: Api = {
            ...createMockApi(),
            // The core stored the message under id 41 before this read, and publishes it after.
            sessionEvents: async () => ({ events: [said], upto: 41 }),
        };
        await useStore.getState().open(api, 7);
        useStore.getState().apply({ ...published(7, said), event_id: 41 });
        expect(useStore.getState().events[7]).toEqual([said]);

        // What is stored after the read is added.
        const reply = text("On it.");
        useStore.getState().apply({ ...published(7, reply), event_id: 42 });
        expect(useStore.getState().events[7]).toEqual([said, reply]);
        // So are the pieces of a reply, which are never stored.
        const piece: AgentEvent = { type: "text_delta", text: "Done" };
        useStore.getState().apply({ ...published(7, piece), event_id: null });
        expect(useStore.getState().events[7]).toEqual([said, reply, piece]);
    });

    it("ends a reply being written when the whole of it, in the history, is heard after", async () => {
        const delta = (value: string): AgentEvent => ({ type: "text_delta", text: value });
        let release: () => void = () => undefined;
        const gate = new Promise<void>((resolve) => {
            release = resolve;
        });
        const api: Api = {
            ...createMockApi(),
            // The whole reply was stored under id 8 before this read, and is published after.
            sessionEvents: async () => {
                await gate;
                return { events: [text("Rain falls.")], upto: 8 };
            },
        };
        const opening = useStore.getState().open(api, 7);
        useStore.getState().apply(published(7, delta("Rain falls.")));
        release();
        await opening;
        expect(useStore.getState().events[7]).toEqual([text("Rain falls."), delta("Rain falls.")]);

        useStore.getState().apply({ ...published(7, text("Rain falls.")), event_id: 8 });
        expect(useStore.getState().events[7]).toEqual([text("Rain falls.")]);
    });

    it("forgets how far a history read went with the session", async () => {
        const api: Api = {
            ...createMockApi(),
            sessionEvents: async () => ({ events: [text("history")], upto: 9 }),
            sessionDelete: async () => undefined,
        };
        await useStore.getState().open(api, 7);
        expect(useStore.getState().historyUpto).toEqual({ 7: 9 });
        await useStore.getState().deleteSession(api, 7);
        expect(useStore.getState().historyUpto).toEqual({});
    });

    it("reports a history that cannot be read", async () => {
        const api: Api = {
            ...createMockApi(),
            sessionEvents: async () => {
                throw new Error("session 7 not found");
            },
        };
        await useStore.getState().open(api, 7);
        expect(useStore.getState().problem).toBe("Error: session 7 not found");
    });
});

describe("followAsked", () => {
    const request = (id: string, tool = "Bash"): AgentEvent => ({
        type: "permission_request",
        request_id: id,
        tool_name: tool,
        input: { command: "git push" },
        description: null,
    });
    const answered = (id: string): AgentEvent => ({
        type: "permission_answered",
        request_id: id,
        allowed: true,
    });
    const stored = (event_id: number, event: AgentEvent) => ({ ...published(7, event), event_id });
    const asked = () => useStore.getState().asked[7]?.events;
    const { followAsked } = useStore.getState();

    /** A session whose history is `whole`, of which only `waiting` waits, up to event `upto`. */
    const holding = (whole: AgentEvent[], waiting: AgentEvent[], upto: number): Api => ({
        ...createMockApi(),
        sessionEvents: async (_, part) => ({ events: part ? waiting : whole, upto }),
    });
    /** Answers with each of `answers` once `release` is called for it. */
    const slowly = (...answers: SessionHistory[]) => {
        const waiting: (() => void)[] = [];
        const api: Api = {
            ...createMockApi(),
            sessionEvents: () =>
                new Promise((resolve) => {
                    const answer = answers.shift() ?? { events: [], upto: 0 };
                    waiting.push(() => resolve(answer));
                }),
        };
        const release = async () => {
            waiting.shift()?.();
            await new Promise((resolve) => setTimeout(resolve));
        };
        return { api, release, reads: () => waiting.length };
    };

    it("reads only what waits, once, and opens nothing", async () => {
        const reads: (boolean | undefined)[] = [];
        const mock = holding([text("said"), request("r1")], [request("r1")], 9);
        const api: Api = {
            ...mock,
            sessionEvents: (id, part) => {
                reads.push(part);
                return mock.sessionEvents(id, part);
            },
        };
        await Promise.all([followAsked(api, 7), followAsked(api, 7)]);
        await followAsked(api, 7);
        expect(reads).toEqual([true]);
        expect(asked()).toEqual([request("r1")]);
        const { events, historyUpto, panes, selectedSessionId } = useStore.getState();
        expect({ events, historyUpto, panes, selectedSessionId }).toEqual({
            events: {},
            historyUpto: {},
            panes: [],
            selectedSessionId: null,
        });
    });

    it("never passes for the conversation, which is read whole once it is opened", async () => {
        const whole = [text("said"), request("r1")];
        const api = holding(whole, [request("r1")], 9);
        await followAsked(api, 7);
        await useStore.getState().open(api, 7);
        expect(useStore.getState().events[7]).toEqual(whole);
        expect(useStore.getState().historyUpto[7]).toBe(9);
        expect(asked()).toEqual([request("r1")]);
    });

    it("loses nothing published while it is read, and shows nothing of it twice", async () => {
        const { api, release } = slowly({ events: [request("r1")], upto: 9 });
        const reading = followAsked(api, 7);
        const { apply } = useStore.getState();
        // The answer holds the first already; the second came after it.
        apply(stored(9, request("r1")));
        apply(stored(10, request("r2")));
        await release();
        await reading;
        expect(asked()).toEqual([request("r1"), request("r2")]);
        // Heard only after the answer, which held it.
        apply(stored(9, request("r1")));
        expect(asked()).toEqual([request("r1"), request("r2")]);
    });

    it("leaves out what was answered while it was read", async () => {
        const { api, release } = slowly({ events: [request("r1")], upto: 9 });
        const reading = followAsked(api, 7);
        useStore.getState().apply(stored(10, answered("r1")));
        await release();
        await reading;
        expect(asked()).toEqual([]);
    });

    it("follows the session: what is answered goes, what is asked next comes", async () => {
        await followAsked(holding([], [request("r1")], 9), 7);
        const { apply } = useStore.getState();
        const before = useStore.getState().asked;
        apply(stored(10, text("still thinking")));
        expect(useStore.getState().asked).toBe(before);
        apply(stored(11, answered("r1")));
        expect(asked()).toEqual([]);
        apply(stored(12, request("r2")));
        expect(asked()).toEqual([request("r2")]);
        const exited: AgentEvent = { type: "exited", code: 1, stderr: "boom" };
        apply(stored(13, exited));
        expect(asked()).toEqual([exited]);
    });

    it("drops a half-given answer whose request was answered elsewhere", async () => {
        await followAsked(holding([], [request("q1", "AskUserQuestion")], 9), 7);
        const half = unanswered([]);
        useStore.setState({ halfAnswers: { 7: { q1: half } } });
        useStore.getState().apply(stored(10, text("still there")));
        expect(useStore.getState().halfAnswers).toEqual({ 7: { q1: half } });
        useStore.getState().apply(stored(11, answered("q1")));
        expect(useStore.getState().halfAnswers).toEqual({});
    });

    it("has to be read again after a rewind, which counts by what it leaves out", async () => {
        await followAsked(holding([], [request("r1")], 9), 7);
        const rewound: AgentEvent = { type: "rewound", to: 1 };
        useStore.getState().apply(stored(10, rewound));
        expect(asked()).toBeUndefined();

        const { api, release, reads } = slowly(
            { events: [request("r1")], upto: 9 },
            { events: [], upto: 12 },
        );
        const reading = followAsked(api, 7);
        useStore.getState().apply(stored(12, rewound));
        await release();
        expect(reads()).toBe(1);
        await release();
        await reading;
        expect(asked()).toEqual([]);
    });

    it("tells whoever asked of a read that fails, and nobody else", async () => {
        const api: Api = {
            ...createMockApi(),
            sessionEvents: () => Promise.reject(new Error("no link")),
        };
        await expect(followAsked(api, 7)).rejects.toThrow("no link");
        expect(useStore.getState().problem).toBeNull();
        await followAsked(holding([], [request("r1")], 9), 7);
        expect(asked()).toEqual([request("r1")]);
    });

    it("goes with its session, a read of it that is under way too", async () => {
        const api: Api = {
            ...holding([], [request("r1")], 9),
            sessionDelete: async () => undefined,
            sessionClose: async (id) => [id],
        };
        await followAsked(api, 7);
        await useStore.getState().close(api, 7, false);
        expect(asked()).toBeUndefined();
        const slow = slowly({ events: [request("r1")], upto: 9 });
        const reading = followAsked(slow.api, 7);
        await useStore.getState().deleteSession(api, 7);
        await slow.release();
        await reading;
        expect(asked()).toBeUndefined();
    });

    it("is forgotten and read anew with a new link, a read from before it too", async () => {
        let lagged: () => void = () => undefined;
        const { api, release, reads } = slowly(
            { events: [request("r1")], upto: 9 },
            { events: [request("r2")], upto: 20 },
        );
        const linked: Api = {
            ...api,
            onEventsLagged: async (heard) => {
                lagged = heard;
                return () => undefined;
            },
        };
        const disconnect = connect(linked);
        await new Promise((resolve) => setTimeout(resolve));
        useStore.setState({ asked: { 8: { events: [request("r0")], upto: 3 } } });
        const reading = followAsked(linked, 7);
        lagged();
        expect(useStore.getState().asked).toEqual({});
        await release();
        expect(asked()).toBeUndefined();
        expect(reads()).toBe(1);
        await release();
        await reading;
        expect(asked()).toEqual([request("r2")]);
        disconnect();
    });
});

describe("withEvent", () => {
    const delta = (value: string): AgentEvent => ({ type: "text_delta", text: value });

    it("grows a reply piece by piece and swaps in the whole reply", () => {
        let events = [text("earlier")];
        events = withEvent(events, delta("Rain "));
        events = withEvent(events, delta("falls."));
        expect(events).toEqual([text("earlier"), delta("Rain falls.")]);

        events = withEvent(events, text("Rain falls."));
        expect(events).toEqual([text("earlier"), text("Rain falls.")]);
    });

    it("drops unfinished pieces when the turn ends without the whole reply", () => {
        const done: AgentEvent = { type: "turn_done", is_error: true, result: null, cost_usd: 0 };
        expect(withEvent([delta("Rai")], done)).toEqual([done]);
        const exited: AgentEvent = { type: "exited", code: 1, stderr: "" };
        expect(withEvent([delta("Rai")], exited)).toEqual([exited]);
    });

    it("keeps the reply so far when something that is not part of it arrives meanwhile", () => {
        const renamed: AgentEvent = { type: "renamed", title: "Rain" };
        let events = withEvent([text("earlier"), delta("Rain ")], renamed);
        expect(events).toEqual([text("earlier"), renamed, delta("Rain ")]);
        // The reply goes on growing, and the whole of it still takes the pieces' place.
        events = withEvent(events, delta("falls."));
        expect(events).toEqual([text("earlier"), renamed, delta("Rain falls.")]);
        events = withEvent(events, text("Rain falls."));
        expect(events).toEqual([text("earlier"), renamed, text("Rain falls.")]);
    });

    it("keeps it for a mark, a sub-agent's word and a usage limit as well", () => {
        const others: AgentEvent[] = [
            { type: "marked", colour: "green", label: "done" },
            { type: "sub", parent: "t1", event: text("Looking.") },
            { type: "rate_limit", status: "allowed_warning", resets_at: null, raw: null },
        ];
        for (const other of others) {
            expect(withEvent([delta("Rain ")], other)).toEqual([other, delta("Rain ")]);
        }
    });
});

describe("heardWhileReading", () => {
    const delta = (value: string): AgentEvent => ({ type: "text_delta", text: value });
    const fresh = (): Reading => ({ missedEvent: false, streamed: "" });

    it("reads again only for events the core stores", () => {
        const unstored: AgentEvent[] = [
            delta("Rain"),
            { type: "queue", messages: [] },
            { type: "config_changed", kind: "rule" },
            { type: "deleted" },
        ];
        for (const event of unstored) {
            const reading = fresh();
            heardWhileReading(reading, event);
            expect(reading.missedEvent).toBe(false);
        }
        const reading = fresh();
        heardWhileReading(reading, { type: "renamed", title: "Rain" });
        expect(reading.missedEvent).toBe(true);
    });

    it("keeps the pieces of a reply until the whole reply is there to be read", () => {
        const reading = fresh();
        heardWhileReading(reading, delta("Rain "));
        heardWhileReading(reading, { type: "renamed", title: "Rain" });
        heardWhileReading(reading, delta("falls"));
        expect(reading.streamed).toBe("Rain falls");
        expect(withStreamed([text("first")], reading.streamed)).toEqual([
            text("first"),
            delta("Rain falls"),
        ]);

        heardWhileReading(reading, text("Rain falls."));
        expect(reading).toEqual({ missedEvent: true, streamed: "" });
        const history = [text("first"), text("Rain falls.")];
        expect(withStreamed(history, reading.streamed)).toBe(history);
    });
});

describe("connect", () => {
    it("forgets how far every history read went once events were dropped", async () => {
        let lagged: () => void = () => undefined;
        const api: Api = {
            ...createMockApi(),
            onEventsLagged: async (heard) => {
                lagged = heard;
                return () => undefined;
            },
        };
        useStore.setState({ events: { 5: [text("history")] }, historyUpto: { 5: 9 }, panes: [] });
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        lagged();
        expect(useStore.getState().events).toEqual({});
        expect(useStore.getState().historyUpto).toEqual({});
        disconnect();
    });

    it("keeps delivering events after an earlier connection is cleaned up", async () => {
        const api = createMockApi();
        const disconnectFirst = connect(api);
        const disconnectSecond = connect(api);
        disconnectFirst();
        await useStore.getState().open(api, 1);
        // Let the first connection's cleanup, which waits on a promise, run.
        await new Promise((resolve) => setTimeout(resolve, 0));

        const before = useStore.getState().events[1]?.length ?? 0;
        await api.sessionAllow(1, "sample-request");

        // The answer and the tool's result, each delivered once.
        expect(useStore.getState().events[1]).toHaveLength(before + 2);
        disconnectSecond();
    });
});

describe("how the phone app stands", () => {
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
    const stands = (said: string): PhoneStatus => ({
        shown: true,
        connection: "off",
        said,
        relays: [],
        relays_named: false,
        settings_file: "/data/settings.toml",
    });
    const told = (kind: string) => published(0, { type: "config_changed", kind } as AgentEvent);

    /** The sample, whose phone app stands as `status` answers, and what its events are told to. */
    const sample = (status: () => Promise<PhoneStatus>) => {
        const listeners = new Set<(event: SessionEvent) => void>();
        const api = {
            ...createMockApi(),
            phoneStatus: vi.fn(status),
            phonePairingEnd: vi.fn(async () => undefined),
            onSessionEvent: async (listener: (event: SessionEvent) => void) => {
                listeners.add(listener);
                return () => void listeners.delete(listener);
            },
        } satisfies Api;
        const tell = (event: SessionEvent) => {
            for (const listener of listeners) {
                listener(event);
            }
        };
        return { api, tell };
    };
    beforeEach(() => useStore.setState({ phone: null, windowOf: null, problem: null }));
    afterEach(() => useStore.setState({ phone: null, windowOf: null }));

    it("is read as the main window opens, and again at each change that can touch it", async () => {
        let said = "first";
        const { api, tell } = sample(async () => stands(said));
        const disconnect = connect(api);
        await settled();
        expect(useStore.getState().phone).toEqual(stands("first"));
        for (const kind of ["remote_access", "paired_devices", "settings"]) {
            said = kind;
            tell(told(kind));
            await settled();
            expect(useStore.getState().phone, kind).toEqual(stands(kind));
        }
        said = "schedule";
        tell(told("schedule"));
        await settled();
        expect(useStore.getState().phone).toEqual(stands("settings"));
        disconnect();
    });

    it("is read again once a setting was changed here, which tells of no change", async () => {
        const { api } = sample(async () => stands("changed"));
        await useStore.getState().changeSettings(api, { remote_phone: true });
        await settled();
        expect(api.phoneStatus).toHaveBeenCalledTimes(1);
        expect(useStore.getState().phone).toEqual(stands("changed"));
    });

    it("goes by the last read alone when an earlier one answers later", async () => {
        const answers: ((status: PhoneStatus) => void)[] = [];
        const { api, tell } = sample(() => new Promise((done) => answers.push(done)));
        const disconnect = connect(api);
        await settled();
        tell(told("remote_access"));
        const [first, second] = answers;
        second?.(stands("second"));
        first?.(stands("first"));
        await settled();
        expect(useStore.getState().phone).toEqual(stands("second"));
        disconnect();
    });

    it("says nothing of a read that failed, and keeps what was read", async () => {
        const { api, tell } = sample(async () => stands("first"));
        const disconnect = connect(api);
        await settled();
        api.phoneStatus.mockRejectedValueOnce("no answer");
        tell(told("remote_access"));
        await settled();
        expect(useStore.getState()).toMatchObject({ phone: stands("first"), problem: null });
        disconnect();
    });

    it("is never asked for in a window elsewhere, nor in a session's own window", async () => {
        const elsewhere = { ...createMockApi("?remote"), phoneStatus: vi.fn() } satisfies Api;
        const ends = vi.spyOn(elsewhere, "phonePairingEnd");
        const disconnect = connect(elsewhere);
        await settled();
        disconnect();
        expect(elsewhere.phoneStatus).not.toHaveBeenCalled();
        expect(ends).not.toHaveBeenCalled();
        expect(useStore.getState().phone).toBeNull();

        const { api, tell } = sample(async () => stands("shown"));
        const stop = connectWindow(api, 4);
        await settled();
        tell(told("remote_access"));
        await settled();
        stop();
        expect(api.phoneStatus).not.toHaveBeenCalled();
    });

    it("leaves no pairing open as the page loads: its dialog is gone", async () => {
        const { api } = sample(async () => stands("shown"));
        const disconnect = connect(api);
        await settled();
        disconnect();
        expect(api.phonePairingEnd.mock.calls).toEqual([[null]]);
    });
});

describe("the page loaded again", () => {
    const kept = new Map<string, string>();
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
    const shown = () => {
        const { panes, selectedSessionId } = useStore.getState();
        return { panes, selectedSessionId };
    };
    beforeEach(() => {
        kept.clear();
        vi.stubGlobal("sessionStorage", {
            getItem: (key: string) => kept.get(key) ?? null,
            setItem: (key: string, value: string) => void kept.set(key, value),
            removeItem: (key: string) => void kept.delete(key),
        });
        useStore.setState({ load: "loading" });
    });
    afterEach(() => vi.unstubAllGlobals());

    /** Keeps `panes` as a page about to load does, and opens the next page on the sample. */
    const loadedAgain = async (panes: number[], focused: number) => {
        useStore.setState({ panes, selectedSessionId: focused });
        keepOnScreen();
        useStore.setState({ panes: [], selectedSessionId: null });
        const disconnect = connect(createMockApi());
        await settled();
        disconnect();
    };

    it("opens the sessions that were on screen, their conversations read, once", async () => {
        await loadedAgain([4, 3], 3);
        expect(shown()).toEqual({ panes: [4, 3], selectedSessionId: 3 });
        expect(Object.keys(useStore.getState().events)).toEqual(["3", "4"]);
        expect(kept.size).toBe(0);
    });

    it("drops one that is gone, and says nothing of it", async () => {
        await loadedAgain([4, 987_654], 987_654);
        expect(shown()).toEqual({ panes: [4], selectedSessionId: 4 });
        expect(useStore.getState().events[987_654]).toBeUndefined();
        expect(useStore.getState().problem).toBeNull();
    });

    it("opens as it does the first time with rubbish kept, or storage refused", async () => {
        const opensPlainly = async () => {
            useStore.setState({ load: "loading" });
            const disconnect = connect(createMockApi());
            await settled();
            disconnect();
            expect(useStore.getState().load).toBe("ready");
            expect(shown()).toEqual({ panes: [], selectedSessionId: null });
            expect(useStore.getState().problem).toBeNull();
        };
        kept.set("swarmed.on-screen", "{rubbish");
        await opensPlainly();
        const refused = () => {
            throw new Error("refused");
        };
        vi.stubGlobal("sessionStorage", { getItem: refused, removeItem: refused });
        await opensPlainly();
    });

    it("opens the phone screens' tab that was chosen, and says none where none was", async () => {
        useStore.setState({ phoneTab: "tasks" });
        keepOnScreen();
        useStore.setState({ phoneTab: null });
        const disconnect = connect(createMockApi());
        await settled();
        disconnect();
        expect(useStore.getState().phoneTab).toBe("tasks");
        useStore.setState({ phoneTab: null });
        await loadedAgain([4], 4);
        expect(useStore.getState().phoneTab).toBeNull();
    });

    it("opens the focused session alone on the phone screens, and reads no other", async () => {
        useStore.getState().showOnePane(true);
        await loadedAgain([3, 5], 3);
        expect(shown()).toEqual({ panes: [3], selectedSessionId: 3 });
        expect(Object.keys(useStore.getState().events)).toEqual(["3"]);
        expect(findSession(useStore.getState().projects, 5)?.unread).toBe(true);
    });

    it("keeps nothing of a session's own window, whose address names its session", () => {
        useStore.setState({ panes: [4], selectedSessionId: 4, windowOf: 4 });
        keepOnScreen();
        expect(kept.size).toBe(0);
    });
});

describe("what is unsent while the link is down", () => {
    const QUESTIONS = [{ question: "Which one?", header: "", options: [], multi: false }];
    const given = typeOwn(QUESTIONS, unanswered(QUESTIONS), "this one");
    const request: AgentEvent = {
        type: "permission_request",
        request_id: "q1",
        tool_name: "AskUserQuestion",
        input: { questions: [{ question: "Which one?", header: "", options: [] }] },
        description: null,
    };
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
    const store = () => useStore.getState();
    beforeEach(() => useStore.setState({ halfAnswers: {}, queueEdits: {}, drafts: {} }));

    /** The window on the sample, session 4 asking a question, its link dropped and made again. */
    const linked = async () => {
        const mock = createMockApi();
        const said: { events: AgentEvent[] } = { events: [request] };
        let lagged: () => void = () => undefined;
        const api: Api = {
            ...mock,
            sessionEvents: async (id, ...rest) => {
                const history = await mock.sessionEvents(id, ...rest);
                return id === 4 ? { ...history, events: said.events } : history;
            },
            onEventsLagged: async (heard) => {
                lagged = heard;
                return () => undefined;
            },
        };
        const disconnect = connect(api);
        await settled();
        await store().open(api, 4);
        const linkedAgain = async () => {
            lagged();
            await settled();
        };
        return { mock, api, said, linkedAgain, disconnect };
    };

    it("keeps an answer half given whose question waits still", async () => {
        const { linkedAgain, disconnect } = await linked();
        store().holdAnswer(4, "q1", given);
        await linkedAgain();
        expect(store().events[4]).toEqual([request]);
        expect(store().halfAnswers).toEqual({ 4: { q1: given } });
        disconnect();
    });

    it("drops one answered elsewhere meanwhile, though its session is not on screen", async () => {
        const { api, said, linkedAgain, disconnect } = await linked();
        store().holdAnswer(4, "q1", given);
        await store().open(api, 3);
        said.events = [request, { type: "permission_answered", request_id: "q1", allowed: true }];
        await linkedAgain();
        expect(store().halfAnswers).toEqual({});
        disconnect();
    });

    it("drops the edit of a message sent meanwhile, and keeps one that waits", async () => {
        const { mock, linkedAgain, disconnect } = await linked();
        await mock.sessionEnqueue(4, "first");
        const queue = await mock.sessionEnqueue(4, "second");
        const [first, second] = queue.map((message) => message.id);
        const draft = { ...NO_DRAFT, text: "changed" };
        store().openQueueEdit(4, first ?? -1, draft);
        store().openQueueEdit(4, second ?? -1, draft);
        await mock.sessionQueueEdit(4, first ?? -1, "");
        await linkedAgain();
        expect(Object.keys(store().queueEdits[4] ?? {})).toEqual([String(second)]);
        disconnect();
    });

    it("drops all of a session closed meanwhile, which no tree lists any more", async () => {
        const { mock, linkedAgain, disconnect } = await linked();
        await store().open(mock, 3);
        store().editDraft(4, { text: "half a thought" });
        store().holdAnswer(4, "q1", given);
        store().editDraft(3, { text: "another" });
        await mock.sessionClose(4, false);
        await linkedAgain();
        expect(Object.keys(store().drafts)).toEqual(["3"]);
        expect(store().halfAnswers).toEqual({});
        disconnect();
    });
});

describe("what is read once, as a window elsewhere connects", () => {
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
    const store = () => useStore.getState();
    const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
    const NEVER_READ = {
        settings: null,
        customLayout: null,
        layoutRead: false,
        look: null,
        stylesheet: null,
        templates: [],
        version: null,
        problem: null,
    };
    beforeEach(() => useStore.setState(NEVER_READ));
    afterEach(() => useStore.setState({ ...NEVER_READ, link: LINK_UP }));

    /** The sample in a browser elsewhere, whose reads all fail while its link is down. */
    const elsewhere = (standing: LinkStanding) => {
        const mock = createMockApi("?remote");
        const { remote } = mock;
        if (remote === undefined) {
            throw new Error("the sample has no link");
        }
        const link = { standing };
        let changed: () => void = () => undefined;
        const linked =
            <Read>(read: () => Promise<Read>) =>
            async () => {
                if (!link.standing.up) {
                    throw new LinkError();
                }
                return await read();
            };
        const api = {
            ...mock,
            remote: {
                ...remote,
                standing: () => link.standing,
                onStanding: (listener: () => void) => {
                    changed = listener;
                    return () => undefined;
                },
            },
            overview: linked(mock.overview),
            settings: vi.fn(linked(mock.settings)),
            customLayout: vi.fn(linked(mock.customLayout)),
            stylesheet: vi.fn(linked(mock.stylesheet)),
            templates: vi.fn(linked(mock.templates)),
            version: vi.fn(linked(mock.version)),
        } satisfies Api;
        const stands = async (now: LinkStanding) => {
            link.standing = now;
            changed();
            await settled();
        };
        return { api, stands };
    };

    it("puts out of use each part of a kept look by its own, though another read fails", async () => {
        const kept: Look = {
            theme: "dark",
            palette: "plum",
            style: "plain",
            layout: "custom",
            text_scale: 120,
            custom_layout: { base: "senior" },
            stylesheet: "body{}",
        };
        useStore.setState({ look: kept, layoutRead: false });
        const { api } = elsewhere(LINK_UP);
        // The sample has one, so that its type knows of nothing else.
        api.customLayout.mockResolvedValue(null as unknown as CustomLayout);
        api.stylesheet.mockRejectedValue(new Error("no such table"));
        const disconnect = connect(api);
        await settled();
        await settled();
        expect(store()).toMatchObject({ look: kept, layoutRead: true, stylesheet: null });
        expect(appearanceOf(store())).toBe(store().settings);
        expect(customLayoutOf(store())).toBeNull();
        expect(stylesheetOf(store())).toBe("body{}");
        const sheet = await createMockApi("?remote").stylesheet();
        useStore.setState({ stylesheet: { ...sheet, applied: "" } });
        expect(store().look).toBeNull();
        expect(stylesheetOf(store())).toBe("");
        disconnect();
    });

    it("is read as the link comes, where the window opened without it", async () => {
        const { api, stands } = elsewhere(DOWN);
        const disconnect = connect(api);
        await settled();
        expect(store()).toMatchObject({ settings: null, version: null });
        await stands(LINK_UP);
        expect(store().link).toEqual(LINK_UP);
        expect(store().settings).toEqual(await api.settings());
        expect(store().customLayout).toEqual(await api.customLayout());
        expect(store().stylesheet).toEqual(await api.stylesheet());
        expect(store().templates).toEqual(await api.templates());
        expect(store().version).toBe(await api.version());
        disconnect();
    });

    it("is not read again by a window that has it, however often its link comes back", async () => {
        const { api, stands } = elsewhere(LINK_UP);
        const { settings, customLayout, stylesheet, templates, version } = api;
        const times = () =>
            [settings, customLayout, stylesheet, templates, version].map(
                (read) => read.mock.calls.length,
            );
        const disconnect = connect(api);
        await settled();
        expect(times()).toEqual([1, 1, 1, 1, 1]);
        await stands(DOWN);
        await stands(LINK_UP);
        expect(store().link).toEqual(LINK_UP);
        expect(times()).toEqual([1, 1, 1, 1, 1]);
        disconnect();
    });

    it("is read again where the link was lost in the middle of it, and only what is missing", async () => {
        const { api, stands } = elsewhere(LINK_UP);
        const failing = [api.stylesheet, api.templates];
        for (const read of failing) {
            read.mockRejectedValueOnce(new LinkError());
        }
        const disconnect = connect(api);
        await stands(DOWN);
        expect(store().settings).not.toBeNull();
        expect(store()).toMatchObject({ stylesheet: null, templates: [] });
        await stands(LINK_UP);
        expect(store().stylesheet).toEqual(await api.stylesheet());
        expect(store().templates).toEqual(await api.templates());
        expect(api.settings).toHaveBeenCalledTimes(1);
        expect(api.customLayout).toHaveBeenCalledTimes(1);
        expect(api.version).toHaveBeenCalledTimes(1);
        disconnect();
    });

    it("is read again at once where it fails only after the link is back", async () => {
        const { api, stands } = elsewhere(LINK_UP);
        let failed: (why: unknown) => void = () => undefined;
        api.stylesheet.mockImplementationOnce(
            () =>
                new Promise((_, fails) => {
                    failed = fails;
                }),
        );
        const disconnect = connect(api);
        await stands(DOWN);
        await stands(LINK_UP);
        expect(api.stylesheet).toHaveBeenCalledTimes(1);
        failed(new LinkError());
        await settled();
        expect(api.stylesheet).toHaveBeenCalledTimes(2);
        expect(store().stylesheet).not.toBeNull();
        expect(store().problem).toBeNull();
        disconnect();
    });

    it("counts as read by the answer after a change on the Mac", async () => {
        const { api, stands } = elsewhere(LINK_UP);
        let heard: (event: SessionEvent) => void = () => undefined;
        const listening = {
            ...api,
            onSessionEvent: (listener: (event: SessionEvent) => void) => {
                heard = listener;
                return Promise.resolve(() => undefined);
            },
        };
        api.templates.mockRejectedValueOnce(new LinkError());
        const disconnect = connect(listening);
        await settled();
        heard(published(0, { type: "config_changed", kind: "template" }));
        await settled();
        expect(store().templates).not.toEqual([]);
        await stands(DOWN);
        await stands(LINK_UP);
        expect(api.templates).toHaveBeenCalledTimes(2);
        disconnect();
    });
});

describe("reading the tree again", () => {
    /**
     * A mock whose reads of the tree wait to be answered, with a repository's tasks as they are
     * listed before and after its last open task not pinned is pinned, which puts it above
     * every task not pinned.
     */
    const withReadsHeld = async () => {
        const mock = createMockApi();
        const before = await mock.overview();
        const project = before.find((one) => !one.chats && one.tasks.length > 1);
        const open = project?.tasks.filter((task) => !(task.archived || task.done_at));
        const last = open?.filter((task) => !task.pinned).at(-1);
        await mock.taskPin(project?.name ?? "", last?.name ?? "", true);
        const after = await mock.overview();
        const answers: { answer: (tree: Project[]) => void; fail: (error: Error) => void }[] = [];
        const api: Api = {
            ...mock,
            overview: () =>
                new Promise((answer, fail) => {
                    answers.push({ answer, fail });
                }),
        };
        const order = (tree: Project[]) =>
            tree
                .find((one) => one.name === project?.name)
                ?.tasks.map((task) => `${task.name}${task.pinned ? " pinned" : ""}`);
        const shown = () => order(useStore.getState().projects);
        expect(order(after)).not.toEqual(order(before));
        return { api, before, after, answers, shown, order };
    };

    it("keeps a newer tree when an older read is answered after it (#407)", async () => {
        const { api, before, after, answers, shown, order } = await withReadsHeld();
        const older = useStore.getState().refresh(api);
        const newer = useStore.getState().refresh(api);
        answers[1]?.answer(after);
        await newer;
        answers[0]?.answer(before);
        await older;
        expect(shown()).toEqual(order(after));
    });

    it("takes each answer that is newer than the one shown", async () => {
        const { api, before, after, answers, shown, order } = await withReadsHeld();
        const older = useStore.getState().refresh(api);
        const newer = useStore.getState().refresh(api);
        answers[0]?.answer(before);
        await older;
        expect(shown()).toEqual(order(before));
        answers[1]?.answer(after);
        await newer;
        expect(shown()).toEqual(order(after));
    });

    it("leaves a newer tree for an older read that failed", async () => {
        const { api, after, answers, shown, order } = await withReadsHeld();
        const older = useStore.getState().refresh(api);
        const newer = useStore.getState().refresh(api);
        answers[1]?.answer(after);
        await newer;
        answers[0]?.fail(new Error("gone"));
        await older;
        expect(useStore.getState().load).toBe("ready");
        expect(shown()).toEqual(order(after));
    });
});

describe("a window that shows no tree yet", () => {
    const load = () => useStore.getState().load;
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
    beforeEach(() => useStore.setState({ load: "loading" }));

    /** The sample, whose agents are told by hand, in the order they were asked for. */
    const agentsHeld = (own: Partial<Api> = {}) => {
        const answers: { tell: (agents: AgentInfo[]) => void; fail: (error: Error) => void }[] = [];
        const agents = () =>
            new Promise<AgentInfo[]>((tell, fail) => void answers.push({ tell, fail }));
        return { api: { ...createMockApi(), agents, ...own }, answers };
    };

    it.each([
        ["the main window", connect],
        ["a session's own", (api: Api) => connectWindow(api, 3)],
    ])("stays on its splash until the agents are read: %s", async (window, connected) => {
        const { api, answers } = agentsHeld();
        const disconnect = connected(api);
        await settled();
        expect(load()).toBe("loading");
        const knownAsItOpens: boolean[] = [];
        const unwatch = useStore.subscribe((state, before) => {
            if (state.load === "ready" && before.load !== "ready") {
                knownAsItOpens.push(agentNow(window) !== undefined);
            }
        });
        for (const { tell } of answers) {
            tell([plainAgent(window, window, [], null)]);
        }
        await settled();
        unwatch();
        disconnect();
        expect(load()).toBe("ready");
        expect(knownAsItOpens).toEqual([true]);
    });

    it("opens where the agents cannot be read, and says nothing of it", async () => {
        const { api, answers } = agentsHeld();
        const opened = useStore.getState().refresh(api);
        answers[0]?.fail(new Error("no agents"));
        await opened;
        expect(load()).toBe("ready");
        expect(useStore.getState().projects).not.toEqual([]);
        expect(useStore.getState().problem).toBeNull();
    });

    it("says at once that the tree cannot be read, whatever the agents take", async () => {
        const { api } = agentsHeld({ overview: () => Promise.reject("the database is locked") });
        await useStore.getState().refresh(api);
        expect(load()).toEqual({ error: "the database is locked" });
    });

    it("waits for the agents as it opens alone, and never for a later tree", async () => {
        const { api, answers } = agentsHeld();
        const opened = useStore.getState().refresh(api);
        answers[0]?.tell([]);
        await opened;
        await useStore.getState().refresh(api);
        expect(answers).toHaveLength(1);
    });

    it("keeps the tree asked for last, where one before it waits longer for the agents", async () => {
        const [before, after] = [sampleProjects(), sampleProjects().slice(1)];
        const overview = vi.fn<Api["overview"]>();
        overview.mockResolvedValueOnce(before).mockResolvedValueOnce(after);
        const { api, answers } = agentsHeld({ overview });
        const older = useStore.getState().refresh(api);
        const newer = useStore.getState().refresh(api);
        // Both trees are told by now, and each waits for the agents it asked for.
        await settled();
        answers[1]?.tell([]);
        await newer;
        expect(useStore.getState().projects).toBe(after);
        answers[0]?.tell([]);
        await older;
        expect(useStore.getState().projects).toBe(after);
    });
});

describe("removing", () => {
    it("takes a repository out of the tree, and the open session with it", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        await api.projectRemove("bonsai-lint", false);
        await useStore.getState().refresh(api);
        const { projects, selectedSessionId } = useStore.getState();
        expect(projects.map((project) => project.name)).not.toContain("bonsai-lint");
        expect(selectedSessionId).toBeNull();
    });

    it("forgets a culled session's conversation, so a later session cannot show it", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        useStore.setState({ queues: { 4: [{ id: 1, text: "next" }] } });
        expect(useStore.getState().events[4]?.length).toBeGreaterThan(0);
        await useStore.getState().deleteSession(api, 4);
        const { events, queues } = useStore.getState();
        expect(events[4]).toBeUndefined();
        expect(queues[4]).toBeUndefined();
    });

    it("closes a session with those that work for it, in any task, and leaves them otherwise (#470)", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const shown = () =>
            [9, 10, 11, 12, 13].filter((id) => findSession(useStore.getState().projects, id));
        // The sample architect, 9, has 10 and 12 working for it, 11 under 10, and 13 elsewhere.
        const under = await api.sessionDescendants(9, false);
        expect(under.map((one) => [one.session.id, one.depth])).toEqual([
            [10, 1],
            [11, 2],
            [12, 1],
            [13, 1],
        ]);
        await useStore.getState().open(api, 11);
        await useStore.getState().close(api, 10, false);
        expect(shown()).toEqual([9, 11, 12, 13]);
        await useStore.getState().close(api, 9, true);
        expect(shown()).toEqual([]);
        // The one on screen went with them.
        expect(useStore.getState().selectedSessionId).toBeNull();
    });

    it("forgets what it kept of a removed task's sessions", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        const task = useStore
            .getState()
            .projects.flatMap((project) => project.tasks)
            .find((candidate) => candidate.sessions.some((session) => session.id === 4));
        expect(task).toBeDefined();
        useStore.getState().forgetTasks([task?.id ?? -1]);
        expect(useStore.getState().events[4]).toBeUndefined();
    });
});

describe("the session on screen going", () => {
    const homeOf = (id: number) => {
        const { projects } = useStore.getState();
        const session = findSession(projects, id);
        return session && findSessionHome(projects, session);
    };
    const centre = () => {
        const { selectedSessionId, draftProject } = useStore.getState();
        return { selectedSessionId, draftProject };
    };
    /** Session 4 on screen, after another repository was last chosen for a new task. */
    const onScreen = async (api: Api) => {
        await useStore.getState().refresh(api);
        useStore.setState({ draftProject: "fsum", subView: null });
        await useStore.getState().open(api, 4);
        const home = homeOf(4);
        expect(home?.project.name).not.toBe("fsum");
        return { project: home?.project.name ?? "", task: home?.task.name ?? "" };
    };

    it("opens the new task of its repository when it is closed", async () => {
        const api = createMockApi();
        const { project } = await onScreen(api);
        await useStore.getState().close(api, 4, false);
        expect(centre()).toEqual({ selectedSessionId: null, draftProject: project });
    });

    it("does the same when it is deleted", async () => {
        const api = createMockApi();
        const { project } = await onScreen(api);
        await useStore.getState().deleteSession(api, 4);
        expect(centre()).toEqual({ selectedSessionId: null, draftProject: project });
    });

    it("is left as soon as its task's removal starts, with its conversation still there", async () => {
        const api = createMockApi();
        const { project, task } = await onScreen(api);
        useStore.getState().leaveForRemoval({ project: "fsum", task: "anything" });
        expect(centre().selectedSessionId).toBe(4);

        useStore.getState().leaveForRemoval({ project, task });
        expect(centre()).toEqual({ selectedSessionId: null, draftProject: project });
        expect(useStore.getState().events[4]?.length).toBeGreaterThan(0);
    });

    it("goes to another repository when its own is being removed", async () => {
        const api = createMockApi();
        const { project } = await onScreen(api);
        useStore.getState().leaveForRemoval({ project, task: null });
        const { selectedSessionId, draftProject } = centre();
        expect(selectedSessionId).toBeNull();
        expect(draftProject).not.toBe(project);
        expect(useStore.getState().projects.map((each) => each.name)).toContain(draftProject);
    });

    it("never stays on screen with its conversation forgotten", async () => {
        const api = createMockApi();
        const { project } = await onScreen(api);
        const taskId = homeOf(4)?.task.id ?? -1;
        useStore.getState().forgetTasks([taskId]);
        expect(centre()).toEqual({ selectedSessionId: null, draftProject: project });
    });

    it("is left when the tree is read again without it", async () => {
        const api = createMockApi();
        const { project, task } = await onScreen(api);
        await api.taskRemove(project, task, true);
        await useStore.getState().refresh(api);
        expect(centre()).toEqual({ selectedSessionId: null, draftProject: project });
    });

    it("is left when another window or an agent closes or deletes it", async () => {
        const base = createMockApi();
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...base,
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        const { project } = await onScreen(api);
        await base.sessionClose(4, false);
        heard(published(4, { type: "closed" }));
        expect(centre()).toEqual({ selectedSessionId: null, draftProject: project });

        useStore.setState({ draftProject: "fsum" });
        await useStore.getState().open(api, 3);
        const other = homeOf(3)?.project.name;
        await base.sessionDelete(3);
        heard(published(3, { type: "deleted" }));
        expect(centre()).toEqual({ selectedSessionId: null, draftProject: other });
        disconnect();
    });
});

describe("a session in a pane going", () => {
    const homeOf = (id: number) => {
        const { projects } = useStore.getState();
        const session = findSession(projects, id);
        return session && findSessionHome(projects, session);
    };
    const centre = () => {
        const { panes, selectedSessionId, draftProject } = useStore.getState();
        return { panes, selectedSessionId, draftProject };
    };
    /** Sessions 3 and 4 side by side, of two repositories, with 4 focused. */
    const split = async (api: Api) => {
        await useStore.getState().refresh(api);
        useStore.setState({ draftProject: "fsum" });
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        expect(centre()).toEqual({ panes: [3, 4], selectedSessionId: 4, draftProject: "fsum" });
        const home = homeOf(4);
        expect(home?.project.name).not.toBe(homeOf(3)?.project.name);
        return { project: home?.project.name ?? "", task: home?.task.name ?? "" };
    };
    /** The centre with session 3 alone left on screen, focused: nothing else moved. */
    const threeLeft = { panes: [3], selectedSessionId: 3, draftProject: "fsum" };

    it("takes its pane out when it is closed, and focuses the other", async () => {
        const api = createMockApi();
        await split(api);
        await useStore.getState().close(api, 4, false);
        expect(centre()).toEqual(threeLeft);
    });

    it("keeps the focus where it is when the pane closed did not have it", async () => {
        const api = createMockApi();
        await split(api);
        await useStore.getState().close(api, 3, false);
        expect(centre()).toEqual({ panes: [4], selectedSessionId: 4, draftProject: "fsum" });
    });

    it("does the same when it is deleted", async () => {
        const api = createMockApi();
        await split(api);
        await useStore.getState().deleteSession(api, 4);
        expect(centre()).toEqual(threeLeft);
    });

    it("is taken out as soon as its task's removal starts, with its conversation still there", async () => {
        const api = createMockApi();
        const { project, task } = await split(api);
        useStore.getState().leaveForRemoval({ project, task });
        expect(centre()).toEqual(threeLeft);
        expect(useStore.getState().events[4]?.length).toBeGreaterThan(0);
    });

    it("is taken out when its repository is being removed, the other staying", async () => {
        const api = createMockApi();
        const { project } = await split(api);
        useStore.getState().leaveForRemoval({ project, task: null });
        expect(centre()).toEqual(threeLeft);
    });

    it("never stays in a pane with its conversation forgotten", async () => {
        const api = createMockApi();
        await split(api);
        useStore.getState().forgetTasks([homeOf(4)?.task.id ?? -1]);
        expect(centre()).toEqual(threeLeft);
    });

    it("is taken out when the tree is read again without it", async () => {
        const api = createMockApi();
        const { project, task } = await split(api);
        await api.taskRemove(project, task, true);
        await useStore.getState().refresh(api);
        expect(centre()).toEqual(threeLeft);
    });

    it("is taken out when another window or an agent closes or deletes it", async () => {
        const base = createMockApi();
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...base,
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await split(api);
        await base.sessionClose(4, false);
        heard(published(4, { type: "closed" }));
        expect(centre()).toEqual(threeLeft);

        // Session 8 beside 3, focused; 3 goes, and 8 stays focused.
        await useStore.getState().openBeside(api, 8);
        await base.sessionDelete(3);
        heard(published(3, { type: "deleted" }));
        expect(centre()).toEqual({ panes: [8], selectedSessionId: 8, draftProject: "fsum" });
        disconnect();
    });

    it("leaves for the new task of the focused one's repository once every pane is gone", async () => {
        const api = createMockApi();
        const { project } = await split(api);
        useStore.getState().forgetTasks([homeOf(3)?.task.id ?? -1, homeOf(4)?.task.id ?? -1]);
        expect(centre()).toEqual({ panes: [], selectedSessionId: null, draftProject: project });
    });

    it("takes its sub-agent away, and leaves the other pane's", async () => {
        const api = createMockApi();
        await split(api);
        await useStore.getState().openSub(api, 4, "agent-1");
        await useStore.getState().close(api, 3, false);
        expect(useStore.getState().subView).toEqual({ sessionId: 4, id: "agent-1" });
        await useStore.getState().openBeside(api, 8);
        await useStore.getState().close(api, 4, false);
        expect(useStore.getState().subView).toBeNull();
    });

    it("forgets its terminal and a rename asked for it", async () => {
        const api = createMockApi();
        await split(api);
        useStore.getState().toggleTerminal(3);
        useStore.getState().toggleTerminal(4);
        useStore.getState().askToRename(4);
        await useStore.getState().close(api, 4, false);
        expect(useStore.getState().terminalsOpen).toEqual([3]);
        expect(useStore.getState().renameAsked).toBeNull();
        await useStore.getState().deleteSession(api, 3);
        expect(useStore.getState().terminalsOpen).toEqual([]);
    });
});

describe("split view", () => {
    const view = () => {
        const { panes, selectedSessionId } = useStore.getState();
        return { panes, focused: selectedSessionId };
    };
    const unread = (id: number) => findSession(useStore.getState().projects, id)?.unread;
    /** Marks session `id` unread again, as an answer of its agent would. */
    const answered = (id: number) => {
        const session = findSession(useStore.getState().projects, id);
        if (!session) {
            throw new Error(`the sample has session ${id}`);
        }
        useStore.setState((state) => ({
            projects: withSession(state.projects, { ...session, unread: true }),
        }));
    };

    it("focuses a session already in a pane, and puts any other in the focused one's place", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        await useStore.getState().open(api, 3);
        expect(view()).toEqual({ panes: [3, 4], focused: 3 });
        await useStore.getState().open(api, 8);
        expect(view()).toEqual({ panes: [8, 4], focused: 8 });
    });

    it("opens beside the focused pane, and in its place once four are on screen", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        // With nothing on screen, beside is a plain open.
        await useStore.getState().openBeside(api, 3);
        expect(view()).toEqual({ panes: [3], focused: 3 });
        await useStore.getState().openBeside(api, 4);
        useStore.getState().focusPane(3);
        await useStore.getState().openBeside(api, 8);
        expect(view()).toEqual({ panes: [3, 8, 4], focused: 8 });
        await useStore.getState().openBeside(api, 1);
        expect(view()).toEqual({ panes: [3, 8, 1, 4], focused: 1 });
        await useStore.getState().openBeside(api, 2);
        expect(view()).toEqual({ panes: [3, 8, 2, 4], focused: 2 });
        expect(useStore.getState().events[2]?.length).toBeGreaterThan(0);
    });

    it("marks read what it opens, plainly or beside", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        expect(unread(5)).toBe(true);
        await useStore.getState().openBeside(api, 5);
        expect(unread(5)).toBe(false);
        useStore.getState().focusPane(3);
        answered(5);
        // Focusing a pane opens nothing; opening it does.
        useStore.getState().focusPane(5);
        expect(unread(5)).toBe(true);
        await useStore.getState().open(api, 5);
        expect(unread(5)).toBe(false);
    });

    it("clears the panes for whatever takes the centre from the sessions", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const takers: (() => void)[] = [
            () => useStore.getState().startNew("storefront"),
            () =>
                useStore.getState().startFromIssue(
                    "storefront",
                    {
                        number: 7,
                        key: null,
                        title: "Broken",
                        url: "https://github.com/acme/storefront/issues/7",
                    },
                    { kind: "github" },
                ),
            () =>
                useStore.getState().startFromPull("storefront", {
                    number: 9,
                    title: "Fix",
                    head: "fix",
                    fork: false,
                    prompt: "Look at #9",
                }),
            () => useStore.getState().startChatWith("Hello"),
            () => useStore.getState().showReviews("storefront"),
        ];
        for (const take of takers) {
            await useStore.getState().open(api, 3);
            await useStore.getState().openBeside(api, 4);
            take();
            expect(view()).toEqual({ panes: [], focused: null });
        }
        // Back from the pull requests, the session focused before is opened again, alone.
        await useStore.getState().reviewBack(api);
        expect(view()).toEqual({ panes: [4], focused: 4 });
    });

    it("turns over, keeping the focused pane alone or putting the next beside it", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().toggleSplit(api, null);
        expect(view()).toEqual({ panes: [3], focused: 3 });
        await useStore.getState().toggleSplit(api, 4);
        expect(view()).toEqual({ panes: [3, 4], focused: 3 });
        expect(useStore.getState().events[4]?.length).toBeGreaterThan(0);
        useStore.getState().focusPane(4);
        await useStore.getState().toggleSplit(api, 8);
        expect(view()).toEqual({ panes: [4], focused: 4 });
    });

    it("steps the focus round the panes, and takes one out of the split", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        await useStore.getState().openBeside(api, 8);
        useStore.getState().stepPane(1);
        expect(view().focused).toBe(3);
        useStore.getState().stepPane(-1);
        expect(view().focused).toBe(8);
        useStore.getState().takeOutOfSplit(8);
        expect(view()).toEqual({ panes: [3, 4], focused: 4 });
        useStore.getState().takeOutOfSplit(3);
        expect(view()).toEqual({ panes: [4], focused: 4 });
        // The last pane has no split to leave.
        useStore.getState().takeOutOfSplit(4);
        expect(view()).toEqual({ panes: [4], focused: 4 });
        expect(findSession(useStore.getState().projects, 3)).toBeDefined();
    });

    it("keeps the arrangement while nothing is split", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        useStore.getState().nextArrangement();
        expect(useStore.getState().arrangement).toBe("columns");
        useStore.getState().startNew();
        useStore.getState().nextArrangement();
        expect(useStore.getState().arrangement).toBe("columns");
        // Split, it moves on from the arrangement kept.
        await useStore.getState().open(api, 3);
        await useStore.getState().toggleSplit(api, 4);
        expect(useStore.getState().panes).toEqual([3, 4]);
        useStore.getState().nextArrangement();
        expect(useStore.getState().arrangement).toBe("rows");
    });

    it("arranges the panes as chosen, and cycles past the grid with two", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        useStore.getState().nextArrangement();
        expect(useStore.getState().arrangement).toBe("rows");
        useStore.getState().nextArrangement();
        expect(useStore.getState().arrangement).toBe("columns");
        useStore.getState().arrange("grid");
        expect(useStore.getState().arrangement).toBe("grid");
    });

    it("keeps each pane's terminal its own", () => {
        useStore.getState().toggleTerminal(3);
        useStore.getState().runInTerminal(4, "ls");
        expect(useStore.getState().terminalsOpen).toEqual([3, 4]);
        useStore.getState().quoteReply(3, "words");
        expect(useStore.getState().terminalsOpen).toEqual([4]);
        useStore.getState().toggleTerminal(4);
        expect(useStore.getState().terminalsOpen).toEqual([]);
        useStore.setState({ quoteWaiting: null, terminalCommand: null });
    });

    it("shows or hides the split view's status lines while split, and the one pane's otherwise", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ statusOpen: true, statusInSplit: false });
        const flags = () => {
            const { statusOpen, statusInSplit } = useStore.getState();
            return { statusOpen, statusInSplit };
        };
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        // What ⌘⇧S does.
        useStore.getState().toggleStatus();
        expect(flags()).toEqual({ statusOpen: true, statusInSplit: true });
        useStore.getState().toggleStatus();
        expect(flags()).toEqual({ statusOpen: true, statusInSplit: false });
        useStore.getState().takeOutOfSplit(4);
        useStore.getState().toggleStatus();
        expect(flags()).toEqual({ statusOpen: false, statusInSplit: false });
    });

    it("asks the one session named to rename itself", () => {
        useStore.getState().askToRename(3);
        const first = useStore.getState().renameAsked;
        expect(first?.sessionId).toBe(3);
        useStore.getState().askToRename(3);
        expect(useStore.getState().renameAsked?.count).toBeGreaterThan(first?.count ?? 0);
    });
});

describe("a title being typed", () => {
    const store = () => useStore.getState();
    const typing = { typed: "Fix the login", was: "Fix it" };
    /** The sample's API, whose rename is answered by `answer`. */
    const renaming = (answer: () => Promise<Session>): Api => ({
        ...createMockApi(),
        sessionRename: answer,
    });
    beforeEach(async () => {
        useStore.setState({ titleDrafts: {}, problem: null });
        await store().refresh(createMockApi());
    });

    it("is kept until it is over, and goes with its session, however that goes", async () => {
        store().editTitle(3, typing);
        store().editTitle(4, typing);
        expect(store().titleDrafts).toEqual({ 3: typing, 4: typing });
        store().editTitle(3, null);
        expect(store().titleDrafts).toEqual({ 4: typing });
        // Read again, it stays; closed here, or gone from the tree meanwhile, it does not.
        await store().refresh(createMockApi());
        expect(store().titleDrafts).toEqual({ 4: typing });
        await store().close(createMockApi(), 4, false);
        expect(store().titleDrafts).toEqual({});
        store().editTitle(3, typing);
        await store().refresh({ ...createMockApi(), overview: async () => [] });
        expect(store().titleDrafts).toEqual({});
    });

    it("comes back where it could not be saved, with what went wrong said", async () => {
        const was = findSession(store().projects, 3)?.title;
        const api = renaming(() => Promise.reject(new Error("no answer")));
        await store().rename(api, 3, "Fix the login");
        expect(store().titleDrafts).toEqual({ 3: { typed: "Fix the login", was, unsaved: true } });
        expect(store().problem).toContain("no answer");
        // Saved, nothing is left of it.
        store().editTitle(3, null);
        await store().rename(
            renaming(async () => ({}) as Session),
            3,
            "Fix the login",
        );
        expect(store().titleDrafts).toEqual({});
    });

    describe.each([
        ["whose save lost its answer", new AnswerLost()],
        ["whose save the Mac got, and may have refused", new AnswerGone()],
    ])("%s", (_, error) => {
        const lost = renaming(() => Promise.reject(error));
        /** The Mac's tree, with session 3 called `title`. */
        const called = (title: string): Api => ({
            ...createMockApi(),
            overview: async () =>
                withSession(sampleProjects(), { ...(sessionOf(3) as Session), title }),
        });
        const sessionOf = (id: number) => findSession(sampleProjects(), id);
        const waitsForTitle = () => unsentPlaces(store()).some(({ kind }) => kind === "title");

        it("goes once the session is called that, by the tree or by an event", async () => {
            await store().rename(lost, 3, "Fix the login");
            await store().refresh(called("Fix the login"));
            expect(store().titleDrafts).toEqual({});
            expect(waitsForTitle()).toBe(false);
            await store().rename(lost, 3, "Fix the logout");
            expect(waitsForTitle()).toBe(true);
            store().apply(published(3, { type: "renamed", title: "Fix the logout" }));
            expect(store().titleDrafts).toEqual({});
        });

        it("stays where it was not saved, or the session is called otherwise meanwhile", async () => {
            await store().rename(lost, 3, "Fix the login");
            for (const title of [sessionOf(3)?.title ?? "", "Something else"]) {
                await store().refresh(called(title));
                expect(store().titleDrafts[3]?.typed).toBe("Fix the login");
            }
        });

        it("is not taken from a field that has it, nor what is typed and happens to match", async () => {
            await store().rename(lost, 3, "Fix the login");
            store().askToTidy({ open: 3 });
            await store().refresh(called("Fix the login"));
            expect(store().titleDrafts[3]?.typed).toBe("Fix the login");
            store().askToTidy(null);
            store().editTitle(3, typing);
            await store().refresh(called("Fix the login"));
            expect(store().titleDrafts).toEqual({ 3: typing });
        });
    });

    it("takes the place of nothing typed since, and never waits for a session that went", async () => {
        const later = { typed: "Something else", was: "Fix it" };
        await store().rename(
            renaming(() => {
                store().editTitle(3, later);
                return Promise.reject(new Error("no answer"));
            }),
            3,
            "Fix the login",
        );
        expect(store().titleDrafts).toEqual({ 3: later });
        useStore.setState({ titleDrafts: {} });
        await store().rename(
            renaming(() => Promise.reject(new Error("no such session"))),
            9999,
            "Fix the login",
        );
        expect(store().titleDrafts).toEqual({});
    });
});

describe("New on the phone screens", () => {
    const store = () => useStore.getState();
    const words = (text: string) => ({ ...NO_DRAFT, text });
    /** A repository of the sample with a task that has a session, and another repository. */
    const [home, other] = sampleProjects().filter(
        ({ chats, group, tasks }) => !(chats || group) && tasks.some((task) => task.sessions[0]),
    );
    const task = home?.tasks.find(({ sessions }) => sessions.length > 0);
    if (!(home && other && task)) {
        throw new Error("the sample has no two repositories with a session");
    }
    const shop = { home: home.name };
    const inTask = { home: home.name, task: task.id };
    beforeEach(async () => {
        const { projects: _none, ...empty } = useStore.getInitialState();
        useStore.setState(empty);
        await store().refresh(createMockApi());
    });

    it("comes up for a place in front of whatever was open", async () => {
        await store().open(createMockApi(), task.sessions[0]?.id ?? 0);
        store().showPhoneNew(inTask);
        expect(store()).toMatchObject({
            phoneTab: "new",
            phoneNew: inTask,
            panes: [],
            selectedSessionId: null,
        });
        store().showPhoneNew({ home: "gone" });
        expect(store().phoneNew).toEqual({ home: CHATS });
    });

    it("takes the words along from place to place, over what was typed there before", () => {
        store().editNewTaskDraft(home.name, words("older"));
        store().editNewWords({ home: CHATS }, words("just typed"));
        store().showPhoneNew(shop);
        expect(store().newTaskDrafts).toEqual({ [home.name]: words("just typed\n\nolder") });
        store().showPhoneNew(inTask);
        expect(store().newTaskDrafts).toEqual({});
        expect(store().newSessionDrafts).toEqual({ [task.id]: words("just typed\n\nolder") });
        store().showPhoneNew({ home: other.name });
        expect(store().newSessionDrafts).toEqual({});
        expect(store().newTaskDrafts).toEqual({ [other.name]: words("just typed\n\nolder") });
    });

    it("comes up without them where they are to stay, for what comes from elsewhere", () => {
        store().editNewWords({ home: CHATS }, words("just typed"));
        store().chooseNew({ home: CHATS }, { role: "reviewer" });
        store().showPhoneNew(shop, "stay");
        expect(store()).toMatchObject({ phoneTab: "new", phoneNew: shop });
        expect(store().newTaskDrafts).toEqual({ [CHATS]: words("just typed") });
        expect(store().newChoices).toEqual({ [CHATS]: { ...NO_CHOICES, role: "reviewer" } });
    });

    it("leaves the words of a start under way where they are", () => {
        store().showPhoneNew(shop);
        store().editNewWords(shop, words("being started"));
        store().chooseNew(shop, { role: "reviewer" });
        store().noteCreating(home.name, "");
        store().showPhoneNew({ home: other.name });
        expect(store().newTaskDrafts).toEqual({ [home.name]: words("being started") });
        expect(store().newChoices).toEqual({ [home.name]: { ...NO_CHOICES, role: "reviewer" } });
    });

    it("keeps words and choices while another tab or a conversation shows", async () => {
        store().showPhoneNew(shop);
        store().editNewWords(shop, words("half"));
        store().chooseNew(shop, { model: "opus" });
        store().showPhoneTab("tasks");
        await store().open(createMockApi(), task.sessions[0]?.id ?? 0);
        await store().refresh(createMockApi());
        expect(store().phoneNew).toEqual(shop);
        expect(store().newTaskDrafts).toEqual({ [home.name]: words("half") });
        expect(store().newChoices).toEqual({ [home.name]: { ...NO_CHOICES, model: "opus" } });
    });

    it("forgets what was typed and chosen for a session in a task that is gone", async () => {
        store().showPhoneNew(inTask);
        store().editNewWords(inTask, words("half"));
        store().chooseNew(inTask, { model: "opus" });
        const projects = sampleProjects().map((project) => ({
            ...project,
            tasks: project.tasks.filter(({ id }) => id !== task.id),
        }));
        await store().refresh({ ...createMockApi(), overview: async () => projects });
        expect(store().newSessionDrafts).toEqual({});
        expect(store().newChoices).toEqual({});
    });
});

describe("one session at a time, as on the phone screens", () => {
    const view = () => {
        const { panes, selectedSessionId } = useStore.getState();
        return { panes, focused: selectedSessionId };
    };
    const unread = (id: number) => findSession(useStore.getState().projects, id)?.unread;

    it("leaves the focused one of several, and nothing where nothing was open", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.getState().showOnePane(true);
        expect(view()).toEqual({ panes: [], focused: null });
        useStore.getState().showOnePane(false);
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        useStore.getState().showOnePane(true);
        expect(view()).toEqual({ panes: [4], focused: 4 });
    });

    it("puts none beside it, whoever asks, so that nothing unseen counts as read", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.getState().showOnePane(true);
        await useStore.getState().open(api, 3);
        expect(unread(5)).toBe(true);
        await useStore.getState().placeBeside(api, 3, 5);
        expect(view()).toEqual({ panes: [3], focused: 3 });
        expect(unread(5)).toBe(true);
        // What the user opens beside takes its place.
        await useStore.getState().openBeside(api, 8);
        expect(view()).toEqual({ panes: [8], focused: 8 });
    });

    it("lets others stand beside it again in the full window", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.getState().showOnePane(true);
        await useStore.getState().open(api, 3);
        useStore.getState().showOnePane(false);
        expect(view()).toEqual({ panes: [3], focused: 3 });
        await useStore.getState().openBeside(api, 4);
        expect(view()).toEqual({ panes: [3, 4], focused: 4 });
    });

    it("keeps the choice of the full window in the browser", () => {
        const setItem = vi.fn();
        vi.stubGlobal("localStorage", { getItem: () => null, setItem });
        useStore.getState().showFullWindow(true);
        expect(useStore.getState().fullWindow).toBe(true);
        expect(setItem).toHaveBeenCalledWith("swarmed.full-window", "true");
        useStore.getState().showFullWindow(false);
        expect(useStore.getState().fullWindow).toBe(false);
        vi.unstubAllGlobals();
    });
});

describe("a session shown beside its caller", () => {
    const view = () => {
        const { panes, selectedSessionId } = useStore.getState();
        return { panes, focused: selectedSessionId };
    };

    it("goes after the caller's pane and leaves the focus where it is", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        await useStore.getState().placeBeside(api, 3, 8);
        expect(view()).toEqual({ panes: [3, 8, 4], focused: 4 });
        expect(useStore.getState().events[8]?.length).toBeGreaterThan(0);
    });

    it("is not marked read while the window is not looked at, as the user did not open it", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        expect(findSession(useStore.getState().projects, 5)?.unread).toBe(true);
        await useStore.getState().placeBeside(api, 3, 5);
        expect(view()).toEqual({ panes: [3, 5], focused: 3 });
        // Its history is read for its pane all the same.
        expect(useStore.getState().events[5]?.length).toBeGreaterThan(0);
        // No window here is looked at (`readIfSeen`): it stays unread.
        expect(findSession(useStore.getState().projects, 5)?.unread).toBe(true);
        // Opened by the user, it is read.
        await useStore.getState().open(api, 5);
        expect(findSession(useStore.getState().projects, 5)?.unread).toBe(false);
    });

    it("is not placed when the caller is in no pane, there is no room, or it is not in the tree", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().placeBeside(api, 1, 8);
        expect(view()).toEqual({ panes: [3], focused: 3 });
        await useStore.getState().placeBeside(api, 3, 999);
        expect(view()).toEqual({ panes: [3], focused: 3 });
        for (const id of [4, 8, 1]) {
            await useStore.getState().openBeside(api, id);
        }
        const full = useStore.getState().panes;
        await useStore.getState().placeBeside(api, 3, 2);
        expect(useStore.getState().panes).toBe(full);
    });

    it("is placed on the agent's word, which enters no transcript", async () => {
        const base = createMockApi();
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...base,
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        heard(published(3, { type: "beside", session_id: 8 }));
        await expect.poll(() => useStore.getState().panes).toEqual([3, 8]);
        expect(view().focused).toBe(3);
        await expect.poll(() => useStore.getState().events[8]?.length ?? 0).toBeGreaterThan(0);
        const said = Object.values(useStore.getState().events).flat();
        expect(said.some((event) => event.type === "beside")).toBe(false);
        disconnect();
    });

    it("reads the tree first, for a session started after it was last read", async () => {
        const base = createMockApi();
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...base,
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        const setup = { agent: null, model: null, supervision: "ask" as const, effort: null };
        const started = await base.sessionNew("storefront", "invoice-export", setup);
        expect(findSession(useStore.getState().projects, started.id)).toBeUndefined();
        heard(published(3, { type: "beside", session_id: started.id }));
        await expect.poll(() => useStore.getState().panes).toEqual([3, started.id]);
        expect(view().focused).toBe(3);
        disconnect();
    });
});

describe("a session's queue", () => {
    const waiting = [{ id: 1, text: "/code-review #411" }];
    const answered = () => {
        let answer: (messages: typeof waiting) => void = () => undefined;
        const promise = new Promise<typeof waiting>((resolve) => {
            answer = resolve;
        });
        return { promise, answer };
    };

    beforeEach(() => {
        useStore.setState({ queues: {}, queuesHeard: {} });
    });

    it("takes what the core answers it holds", async () => {
        const read = answered();
        const taking = useStore.getState().queueAnswer(7, read.promise);
        read.answer(waiting);
        await taking;
        expect(useStore.getState().queues[7]).toEqual(waiting);
    });

    it("keeps a change heard before the answer came, which is as new or newer", async () => {
        // Read as the session opens, while its task's setup sends the prompt that waited.
        const read = answered();
        const taking = useStore.getState().queueAnswer(7, read.promise);
        useStore.getState().apply(published(7, { type: "queue", messages: [] }));
        read.answer(waiting);
        await taking;
        expect(useStore.getState().queues[7]).toEqual([]);
    });

    it("is weighed against changes of its own session only", async () => {
        const read = answered();
        const taking = useStore.getState().queueAnswer(7, read.promise);
        useStore.getState().apply(published(8, { type: "queue", messages: [] }));
        read.answer(waiting);
        await taking;
        expect(useStore.getState().queues[7]).toEqual(waiting);
    });
});

describe("unsent messages", () => {
    const drafts = () => useStore.getState().drafts;
    beforeEach(() => useStore.setState({ drafts: {}, newTaskDrafts: {}, recalls: {} }));

    it("are kept per session, and opening another session changes none", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        useStore.getState().editDraft(4, { text: "half a thought" });
        useStore.getState().editDraft(4, { files: ["/tmp/shot.png"] });
        await useStore.getState().open(api, 3);
        useStore.getState().editDraft(3, { text: "another" });
        useStore.getState().startNew();
        await useStore.getState().open(api, 4);
        expect(drafts()).toEqual({
            4: { text: "half a thought", files: ["/tmp/shot.png"], images: [] },
            3: { text: "another", files: [], images: [] },
        });
    });

    it("go back into their own session when a send fails, unless it was written to since", () => {
        useStore.getState().editDraft(4, { text: "send me", files: ["/a"] });
        const unsent = drafts()[4] ?? NO_DRAFT;
        // Sending empties the box; the user moves on to session 3 while it fails.
        useStore.getState().editDraft(4, { text: "", files: [] });
        useStore.setState({ selectedSessionId: 3 });
        useStore.getState().putDraftBack(4, unsent);
        expect(drafts()).toEqual({ 4: { text: "send me", files: ["/a"], images: [] } });

        useStore.getState().editDraft(4, { text: "something new", files: [] });
        useStore.getState().putDraftBack(4, unsent);
        expect(drafts()[4]).toEqual({ text: "something new", files: [], images: [] });
    });

    it("go with a session that is deleted or closed, and with a removed task's sessions", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        for (const id of [3, 4, 5]) {
            useStore.getState().editDraft(id, { text: `draft ${id}` });
        }
        await useStore.getState().deleteSession(api, 4);
        expect(Object.keys(drafts())).toEqual(["3", "5"]);
        await useStore.getState().close(api, 5, false);
        expect(Object.keys(drafts())).toEqual(["3"]);
        const { projects } = useStore.getState();
        const session = findSession(projects, 3);
        const taskId = (session && findSessionHome(projects, session)?.task.id) ?? -1;
        useStore.getState().forgetTasks([taskId]);
        expect(drafts()).toEqual({});
    });

    it("keep what was typed before ↑ while another session is open, and go with the session", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const typed = { text: "half a thought", files: [], images: [] };
        const sent = { text: "sent before", files: [], images: [] };
        const browsing = { sent: [sent], at: 0, draft: typed, shown: sent };
        useStore.getState().noteRecall(4, browsing);
        useStore.getState().editDraft(4, sent);
        await useStore.getState().open(api, 3);
        await useStore.getState().open(api, 4);
        expect(useStore.getState().recalls).toEqual({ 4: browsing });

        useStore.getState().noteRecall(5, browsing);
        useStore.getState().noteRecall(5, null);
        expect(Object.keys(useStore.getState().recalls)).toEqual(["4"]);
        await useStore.getState().deleteSession(api, 4);
        expect(useStore.getState().recalls).toEqual({});
        useStore.getState().noteRecall(5, browsing);
        await useStore.getState().close(api, 5, false);
        expect(useStore.getState().recalls).toEqual({});
    });

    it("fold who works for a session until unfolded, and forget that with the session", async () => {
        const api = createMockApi();
        useStore.setState({ workersShown: [] });
        await useStore.getState().refresh(api);
        // Every session starts folded: one line that counts them.
        expect(useStore.getState().workersShown).toEqual([]);
        useStore.getState().toggleWorkersShown(4);
        useStore.getState().toggleWorkersShown(5);
        await useStore.getState().open(api, 3);
        expect(useStore.getState().workersShown).toEqual([4, 5]);
        useStore.getState().toggleWorkersShown(5);
        expect(useStore.getState().workersShown).toEqual([4]);
        useStore.getState().toggleWorkersShown(5);
        await useStore.getState().deleteSession(api, 4);
        expect(useStore.getState().workersShown).toEqual([5]);
        await useStore.getState().close(api, 5, false);
        expect(useStore.getState().workersShown).toEqual([]);
    });

    it("keep the turn each session's Changes tab shows, and forget it with the session", async () => {
        const api = createMockApi();
        useStore.setState({ turnShown: {} });
        await useStore.getState().refresh(api);
        const { showTurn } = useStore.getState();
        showTurn(4, 2);
        showTurn(5, 0);
        showTurn(7, 1);
        expect(useStore.getState().turnShown).toEqual({ 4: 2, 5: 0, 7: 1 });
        // The whole task again: nothing is kept for it.
        showTurn(7, null);
        expect(useStore.getState().turnShown).toEqual({ 4: 2, 5: 0 });
        // Kept while another session is opened, so a turn gone to shows once it is there.
        await useStore.getState().open(api, 3);
        expect(useStore.getState().turnShown).toEqual({ 4: 2, 5: 0 });
        await useStore.getState().deleteSession(api, 4);
        expect(useStore.getState().turnShown).toEqual({ 5: 0 });
        await useStore.getState().close(api, 5, false);
        expect(useStore.getState().turnShown).toEqual({});
    });

    it("keep what the phone screens show of each session, and forget it with the session", async () => {
        const api = createMockApi();
        useStore.setState({ phoneShows: {} });
        await useStore.getState().refresh(api);
        const { showOnPhone } = useStore.getState();
        const file: FileShown = {
            taskId: 2,
            source: { kind: "task", project: "storefront", task: "fix-login-redirect" },
            path: "src/session.rs",
            at: null,
        };
        const at = { line: 42, side: "new", code: "    let session = open();" } as const;
        showOnPhone(4, { tab: "changes" });
        showOnPhone(4, { file });
        // The picked line is a part of the file, and what is not named stays as it was.
        showOnPhone(4, { file: { ...file, at } });
        showOnPhone(4, {
            left: { [`${sourceKey(file.source)}:${file.path}`]: { top: 320, left: 48 } },
        });
        showOnPhone(5, { repository: "storefront" });
        expect(useStore.getState().phoneShows).toEqual({
            4: {
                tab: "changes",
                file: { ...file, at },
                repository: null,
                view: null,
                left: { [`${sourceKey(file.source)}:${file.path}`]: { top: 320, left: 48 } },
            },
            5: { ...CONVERSATION_SHOWN, repository: "storefront" },
        });
        // Back closes the file alone: the tab under it, and where each file was, stay.
        showOnPhone(4, { file: null });
        expect(useStore.getState().phoneShows[4]).toMatchObject({ tab: "changes", file: null });
        await useStore.getState().open(api, 3);
        expect(Object.keys(useStore.getState().phoneShows)).toEqual(["4", "5"]);
        await useStore.getState().deleteSession(api, 4);
        expect(Object.keys(useStore.getState().phoneShows)).toEqual(["5"]);
        await useStore.getState().close(api, 5, false);
        expect(useStore.getState().phoneShows).toEqual({});
        // Nothing of any session got into what one without an entry shows.
        expect(CONVERSATION_SHOWN).toEqual({
            tab: "talk",
            file: null,
            left: {},
            repository: null,
            view: null,
        });
    });

    it("keep where each transcript was left, and go with the session, sub-agents' too", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ scrolls: {} });
        for (const id of [3, 4, 5]) {
            await useStore.getState().open(api, id);
        }
        const up = { following: false as const, row: 12, offset: 40 };
        const { keepScroll } = useStore.getState();
        keepScroll(3, "3", up);
        keepScroll(4, "4", up);
        keepScroll(4, "4/toolu_01", { following: true });
        keepScroll(5, "5", up);
        // A transcript whose session is not open, or not there, keeps nothing.
        keepScroll(999, "999", up);
        expect(Object.keys(useStore.getState().scrolls).sort()).toEqual([
            "3",
            "4",
            "4/toolu_01",
            "5",
        ]);
        await useStore.getState().deleteSession(api, 4);
        expect(Object.keys(useStore.getState().scrolls).sort()).toEqual(["3", "5"]);
        await useStore.getState().close(api, 5, false);
        expect(Object.keys(useStore.getState().scrolls)).toEqual(["3"]);
        // Its transcript goes after a closed session: what it would keep then is not kept.
        keepScroll(5, "5", up);
        expect(Object.keys(useStore.getState().scrolls)).toEqual(["3"]);
    });

    it("count the asks to go to a transcript's latest message, and go with the session", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ latestAsked: {} });
        const { askLatest } = useStore.getState();
        askLatest("3");
        askLatest("3");
        askLatest("4");
        askLatest("5");
        expect(useStore.getState().latestAsked).toEqual({ "3": 2, "4": 1, "5": 1 });
        await useStore.getState().deleteSession(api, 4);
        expect(useStore.getState().latestAsked).toEqual({ "3": 2, "5": 1 });
        await useStore.getState().close(api, 5, false);
        expect(useStore.getState().latestAsked).toEqual({ "3": 2 });
    });

    it("are kept per repository in the new-task box, and go with a removed repository", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const { editNewTaskDraft } = useStore.getState();
        editNewTaskDraft("storefront", { text: "add a search box" });
        editNewTaskDraft("bonsai-lint", { text: "support Go", files: ["/spec.md"] });
        expect(useStore.getState().newTaskDrafts).toEqual({
            storefront: { text: "add a search box", files: [], images: [] },
            "bonsai-lint": { text: "support Go", files: ["/spec.md"], images: [] },
        });
        await api.projectRemove("bonsai-lint", false);
        await useStore.getState().refresh(api);
        expect(Object.keys(useStore.getState().newTaskDrafts)).toEqual(["storefront"]);
        editNewTaskDraft("storefront", { text: "" });
        expect(useStore.getState().newTaskDrafts).toEqual({});
    });

    it("are filled from an issue, which the new task is linked to until it is taken off", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ newTaskIssues: {}, issuesOf: { project: "storefront", issue: null } });
        const { editNewTaskDraft, startFromIssue, linkIssue } = useStore.getState();
        editNewTaskDraft("storefront", { text: "also on Safari" });
        const url = "https://github.com/example/storefront/issues/428";
        const github = { kind: "github" } as const;
        startFromIssue("storefront", { number: 428, key: null, title: "Login loops", url }, github);
        const state = useStore.getState();
        // The issues are put away and the new-task view of the repository is on screen.
        expect(state.issuesOf).toBeNull();
        expect(state.selectedSessionId).toBeNull();
        expect(state.draftProject).toBe("storefront");
        const link = state.newTaskIssues.storefront;
        expect(link?.number).toBe(428);
        // What was typed stays, under the issue's prompt.
        expect(state.newTaskDrafts.storefront?.text).toBe(`${link?.prompt}\n\nalso on Safari`);
        // Taken off by hand, and gone with its repository.
        linkIssue("storefront", null);
        expect(useStore.getState().newTaskIssues).toEqual({});
        startFromIssue(
            "bonsai-lint",
            { number: 88, key: null, title: "Support Rust", url },
            github,
        );
        await api.projectRemove("bonsai-lint", false);
        await useStore.getState().refresh(api);
        expect(useStore.getState().newTaskIssues).toEqual({});
    });
});

describe("links", () => {
    beforeEach(() =>
        useStore.setState({
            newTaskDrafts: {},
            newTaskLinked: {},
            linkLanded: null,
            linkAsk: null,
            linkHeld: null,
            linkMoved: false,
            draftProject: null,
        }),
    );

    /** The keyboard while the user types: never idle, and never taken from them. */
    const busy = () => {
        const release = vi.fn();
        return { keyboard: { idle: () => false, release }, release };
    };

    /**
     * The keyboard while nothing much has it, recording which box New task showed each time it
     * was taken, so that a test can say it was taken before the screen changed.
     */
    const idle = () => {
        const showing: (string | null)[] = [];
        const release = () => showing.push(useStore.getState().draftProject);
        return { keyboard: { idle: () => true, release }, showing };
    };

    /** A link to session 14, closed. */
    const closedSession: LinkOpened = {
        target: {
            kind: "session",
            session_id: 14,
            project: "storefront",
            task: "dark-mode",
            closed: true,
        },
        refused: null,
        ignored: [],
    };

    /** What a `new` link onto `project`'s box resolves to, with `text` and `ignored`. */
    const newLink = (
        text: string,
        ignored: string[] = [],
        project: string | null = "storefront",
    ): LinkOpened => ({
        target: { kind: "new_task", project, text, agent: "codex", model: null },
        refused: null,
        ignored,
    });

    /**
     * The sample's api handing over `links` once, recording the name of every call made to it,
     * so that a test can hold a link to reading alone.
     */
    const handing = (links: LinkOpened[]) => {
        const called: string[] = [];
        let waiting = links;
        const base: Api = {
            ...createMockApi(),
            linksWaiting: async () => {
                const taken = waiting;
                waiting = [];
                return taken;
            },
        };
        const api = new Proxy(base, {
            get(target, name, receiver) {
                const value = Reflect.get(target, name, receiver);
                if (typeof value !== "function" || typeof name !== "string") {
                    return value;
                }
                return (...args: unknown[]) => {
                    called.push(name);
                    return value(...args);
                };
            },
        });
        return { api, called };
    };

    it("fill an empty box and open New task on it, sending and making nothing", async () => {
        const { api, called } = handing([newLink("Add a search box", ["mode"])]);
        await drainLinks(api);
        const state = useStore.getState();
        expect(state.draftProject).toBe("storefront");
        expect(state.selectedSessionId).toBeNull();
        expect(state.newTaskDrafts.storefront?.text).toBe("Add a search box");
        expect(state.newTaskLinked.storefront).toMatchObject({
            placed: true,
            agent: "codex",
            ignored: ["mode"],
        });
        // Taking the links and reading the tree are all that is asked of the core.
        expect(new Set(called)).toEqual(new Set(["linksWaiting", "overview"]));
    });

    it("never replace what was typed: the link waits beside it, and nothing is sent", async () => {
        useStore.getState().editNewTaskDraft("storefront", { text: "fix the footer" });
        const { api, called } = handing([newLink("Add a search box"), newLink("A newer one")]);
        await drainLinks(api);
        const state = useStore.getState();
        expect(state.newTaskDrafts.storefront?.text).toBe("fix the footer");
        expect(state.newTaskLinked.storefront).toMatchObject({
            text: "A newer one",
            placed: false,
        });
        expect(new Set(called)).toEqual(new Set(["linksWaiting", "overview"]));
    });

    it("that wait are taken by replacing, adding below or dismissing", async () => {
        const { api } = handing([newLink("from a link")]);
        useStore.getState().editNewTaskDraft("storefront", { text: "typed" });
        await drainLinks(api);
        const { takeLink } = useStore.getState();
        const box = () => useStore.getState().newTaskDrafts.storefront?.text;
        const held = () => useStore.getState().newTaskLinked.storefront;
        takeLink("storefront", "below");
        expect(box()).toBe("typed\n\nfrom a link");
        expect(held()?.placed).toBe(true);
        useStore.getState().editNewTaskDraft("storefront", { text: "typed" });
        const placed = held();
        if (!placed) {
            throw new Error("the link is held, placed, once added below");
        }
        useStore.setState({ newTaskLinked: { storefront: { ...placed, placed: false } } });
        takeLink("storefront", "replace");
        expect(box()).toBe("from a link");
        useStore.getState().editNewTaskDraft("storefront", { text: "typed again" });
        takeLink("storefront", "dismiss");
        expect(box()).toBe("typed again");
        expect(held()).toBeUndefined();
    });

    it("go with their repository", async () => {
        const { api } = handing([newLink("x", [], "bonsai-lint")]);
        await drainLinks(api);
        expect(Object.keys(useStore.getState().newTaskLinked)).toEqual(["bonsai-lint"]);
        await api.projectRemove("bonsai-lint", false);
        await useStore.getState().refresh(api);
        expect(useStore.getState().newTaskLinked).toEqual({});
    });

    it("to a chat fill the chats' box", async () => {
        const { api } = handing([newLink("hi", [], null)]);
        await drainLinks(api);
        expect(useStore.getState().draftProject).toBe(CHATS);
        expect(useStore.getState().newTaskDrafts[CHATS]?.text).toBe("hi");
    });

    it("open an open session, and ask before reopening a closed one", async () => {
        const session = {
            kind: "session",
            session_id: 3,
            project: "storefront",
            task: "invoice-export",
        } as const;
        const { api, called } = handing([
            { target: { ...session, closed: false }, refused: null, ignored: [] },
        ]);
        await drainLinks(api);
        expect(useStore.getState().selectedSessionId).toBe(3);
        const closed = { ...session, session_id: 14, closed: true };
        const asking = handing([{ target: closed, refused: null, ignored: [] }]);
        await drainLinks(asking.api);
        expect(useStore.getState().linkAsk).toEqual({
            target: closed,
            step: { kind: "reopen", sessionId: 14 },
        });
        // Nothing is reopened until the dialog's button is pressed.
        expect(asking.called).not.toContain("sessionReopen");
        expect(called).not.toContain("sessionReopen");
        expect(useStore.getState().selectedSessionId).toBe(3);
    });

    it("ask before making a session, or bringing a task back", async () => {
        const target = {
            kind: "task",
            project: "storefront",
            task: "shop-142",
            put_away: false,
        } as const;
        const { api, called } = handing([{ target, refused: null, ignored: [] }]);
        await drainLinks(api);
        expect(useStore.getState().linkAsk?.step).toEqual({
            kind: "new-session",
            project: "storefront",
            task: "shop-142",
        });
        expect(new Set(called)).toEqual(new Set(["linksWaiting", "overview"]));
    });

    it("refused are said, and open nothing", async () => {
        const { api } = handing([
            { target: null, refused: "no repository named shop", ignored: [] },
        ]);
        useStore.setState({ problem: null });
        await drainLinks(api);
        expect(useStore.getState().problem).toBe(
            "Could not open the link: no repository named shop",
        );
        expect(useStore.getState().draftProject).toBeNull();
    });

    it("wait while the user is busy: nothing on screen changes, and the newest is held", async () => {
        const { keyboard, release } = busy();
        const { api, called } = handing([newLink("first"), newLink("second")]);
        await drainLinks(api, keyboard);
        const state = useStore.getState();
        expect(state.draftProject).toBeNull();
        expect(state.newTaskDrafts).toEqual({});
        expect(state.newTaskLinked).toEqual({});
        expect(state.linkHeld?.target).toMatchObject({ kind: "new_task", text: "second" });
        // The keyboard stays where the user has it, and nothing is asked of the core.
        expect(release).not.toHaveBeenCalled();
        expect(state.linkMoved).toBe(false);
        expect(new Set(called)).toEqual(new Set(["linksWaiting", "overview"]));
    });

    it("to a closed session, held while the user is busy, ask nothing until shown", async () => {
        const { api } = handing([closedSession]);
        await drainLinks(api, busy().keyboard);
        expect(useStore.getState().linkAsk).toBeNull();
        expect(useStore.getState().linkHeld).toEqual(closedSession);
        showHeldLink(api, idle().keyboard);
        expect(useStore.getState().linkAsk?.step).toEqual({ kind: "reopen", sessionId: 14 });
        expect(useStore.getState().linkHeld).toBeNull();
    });

    it("refused, are said even while the user is busy, and held not", async () => {
        const { api } = handing([{ target: null, refused: "no session 9", ignored: [] }]);
        useStore.setState({ problem: null });
        await drainLinks(api, busy().keyboard);
        expect(useStore.getState().problem).toBe("Could not open the link: no session 9");
        expect(useStore.getState().linkHeld).toBeNull();
    });

    it("held, are shown exactly as they would have opened, or dismissed", async () => {
        const { api } = handing([newLink("Add a search box")]);
        await drainLinks(api, busy().keyboard);
        const { keyboard, showing } = idle();
        showHeldLink(api, keyboard);
        const state = useStore.getState();
        expect(state.draftProject).toBe("storefront");
        expect(state.newTaskDrafts.storefront?.text).toBe("Add a search box");
        expect(state.newTaskLinked.storefront?.placed).toBe(true);
        expect(state.linkHeld).toBeNull();
        // The keyboard was taken from what had it before New task came, and given to nothing.
        expect(showing).toEqual([null]);
        expect(state.linkMoved).toBe(true);

        useStore.setState({ draftProject: null, newTaskDrafts: {}, newTaskLinked: {} });
        await drainLinks(handing([newLink("another")]).api, busy().keyboard);
        useStore.getState().dismissHeldLink();
        expect(useStore.getState().linkHeld).toBeNull();
        showHeldLink(api, keyboard);
        expect(useStore.getState().draftProject).toBeNull();
        expect(useStore.getState().newTaskDrafts).toEqual({});
    });

    it("that open take the keyboard from what has it first, and give it to nothing", async () => {
        useStore.setState({ draftProject: "bonsai-lint" });
        const { keyboard, showing } = idle();
        await drainLinks(handing([newLink("for storefront")]).api, keyboard);
        // Taken while New task still showed the other box, so no box keeps it under the text.
        expect(showing).toEqual(["bonsai-lint"]);
        expect(useStore.getState().draftProject).toBe("storefront");
        expect(useStore.getState().linkMoved).toBe(true);
        // The user's next key or press makes the screen theirs again.
        useStore.getState().noteUserInput();
        expect(useStore.getState().linkMoved).toBe(false);
    });

    it("that open let an older one held go", async () => {
        await drainLinks(handing([newLink("older")]).api, busy().keyboard);
        await drainLinks(handing([newLink("newer")]).api, idle().keyboard);
        expect(useStore.getState().linkHeld).toBeNull();
        expect(useStore.getState().newTaskDrafts.storefront?.text).toBe("newer");
    });

    it("placed in a box the user empties are let go, and their note does not come back", async () => {
        await drainLinks(handing([newLink("Add a search box")]).api);
        const { editNewTaskDraft } = useStore.getState();
        editNewTaskDraft("storefront", { text: "Add a search" });
        expect(useStore.getState().newTaskLinked.storefront?.placed).toBe(true);
        editNewTaskDraft("storefront", { text: "" });
        expect(useStore.getState().newTaskLinked.storefront).toBeUndefined();
        editNewTaskDraft("storefront", { text: "my own words" });
        expect(useStore.getState().newTaskLinked.storefront).toBeUndefined();
    });

    it("with no text but an agent wait beside typed text, until used", async () => {
        useStore.getState().editNewTaskDraft("storefront", { text: "typed" });
        await drainLinks(handing([newLink("")]).api);
        const box = () => useStore.getState().newTaskDrafts.storefront?.text;
        expect(box()).toBe("typed");
        expect(useStore.getState().newTaskLinked.storefront).toMatchObject({
            agent: "codex",
            placed: false,
        });
        useStore.getState().takeLink("storefront", "use");
        expect(box()).toBe("typed");
        expect(useStore.getState().newTaskLinked.storefront?.placed).toBe(true);
    });

    it("are taken in the main window as it connects, and when one is waiting", async () => {
        let told: () => void = () => {};
        let waiting = [newLink("first")];
        const api: Api = {
            ...createMockApi(),
            linksWaiting: async () => {
                const taken = waiting;
                waiting = [];
                return taken;
            },
            onLinkWaiting: async (listener) => {
                told = listener;
                return () => {};
            },
        };
        const box = () => useStore.getState().newTaskDrafts.storefront?.text;
        const disconnect = connect(api);
        await vi.waitFor(() => expect(box()).toBe("first"));
        waiting = [newLink("second")];
        told();
        await vi.waitFor(() =>
            expect(useStore.getState().newTaskLinked.storefront?.text).toBe("second"),
        );
        // What was in the box stays: the second waits beside it.
        expect(box()).toBe("first");
        disconnect();
    });
});

describe("side chats", () => {
    const chats = () => useStore.getState().sideChats;
    beforeEach(() => useStore.setState({ sideChats: {} }));

    /** An api whose side answers come when `answer` is called, in the order asked. */
    const answering = (base: Api) => {
        const waiting: ((answer: string) => void)[] = [];
        const asked = vi.fn(
            (_id: number, _earlier: SideTurn[], _question: string) =>
                new Promise<SideAnswer>((done) => {
                    waiting.push((answer) => done({ answer, agent: "claude", model: null }));
                }),
        );
        const api: Api = { ...base, sessionSideQuestion: asked };
        const answer = async (text: string) => {
            waiting.shift()?.(text);
            // The answer is taken once the awaited call has come back.
            await vi.waitFor(() => expect(waiting.length).toBe(0));
            await Promise.resolve();
        };
        return { api, asked, answer };
    };

    it("ask one question at a time, with the chat so far, and take its answer", async () => {
        const { api, asked, answer } = answering(createMockApi());
        const first = useStore.getState().askSide(api, 4, " what did it decide? ");
        expect(chats()[4]?.asking).toBe("what did it decide?");
        // Asking again while one is answered asks nothing.
        await useStore.getState().askSide(api, 4, "and then?");
        expect(asked).toHaveBeenCalledTimes(1);
        await answer("It chose the cache.");
        await first;
        const asked1 = { question: "what did it decide?", answer: "It chose the cache." };
        // Kept with who answered, to say so under the answer.
        expect(chats()[4]?.turns).toEqual([{ ...asked1, agent: "claude", model: null }]);
        const second = useStore.getState().askSide(api, 4, "why?");
        // The core is handed back what was asked and answered, as it takes it, and no more.
        expect(asked).toHaveBeenLastCalledWith(4, [asked1], "why?");
        await answer("Speed.");
        await second;
        expect(chats()[4]?.turns).toHaveLength(2);
    });

    it("throw an answer away that comes after its chat was closed, even if opened again", async () => {
        const { api, answer } = answering(createMockApi());
        const asking = useStore.getState().askSide(api, 4, "what did it decide?");
        useStore.getState().closeSide(api, 4);
        useStore.getState().openSide(4);
        await answer("Too late.");
        await asking;
        expect(chats()[4]?.turns).toEqual([]);
        expect(chats()[4]?.asking).toBeNull();
    });

    it("say why a question was not answered, with the question back in the box", async () => {
        const api: Api = {
            ...createMockApi(),
            sessionSideQuestion: async () => {
                throw new Error("no answer came back");
            },
        };
        await useStore.getState().askSide(api, 4, "why?");
        expect(chats()[4]).toMatchObject({ problem: "no answer came back", draft: "why?" });
    });

    it("stop the question a chat closed while it asks, and nothing for one that does not", async () => {
        const { api } = answering(createMockApi());
        const stop = vi.spyOn(api, "sessionSideStop");
        void useStore.getState().askSide(api, 4, "what did it decide?");
        useStore.getState().closeSide(api, 4);
        expect(stop).toHaveBeenCalledWith(4);
        expect(chats()).toEqual({});
        useStore.getState().openSide(5);
        useStore.getState().closeSide(api, 5);
        expect(stop).toHaveBeenCalledTimes(1);
    });

    it("stop the sample's answer as the core does, which the closed chat then drops", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const asking = api.sessionSideQuestion(4, [], "what did it decide?");
        await api.sessionSideStop(4);
        await expect(asking).rejects.toThrow("the side question was stopped");
        // Nothing being answered, a stop does nothing.
        await expect(api.sessionSideStop(4)).resolves.toBeUndefined();
    });

    /** Session 4's side chat with one question answered, opened as 1. */
    const answeredChat = () =>
        useStore.setState({
            sideChats: {
                4: {
                    turns: [{ question: "why?", answer: "Because.", agent: "claude", model: null }],
                    asking: null,
                    problem: null,
                    draft: "",
                    opened: 1,
                    keeping: false,
                },
            },
        });

    it("are kept once, asking nothing meanwhile, and can be kept again if it failed", async () => {
        const api = createMockApi();
        answeredChat();
        let made: (fork: Session) => void = () => undefined;
        let refused: (why: Error) => void = () => undefined;
        const kept = vi.fn(
            (_id: number, _side: SideTurn[]) =>
                new Promise<Session>((done, fail) => {
                    made = done;
                    refused = fail;
                }),
        );
        const keeping: Api = { ...api, sessionSideKeep: kept };
        const first = useStore.getState().keepSide(keeping, 4);
        expect(chats()[4]?.keeping).toBe(true);
        // Pressed again while it keeps: no second fork.
        await useStore.getState().keepSide(keeping, 4);
        expect(kept).toHaveBeenCalledTimes(1);
        // A follow-up asked now would go with the chat once the fork is made: none is asked.
        const asked = vi.spyOn(api, "sessionSideQuestion");
        await useStore.getState().askSide(keeping, 4, "and then?");
        expect(asked).not.toHaveBeenCalled();
        expect(chats()[4]?.asking).toBeNull();
        refused(new Error("the session is gone"));
        await first;
        expect(chats()[4]?.keeping).toBe(false);
        expect(useStore.getState().problem).toContain("the session is gone");
        const again = useStore.getState().keepSide(keeping, 4);
        expect(kept).toHaveBeenCalledTimes(2);
        made(await api.sessionSideKeep(4, [{ question: "why?", answer: "Because." }]));
        await again;
        expect(chats()).toEqual({});
    });

    it("are kept as a fork, which opens, and the side chat closes", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        answeredChat();
        const kept = vi.spyOn(api, "sessionSideKeep");
        await useStore.getState().keepSide(api, 4);
        expect(kept).toHaveBeenCalledWith(4, [{ question: "why?", answer: "Because." }]);
        const fork = useStore.getState().selectedSessionId;
        expect(fork).not.toBe(4);
        expect(chats()).toEqual({});
        const events = useStore.getState().events[fork ?? -1] ?? [];
        expect(events.slice(-3)).toEqual([
            { type: "user_message", text: "why?" },
            { type: "text", text: "Because." },
            { type: "forked", from: 4 },
        ]);
    });

    it("go with a session that is deleted or closed, and with a removed task's sessions", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        for (const id of [3, 4, 5]) {
            useStore.getState().openSide(id);
            useStore.getState().editSideDraft(id, `side ${id}`);
        }
        await useStore.getState().deleteSession(api, 4);
        expect(Object.keys(chats())).toEqual(["3", "5"]);
        await useStore.getState().close(api, 5, false);
        expect(Object.keys(chats())).toEqual(["3"]);
        const { projects } = useStore.getState();
        const session = findSession(projects, 3);
        const taskId = (session && findSessionHome(projects, session)?.task.id) ?? -1;
        useStore.getState().forgetTasks([taskId]);
        expect(chats()).toEqual({});
    });
});

describe("posted messages shown whole", () => {
    const open = () => useStore.getState().openMessages;
    beforeEach(() => useStore.setState({ openMessages: {} }));

    it("start folded, and open and fold again one at a time", () => {
        expect(open()).toEqual({});
        const { toggleMessage } = useStore.getState();
        toggleMessage("4", 0);
        toggleMessage("4", 7);
        expect(open()).toEqual({ "4": [0, 7] });
        toggleMessage("4", 0);
        expect(open()).toEqual({ "4": [7] });
        toggleMessage("4", 7);
        expect(open()).toEqual({});
    });

    it("are kept per transcript, a sub-agent's apart from its session's", () => {
        expect(withMessageToggled({ "4": [3] }, "4/toolu_01", 3)).toEqual({
            "4": [3],
            "4/toolu_01": [3],
        });
    });

    it("stay open while other sessions open and events arrive", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        useStore.getState().toggleMessage("4", 0);
        await useStore.getState().open(api, 3);
        useStore.getState().apply(published(4, text("Later words.")));
        await useStore.getState().open(api, 4);
        expect(open()).toEqual({ "4": [0] });
    });

    it("go with a session that is deleted or closed, sub-agents' too", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const { toggleMessage } = useStore.getState();
        toggleMessage("3", 0);
        toggleMessage("4", 0);
        toggleMessage("4/toolu_01", 2);
        toggleMessage("5", 0);
        await useStore.getState().deleteSession(api, 4);
        expect(Object.keys(open()).sort()).toEqual(["3", "5"]);
        await useStore.getState().close(api, 5, false);
        expect(Object.keys(open())).toEqual(["3"]);
    });
});

describe("a repository's pull requests in the centre", () => {
    const comment = {
        path: "src/cart/discount.ts",
        line: 12,
        side: "new" as const,
        code: "x",
        text: "Why?",
    };
    const fresh = {
        reviewing: null,
        reviewViews: {},
        reviewDrafts: {},
        guides: {},
        guideAt: {},
        newTaskPulls: {},
        newTaskDrafts: {},
    };
    const guide = (head: string): Guide => ({
        number: 433,
        head,
        written_at: "2026-12-05 09:30:00",
        writer: { agent: "claude", model: "sonnet" },
        stops: [{ title: "Start", why: "Here.", look_closely: false, places: [] }],
        mechanical: [],
        not_covered: [],
        unread: [],
        cut: null,
    });

    it("take the centre from the session on screen, and go back to it", async () => {
        const api = createMockApi();
        useStore.setState(fresh);
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        useStore.getState().showReviews("storefront");
        expect(useStore.getState().reviewing).toEqual({ project: "storefront", back: 4 });
        expect(useStore.getState().selectedSessionId).toBeNull();
        // Shown for another repository from there, they still go back to the same session.
        useStore.getState().showReviews("bonsai-lint");
        expect(useStore.getState().reviewing).toEqual({ project: "bonsai-lint", back: 4 });
        await useStore.getState().reviewBack(api);
        expect(useStore.getState().reviewing).toBeNull();
        expect(useStore.getState().selectedSessionId).toBe(4);
    });

    it("go to the new-task view of their repository with nothing to go back to", async () => {
        const api = createMockApi();
        useStore.setState({ ...fresh, draftProject: "fsum" });
        await useStore.getState().refresh(api);
        useStore.getState().startNew("fsum");
        useStore.getState().showReviews("storefront");
        expect(useStore.getState().reviewing?.back).toBeNull();
        await useStore.getState().reviewBack(api);
        expect(useStore.getState().reviewing).toBeNull();
        expect(useStore.getState().draftProject).toBe("storefront");
    });

    it("are put away by opening a session or a new task", async () => {
        const api = createMockApi();
        useStore.setState(fresh);
        await useStore.getState().refresh(api);
        useStore.getState().showReviews("storefront");
        await useStore.getState().open(api, 3);
        expect(useStore.getState().reviewing).toBeNull();
        useStore.getState().showReviews("storefront");
        useStore.getState().startNew("storefront");
        expect(useStore.getState().reviewing).toBeNull();
    });

    it("forget the session to go back to once it goes", async () => {
        const api = createMockApi();
        useStore.setState(fresh);
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        useStore.getState().showReviews("storefront");
        await useStore.getState().close(api, 4, false);
        expect(useStore.getState().reviewing).toEqual({ project: "storefront", back: null });
    });

    it("keep how each repository's were left", () => {
        useStore.setState(fresh);
        const { setReviewView } = useStore.getState();
        setReviewView("storefront", { picked: 433 });
        setReviewView("storefront", { tab: "files" });
        expect(useStore.getState().reviewViews).toEqual({
            storefront: { kind: "requested", picked: 433, tab: "files" },
        });
    });

    it("keep a review's draft in memory until it is emptied or dropped", () => {
        useStore.setState(fresh);
        const { editReviewDraft, clearReviewDraft } = useStore.getState();
        const key = draftKey("storefront", 433);
        editReviewDraft(key, "head1", (draft) => withDraftComment(draft, comment, "head1"));
        expect(useStore.getState().reviewDrafts[key]).toEqual({
            ...emptyDraft("head1"),
            comments: [comment],
        });
        editReviewDraft(key, "head1", (draft) =>
            withDraftComment(draft, { ...comment, text: "" }, "head1"),
        );
        expect(useStore.getState().reviewDrafts).toEqual({});
        editReviewDraft(key, "head1", (draft) => withReply(draft, "T1", "Thanks"));
        clearReviewDraft(key);
        expect(useStore.getState().reviewDrafts).toEqual({});
        // A verdict chosen before anything is typed stays, so an approval alone can be sent.
        editReviewDraft(key, "head1", (draft) => ({ ...draft, verdict: "approve" }));
        expect(useStore.getState().reviewDrafts[key]?.verdict).toBe("approve");
        editReviewDraft(key, "head1", (draft) => withoutReview(draft, "head1"));
        expect(useStore.getState().reviewDrafts).toEqual({});
    });

    it("hold a guide as read, then as written in place of it", async () => {
        let answer: (kept: Guide | null) => void = () => undefined;
        const api: Api = {
            ...createMockApi(),
            projectReviewGuide: () =>
                new Promise((done) => {
                    answer = done;
                }),
            projectReviewGuideWrite: async () => guide("new"),
        };
        useStore.setState(fresh);
        const key = draftKey("storefront", 433);
        const reading = useStore.getState().readGuide(api, "storefront", 433);
        const writing = useStore.getState().writeGuide(api, "storefront", 433);
        expect(useStore.getState().guides[key]).toMatchObject({ writing: true, writes: 1 });
        await writing;
        expect(useStore.getState().guides[key]).toEqual({
            guide: guide("new"),
            writing: false,
            problem: null,
            writes: 1,
        });
        // A reading asked before the guide was written answers late: what it read is older.
        answer(guide("old"));
        await reading;
        expect(useStore.getState().guides[key]?.guide).toEqual(guide("new"));
        // Read again from then on, it is taken.
        const again = useStore.getState().readGuide(api, "storefront", 433);
        answer(guide("newer"));
        await again;
        expect(useStore.getState().guides[key]?.guide?.head).toBe("newer");
    });

    it("keep the guide shown when another cannot be written or the kept one read", async () => {
        const refused = "the answer was not a guide: it has no stops";
        const api: Api = {
            ...createMockApi(),
            projectReviewGuide: async () => {
                throw new Error("guides/storefront/433.json: permission denied");
            },
            projectReviewGuideWrite: async () => {
                throw new Error(refused);
            },
        };
        const key = draftKey("storefront", 433);
        useStore.setState({ ...fresh, guides: { [key]: { ...NOTHING_HELD, guide: guide("a") } } });
        await useStore.getState().writeGuide(api, "storefront", 433);
        expect(useStore.getState().guides[key]).toMatchObject({
            guide: guide("a"),
            writing: false,
            problem: { reading: false, said: refused },
        });
        await useStore.getState().readGuide(api, "storefront", 434);
        expect(useStore.getState().guides[draftKey("storefront", 434)]).toEqual({
            ...NOTHING_HELD,
            problem: { reading: true, said: "guides/storefront/433.json: permission denied" },
        });
    });

    it("step through a guide, stop at its ends, and start one written anew at its first", async () => {
        const api: Api = { ...createMockApi(), projectReviewGuideWrite: async () => guide("b") };
        useStore.setState(fresh);
        const key = draftKey("storefront", 433);
        const { stepGuide } = useStore.getState();
        stepGuide(key, 1, 3);
        stepGuide(key, 5, 3);
        expect(useStore.getState().guideAt).toEqual({ [key]: 2 });
        stepGuide(key, -1, 3);
        expect(useStore.getState().guideAt).toEqual({ [key]: 1 });
        stepGuide(key, -9, 3);
        expect(useStore.getState().guideAt).toEqual({});
        stepGuide(key, 2, 3);
        await useStore.getState().writeGuide(api, "storefront", 433);
        expect(useStore.getState().guideAt).toEqual({});
    });

    it("put a message into a new chat's box, after what is typed there", async () => {
        const api = createMockApi();
        useStore.setState(fresh);
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        useStore.getState().editNewTaskDraft(CHATS, { text: "earlier" });
        useStore.getState().showReviews("storefront");
        useStore.getState().startChatWith("Stop 1 of the guide to Cart");
        const state = useStore.getState();
        expect(state.reviewing).toBeNull();
        expect(state.selectedSessionId).toBeNull();
        expect(state.draftProject).toBe(CHATS);
        expect(state.newTaskDrafts[CHATS]?.text).toBe("earlier\n\nStop 1 of the guide to Cart");
    });

    it("start a task on a pull request, with its message in the new-task box", async () => {
        const api = createMockApi();
        useStore.setState(fresh);
        await useStore.getState().refresh(api);
        useStore.getState().showReviews("storefront");
        const { editNewTaskDraft, startFromPull, linkPull } = useStore.getState();
        editNewTaskDraft("storefront", { text: "mind the tests" });
        const link = { number: 434, title: "Typos", head: "patch-1", fork: true, prompt: "Typos" };
        startFromPull("storefront", link);
        const state = useStore.getState();
        expect(state.reviewing).toBeNull();
        expect(state.selectedSessionId).toBeNull();
        expect(state.draftProject).toBe("storefront");
        expect(state.newTaskPulls.storefront).toEqual(link);
        expect(state.newTaskDrafts.storefront?.text).toBe("Typos\n\nmind the tests");
        // Started again for another with only the message before in the box, it is replaced.
        editNewTaskDraft("storefront", { text: "Typos" });
        startFromPull("storefront", { ...link, number: 433, prompt: "Cart" });
        expect(useStore.getState().newTaskDrafts.storefront?.text).toBe("Cart");
        linkPull("storefront", null);
        expect(useStore.getState().newTaskPulls).toEqual({});
    });

    it("go with their repository, and everything kept of it", async () => {
        const api = createMockApi();
        useStore.setState(fresh);
        await useStore.getState().refresh(api);
        const { showReviews, setReviewView, editReviewDraft, linkPull } = useStore.getState();
        const link = { number: 92, title: "Folders", head: "kim/x", fork: false, prompt: "p" };
        linkPull("bonsai-lint", link);
        linkPull("storefront", link);
        setReviewView("bonsai-lint", { picked: 92 });
        editReviewDraft(draftKey("bonsai-lint", 92), "h", (d) => withReply(d, "T", "Hi"));
        editReviewDraft(draftKey("storefront", 433), "h", (d) => withReply(d, "T", "Hi"));
        const held = { ...NOTHING_HELD, guide: guide("h") };
        useStore.setState({
            guides: { [draftKey("bonsai-lint", 92)]: held, [draftKey("storefront", 433)]: held },
            guideAt: { [draftKey("bonsai-lint", 92)]: 1, [draftKey("storefront", 433)]: 2 },
        });
        showReviews("bonsai-lint");
        useStore.getState().leaveForRemoval({ project: "bonsai-lint", task: null });
        expect(useStore.getState().reviewing).toBeNull();
        expect(useStore.getState().draftProject).not.toBe("bonsai-lint");
        await api.projectRemove("bonsai-lint", false);
        await useStore.getState().refresh(api);
        const state = useStore.getState();
        expect(Object.keys(state.reviewViews)).toEqual([]);
        expect(Object.keys(state.reviewDrafts)).toEqual([draftKey("storefront", 433)]);
        expect(Object.keys(state.guides)).toEqual([draftKey("storefront", 433)]);
        expect(state.guideAt).toEqual({ [draftKey("storefront", 433)]: 2 });
        expect(Object.keys(state.newTaskPulls)).toEqual(["storefront"]);
    });

    it("are put away when the tree is read again without their repository", async () => {
        const api = createMockApi();
        useStore.setState(fresh);
        await useStore.getState().refresh(api);
        useStore.getState().showReviews("bonsai-lint");
        await api.projectRemove("bonsai-lint", false);
        await useStore.getState().refresh(api);
        expect(useStore.getState().reviewing).toBeNull();
    });
});

describe("what a task's panel holds", () => {
    beforeEach(() => useStore.setState({ stackChanges: {}, commitDrafts: {}, fileShown: {} }));

    it("is each task's own: a stack stopping and a commit message stay with their task", () => {
        const store = useStore.getState();
        store.noteStackChange(1, "stopping");
        store.editCommitDraft(1, "Fix the redirect loop");
        store.editCommitDraft(2, "Export the VAT column");
        const { stackChanges, commitDrafts } = useStore.getState();
        expect(stackChanges).toEqual({ 1: "stopping" });
        expect(commitDrafts).toEqual({ 1: "Fix the redirect loop", 2: "Export the VAT column" });

        // Done, or emptied, it is forgotten.
        store.noteStackChange(1, null);
        store.editCommitDraft(2, "");
        expect(useStore.getState().stackChanges).toEqual({});
        expect(useStore.getState().commitDrafts).toEqual({ 1: "Fix the redirect loop" });
    });

    it("keeps the file each task's Files tab shows, until its list is shown again", () => {
        const store = useStore.getState();
        store.showFile(1, "src/auth/login.ts");
        store.showFile(2, ".env");
        expect(useStore.getState().fileShown).toEqual({ 1: "src/auth/login.ts", 2: ".env" });

        // Back to the list: nothing of that task's is kept.
        store.showFile(2, null);
        expect(useStore.getState().fileShown).toEqual({ 1: "src/auth/login.ts" });
    });

    it("goes with a removed task", () => {
        const store = useStore.getState();
        store.showFile(1, "src/auth/login.ts");
        store.showFile(2, "README.md");
        store.noteStackChange(1, "starting");
        store.editCommitDraft(1, "Fix the redirect loop");
        store.editCommitDraft(2, "Export the VAT column");
        store.forgetTasks([1]);
        expect(useStore.getState().stackChanges).toEqual({});
        expect(useStore.getState().commitDrafts).toEqual({ 2: "Export the VAT column" });
        expect(useStore.getState().fileShown).toEqual({ 2: "README.md" });
    });
});

describe("a task's commit and push hooks", () => {
    const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
    const TASK = { project: "storefront", task: "fix-login-redirect", taskId: 1 };
    const run = (told: Partial<HookRun> = {}): HookRun => {
        const output = told.output ?? "";
        const from = told.from ?? 0;
        const to = from + new TextEncoder().encode(output).length;
        const plain = { id: 1, task_id: TASK.taskId, hook: "commit", session: null } as const;
        const state = { state: "running" } as const;
        return {
            ...plain,
            ...state,
            began: 1000,
            took: null,
            output,
            from,
            to,
            ...told,
        } as HookRun;
    };
    const failure = { state: "failed", reason: "It exited with status 1.", took: 2000 } as const;
    const told = (progress: HookRun) => published(0, { type: "publish_hook", progress });
    const hooks = () => useStore.getState().publishHooks[TASK.taskId];
    const kept = () => hooks()?.runs;
    const left = (changed: number): Unpublished => ({
        changed,
        unpushed: 0,
        pushed_before: false,
        branch: "you/fix-login-redirect",
        branches: ["you/fix-login-redirect"],
        rebasing: false,
    });

    /** Questions for a task's runs that wait to be answered, each by its place in `answers`. */
    const held = () => {
        const answers: ((runs: HookRun[]) => void)[] = [];
        const taskHookRuns = () =>
            new Promise<HookRun[]>((answer) => {
                answers.push(answer);
            });
        return { answers, taskHookRuns };
    };

    /** The window connected to the mock as `over` changes it, and how it hears an event. */
    const listening = async (over: Partial<Api> = {}) => {
        let hear: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...createMockApi(),
            onSessionEvent: async (listener) => {
                hear = listener;
                return () => {};
            },
            ...over,
        };
        const disconnect = connect(api);
        await settle();
        return { api, hear: (event: SessionEvent) => hear(event), disconnect };
    };

    beforeEach(() => {
        useStore.setState({ publishHooks: {}, publishing: [], commitDrafts: {}, pulls: {} });
    });

    it("are kept as they are heard, in no transcript, and have the tree read as they move on", async () => {
        let refreshes = 0;
        const base = createMockApi();
        const { hear, disconnect } = await listening({
            overview: async () => {
                refreshes += 1;
                return base.overview();
            },
        });
        const before = refreshes;
        hear(told(run()));
        hear(told(run({ output: "✓ eins\n" })));
        hear(told(run({ output: "✗ zwei\n", from: 9 })));
        // Read for its beginning, and not for each line.
        expect(refreshes).toBe(before + 1);
        expect(kept()?.[0]?.output).toBe("✓ eins\n✗ zwei\n");
        hear(told(run({ ...failure, from: 18 })));
        expect(refreshes).toBe(before + 2);
        expect(kept()?.[0]).toMatchObject({ state: "failed", output: "✓ eins\n✗ zwei\n" });
        expect(useStore.getState().events[0]).toBeUndefined();
        disconnect();
    });

    it("are asked about where something was missed, and a late answer brings nothing back", async () => {
        const { taskHookRuns, answers } = held();
        const { api, hear, disconnect } = await listening({ taskHookRuns });
        const reading = useStore.getState().readPublishHooks(api, TASK);
        // Under way when the window opened: what it printed before is asked for.
        hear(told(run({ output: "two\n", from: 4 })));
        expect(answers).toHaveLength(2);
        hear(told(run({ ...failure, from: 8 })));
        answers[0]?.([run({ output: "one\n" })]);
        answers[1]?.([run({ output: "one\ntwo\n" })]);
        await reading;
        await settle();
        expect(kept()).toHaveLength(1);
        expect(kept()?.[0]).toMatchObject({ state: "failed", output: "one\ntwo\n" });
        disconnect();
    });

    it("are not taken as asked about because one was heard: a silent one is still found", async () => {
        const agents = run({ id: 1, session: 3, hook: "push" });
        const users = run({ id: 2 });
        const { api, hear, disconnect } = await listening({
            taskHookRuns: async () => [agents, users],
        });
        hear(told(run({ id: 2 })));
        expect(hooks()?.asked).toBe("not_yet");
        await useStore.getState().readPublishHooks(api, TASK);
        expect(hooks()?.asked).toBe("answered");
        expect(kept()).toEqual([agents, users]);
        disconnect();
    });

    it("are shown without an answer once asking failed", async () => {
        const { api, disconnect } = await listening({
            taskHookRuns: () => Promise.reject("task not found"),
        });
        await useStore.getState().readPublishHooks(api, TASK);
        expect(hooks()).toMatchObject({ runs: [], asked: "answered" });
        expect(useStore.getState().problem).toBeNull();
        disconnect();
    });

    it("stand after events were dropped until the core is asked again", async () => {
        const { taskHookRuns, answers } = held();
        let lagged: () => void = () => {};
        const { api, hear, disconnect } = await listening({
            taskHookRuns,
            onEventsLagged: async (heard) => {
                lagged = heard;
                return () => {};
            },
        });
        hear(told(run()));
        const first = useStore.getState().readPublishHooks(api, TASK);
        answers[0]?.([run()]);
        await first;
        // Asked before events were dropped, its end maybe among them, and answered after.
        const second = useStore.getState().readPublishHooks(api, TASK);
        lagged();
        expect(hooks()?.asked).toBe("again");
        expect(kept()).toHaveLength(1);
        answers[1]?.([run()]);
        await settle();
        expect(hooks()?.asked).toBe("again");
        expect(answers).toHaveLength(3);
        answers[2]?.([]);
        await second;
        expect(hooks()).toMatchObject({ runs: [], asked: "answered" });
        disconnect();
    });

    it("forget what held a commit that was made some other way, for good", async () => {
        const refused = run(failure);
        const { api, hear, disconnect } = await listening({ taskHookRuns: async () => [refused] });
        const store = useStore.getState();
        hear(told(refused));
        // Asked for before the hook was over, when there was nothing to commit yet.
        store.noteUnpublished(TASK.taskId, left(0), 2000);
        expect(kept()).toHaveLength(1);
        const before = useStore.getState();
        store.noteUnpublished(TASK.taskId, left(2), 4000);
        expect(useStore.getState()).toBe(before);
        // Committed in the terminal, then something else changed.
        store.noteUnpublished(TASK.taskId, left(0), 5000);
        expect(kept()).toEqual([]);
        store.noteUnpublished(TASK.taskId, left(1), 6000);
        await store.readPublishHooks(api, TASK);
        expect(kept()).toEqual([]);
        disconnect();
    });

    it("hold a commit, whose message stays, and going past them commits it", async () => {
        const asked: [string, boolean][] = [];
        const refused = run({ ...failure, output: "no\n" });
        const { api, disconnect } = await listening({
            taskCommit: async (_project, _name, message, pastHook) => {
                asked.push([message, pastHook]);
                return pastHook ? { outcome: "done" } : { outcome: "held", run: refused };
            },
        });
        const store = useStore.getState();
        store.editCommitDraft(TASK.taskId, "Fix the redirect loop");
        const committing = store.publish(api, TASK, "commit", false);
        expect(useStore.getState().publishing).toEqual([TASK.taskId]);
        await committing;
        expect(useStore.getState().publishing).toEqual([]);
        expect(useStore.getState().commitDrafts).toEqual({
            [TASK.taskId]: "Fix the redirect loop",
        });
        expect(kept()).toEqual([refused]);

        await store.publish(api, TASK, "commit", true);
        expect(asked).toEqual([
            ["Fix the redirect loop", false],
            ["Fix the redirect loop", true],
        ]);
        expect(useStore.getState().commitDrafts).toEqual({});
        expect(kept()).toEqual([]);
        disconnect();
    });

    it("leave a message typed while the commit ran, and one whose commit was refused", async () => {
        let finish: () => void = () => {};
        const { api, disconnect } = await listening({
            taskCommit: () =>
                new Promise((resolve) => {
                    finish = () => resolve({ outcome: "done" });
                }),
        });
        const store = useStore.getState();
        store.editCommitDraft(TASK.taskId, "Fix the redirect loop");
        const committing = store.publish(api, TASK, "commit", false);
        store.editCommitDraft(TASK.taskId, "Test the redirect loop");
        finish();
        await committing;
        expect(useStore.getState().commitDrafts[TASK.taskId]).toBe("Test the redirect loop");

        const refusing: Api = { ...api, taskCommit: () => Promise.reject("no name set") };
        await store.publish(refusing, TASK, "commit", false);
        expect(useStore.getState().problem).toContain("no name set");
        expect(useStore.getState().publishing).toEqual([]);
        expect(useStore.getState().commitDrafts[TASK.taskId]).toBe("Test the redirect loop");
        disconnect();
    });

    it("are forgotten with a removed task, whatever is answered after it", async () => {
        const { taskHookRuns, answers } = held();
        const { api, hear, disconnect } = await listening({ taskHookRuns });
        hear(told(run(failure)));
        // Its report had the tree read, which still has the task.
        await settle();
        const reading = useStore.getState().readPublishHooks(api, TASK);
        useStore.setState((state) => ({
            publishing: [TASK.taskId],
            projects: state.projects.map((project) => ({
                ...project,
                tasks: project.tasks.filter((task) => task.id !== TASK.taskId),
            })),
        }));
        useStore.getState().forgetTasks([TASK.taskId]);
        answers[0]?.([run(failure)]);
        await reading;
        expect(useStore.getState().publishHooks).toEqual({});
        expect(useStore.getState().publishing).toEqual([]);
        disconnect();
    });
});

describe("configuration that is not understood whole", () => {
    it("is said in the window, and the settings that were understood are in use", async () => {
        const problem = "settings.toml: `coming_later` is not something this version knows.";
        const api: Api = { ...createMockApi(), configProblems: async () => [problem] };
        useStore.setState({ problem: null, settings: null });
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(useStore.getState().problem).toBe(configProblemsSaid([problem]));
        expect(useStore.getState().problem).toContain("`coming_later`");
        expect(useStore.getState().settings).not.toBeNull();
        disconnect();
    });
});

describe("what another Swarmed process writes", () => {
    const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

    it("has the window read the tree again, and is kept in no transcript", async () => {
        let heard: (event: SessionEvent) => void = () => {};
        let refreshes = 0;
        const base = createMockApi();
        const api: Api = {
            ...base,
            overview: async () => {
                refreshes += 1;
                return base.overview();
            },
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await settle();
        const before = refreshes;
        heard(published(0, { type: "tree_changed" }));
        expect(refreshes).toBe(before + 1);
        expect(useStore.getState().events[0]).toBeUndefined();
        disconnect();
    });

    it("has the configuration read again, and keeps what did not change as it was", async () => {
        let heard: (event: SessionEvent) => void = () => {};
        let problems = ["settings.toml: `later` is not something this version knows."];
        const base = createMockApi();
        const api: Api = {
            ...base,
            configProblems: async () => problems,
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        useStore.setState({ problem: null, settings: null, terminalConfig: null });
        const disconnect = connect(api);
        await settle();
        const { settings, terminalConfig, actionsChanged } = useStore.getState();
        expect(settings).not.toBeNull();
        // Seen and put away: the same problems are not said again.
        useStore.getState().dismissProblem();

        heard(published(0, { type: "config_changed", kind: "file" }));
        await settle();
        expect(useStore.getState().settings).toBe(settings);
        expect(useStore.getState().terminalConfig).toBe(terminalConfig);
        expect(useStore.getState().actionsChanged).toBe(actionsChanged + 1);
        expect(useStore.getState().problem).toBeNull();
        expect(useStore.getState().events[0]).toBeUndefined();

        problems = ["agents.toml: `soon` is not something this version knows."];
        heard(published(0, { type: "config_changed", kind: "file" }));
        await settle();
        expect(useStore.getState().problem).toContain("`soon`");
        disconnect();
    });
});

describe("a task removed by itself", () => {
    it("is said on the problem line, and a second one under the first", async () => {
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...createMockApi(),
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        useStore.setState({ problem: null });

        const removed = (task: string, notes: string[]): AgentEvent => ({
            type: "task_removed",
            project: "demo",
            task,
            days: 30,
            notes,
        });
        heard(published(0, removed("one", [])));
        expect(useStore.getState().problem).toBe("Removed demo / one, put away for 30 days");
        heard(published(0, removed("two", ["kept the branch two"])));
        expect(useStore.getState().problem).toBe(
            "Removed demo / one, put away for 30 days\n" +
                "Removed demo / two, put away for 30 days, though not everything went as set up: " +
                "kept the branch two",
        );
        expect(useStore.getState().events[0]).toBeUndefined();
        disconnect();
    });

    it("forgets what the window kept of the task, and leaves its session on screen", async () => {
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...createMockApi(),
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        const project = useStore.getState().projects.find((p) => p.tasks.length > 1);
        const [gone, stays] = project?.tasks ?? [];
        const session = gone?.sessions[0];
        if (!(project && gone && stays && session)) {
            throw new Error("the sample has a repository with two tasks and a session");
        }
        useStore.setState({
            problem: null,
            selectedSessionId: session.id,
            panes: [session.id],
            commitDrafts: { [gone.id]: "Fix the redirect loop", [stays.id]: "Export" },
        });

        heard(
            published(0, {
                type: "task_removed",
                project: project.name,
                task: gone.name,
                days: 30,
                notes: [],
            }),
        );
        const state = useStore.getState();
        expect(state.commitDrafts).toEqual({ [stays.id]: "Export" });
        expect(state.selectedSessionId).toBeNull();
        expect(state.draftProject).toBe(project.name);
        expect(state.problem).toBe(`Removed ${project.name} / ${gone.name}, put away for 30 days`);
        disconnect();
    });

    it("has a click on its notice open no session", async () => {
        let clicked: (sessionId: number) => void = () => {};
        const api: Api = {
            ...createMockApi(),
            onNoticeOpened: async (listener) => {
                clicked = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        useStore.setState({ selectedSessionId: null });
        clicked(0);
        expect(useStore.getState().selectedSessionId).toBeNull();
        disconnect();
    });
});

describe("the account's usage", () => {
    const usage = (used: number): AccountUsage => ({
        windows: [
            {
                kind: "seven_day",
                name: "weekly",
                used,
                resets_at: null,
                status: "allowed",
                heard_at: 100,
                asked: false,
            },
        ],
        extra: null,
        billed: null,
        pays: null,
    });
    const read: UsageOfAccount[] = [
        { agent: "claude", account: null, usage: usage(0.4) },
        { agent: "claude", account: "work", usage: usage(0.1) },
        { agent: "codex", account: null, usage: usage(0.2) },
    ];
    const of = (agent: string, account: string | null = null) =>
        usageOf(useStore.getState().accountUsages, agent, account);

    it("is read once connected, and follows what any session hears, for every session", async () => {
        let heard: (event: SessionEvent) => void = () => {};
        let refreshes = 0;
        const base = createMockApi();
        const api: Api = {
            ...base,
            accountUsages: async () => read,
            overview: async () => {
                refreshes += 1;
                return base.overview();
            },
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        useStore.setState({ accountUsages: null });
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(of("claude")).toEqual(usage(0.4));
        expect(of("claude", "work")).toEqual(usage(0.1));
        const before = refreshes;

        // One from before there were accounts names none: the main account's.
        heard(published(0, { type: "account_usage", usage: usage(0.88) }));
        expect(of("claude")).toEqual(usage(0.88));
        expect(of("claude", "work")).toEqual(usage(0.1));
        expect(of("codex")).toEqual(usage(0.2));
        // Each account's is filed under it, and leaves the others' alone.
        heard(published(0, { type: "account_usage", usage: usage(0.5), account: "work" }));
        expect(of("claude", "work")).toEqual(usage(0.5));
        expect(of("claude")).toEqual(usage(0.88));
        heard(published(0, { type: "account_usage", usage: usage(0.3), account: null }));
        expect(of("claude")).toEqual(usage(0.3));
        heard(published(0, { type: "agent_usage", agent: "codex", usage: usage(0.63) }));
        expect(of("codex")).toEqual(usage(0.63));
        expect(of("claude")).toEqual(usage(0.3));
        // It belongs to no session: nothing is read again for it, and no transcript holds it.
        expect(refreshes).toBe(before);
        expect(useStore.getState().events[0]).toBeUndefined();
        disconnect();
    });

    it("is not put back by a read that an event overtook", async () => {
        let heard: (event: SessionEvent) => void = () => {};
        let answer: (usage: UsageOfAccount[]) => void = () => {};
        const api: Api = {
            ...createMockApi(),
            accountUsages: () => new Promise((resolve) => (answer = resolve)),
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        useStore.setState({ accountUsages: null });
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        heard(published(0, { type: "account_usage", usage: usage(0.88), account: "work" }));
        answer(read);
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(of("claude", "work")).toEqual(usage(0.88));
        expect(of("claude")).toEqual(usage(0.4));
        expect(of("codex")).toEqual(usage(0.2));
        disconnect();
    });
});

describe("the queue of waiting messages", () => {
    it("is kept beside the transcript and follows the core's events", () => {
        useStore.setState({ events: { 1: [text("a")] }, queues: {} });
        const waiting = [{ id: 7, text: "next" }];
        useStore.getState().apply(published(1, { type: "queue", messages: waiting }));
        expect(useStore.getState().queues[1]).toEqual(waiting);
        expect(useStore.getState().events[1]).toEqual([text("a")]);
    });

    it("follows the mock through a rewrite and an emptying, as it would the core", async () => {
        const api = createMockApi();
        const disconnect = connect(api);
        const queued = () => useStore.getState().queues[3]?.map((message) => message.text);
        const [first] = await api.sessionEnqueue(3, "1st");
        await api.sessionEnqueue(3, "second");
        expect(queued()).toEqual(["1st", "second"]);
        await api.sessionQueueEdit(3, first?.id ?? 0, "first");
        expect(queued()).toEqual(["first", "second"]);
        await api.sessionQueueEdit(3, first?.id ?? 0, " ");
        expect(queued()).toEqual(["second"]);
        disconnect();
    });
});

describe("answers half given, and edits of waiting messages", () => {
    const QUESTIONS = [{ question: "Which one?", header: "", options: [], multi: false }];
    const given = typeOwn(QUESTIONS, unanswered(QUESTIONS), "this one");
    const draft = { ...NO_DRAFT, text: "changed" };
    const held = () => {
        const { halfAnswers, queueEdits } = useStore.getState();
        return [Object.keys(halfAnswers), Object.keys(queueEdits)];
    };
    beforeEach(() => useStore.setState({ halfAnswers: {}, queueEdits: {} }));

    it("go with their session, closed or deleted", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        for (const id of [3, 4, 5]) {
            useStore.getState().holdAnswer(id, "q1", given);
            useStore.getState().openQueueEdit(id, 7, draft);
        }
        await useStore.getState().deleteSession(api, 4);
        expect(held()).toEqual([
            ["3", "5"],
            ["3", "5"],
        ]);
        await useStore.getState().close(api, 5, false);
        expect(held()).toEqual([["3"], ["3"]]);
    });

    it("go once the question is answered, and the message has left the queue", () => {
        const request: AgentEvent = {
            type: "permission_request",
            request_id: "q1",
            tool_name: "AskUserQuestion",
            input: { questions: [{ question: "Which one?", header: "", options: [] }] },
            description: null,
        };
        useStore.setState({ events: { 4: [request] }, queues: { 4: [{ id: 7, text: "next" }] } });
        useStore.getState().holdAnswer(4, "q1", given);
        useStore.getState().openQueueEdit(4, 7, draft);
        useStore.getState().apply(published(4, text("Meanwhile.")));
        expect(held()).toEqual([["4"], ["4"]]);
        useStore
            .getState()
            .apply(published(4, { type: "permission_answered", request_id: "q1", allowed: true }));
        useStore.getState().apply(published(4, { type: "queue", messages: [] }));
        expect(held()).toEqual([[], []]);
    });

    it("take nothing into an edit that is closed, as an image pasted late", () => {
        useStore.getState().openQueueEdit(4, 7, draft);
        useStore.getState().editQueued(4, 7, null);
        useStore.getState().editQueued(4, 7, draft);
        expect(held()).toEqual([[], []]);
    });
});

describe("opening a session", () => {
    it("marks its unread answer as read, here and in the app", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const unread = () =>
            useStore
                .getState()
                .projects.flatMap((project) => project.tasks)
                .flatMap((task) => task.sessions)
                .find((session) => session.id === 5)?.unread;
        expect(unread()).toBe(true);
        await useStore.getState().open(api, 5);
        expect(unread()).toBe(false);
        const stored = (await api.overview())
            .flatMap((project) => project.tasks)
            .flatMap((task) => task.sessions)
            .find((session) => session.id === 5);
        expect(stored?.unread).toBe(false);
    });
});

describe("a folded task", () => {
    const stored = new Map<string, string>();
    const remembered = () => stored.get("swarmed.folded-tasks");
    beforeEach(() => {
        stored.clear();
        vi.stubGlobal("localStorage", {
            getItem: (key: string) => stored.get(key) ?? null,
            setItem: (key: string, value: string) => stored.set(key, value),
        });
        useStore.setState({ foldedTasks: [] });
    });
    afterEach(() => vi.unstubAllGlobals());

    it("folds and unfolds by id, and is remembered on this machine", () => {
        useStore.getState().toggleTaskFolded(4);
        useStore.getState().toggleTaskFolded(1);
        expect(useStore.getState().foldedTasks).toEqual([4, 1]);
        expect(remembered()).toBe("[4,1]");
        useStore.getState().toggleTaskFolded(4);
        expect(remembered()).toBe("[1]");
    });

    it("unfolds when one of its sessions is opened, from wherever that was", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ foldedTasks: [1, 4] });
        await useStore.getState().open(api, 5);
        expect(useStore.getState().foldedTasks).toEqual([1]);
        expect(remembered()).toBe("[1]");
    });

    it("stays folded over the session on screen when that one is only read again", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 5);
        // Folded by the user with its session open, then read again after events were missed.
        useStore.setState({ foldedTasks: [4] });
        await useStore.getState().open(api, 5);
        expect(useStore.getState().foldedTasks).toEqual([4]);
    });

    it("unfolds when a session is started in it", async () => {
        await useStore.getState().refresh(moduleApi);
        useStore.setState({ foldedTasks: [4] });
        await newSession("bonsai-lint", "rust-support");
        expect(useStore.getState().selectedSessionId).not.toBeNull();
        expect(useStore.getState().foldedTasks).toEqual([]);
    });

    it("is forgotten with its task, removed here or anywhere else", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ foldedTasks: [1, 2, 4] });
        useStore.getState().forgetTasks([4]);
        expect(useStore.getState().foldedTasks).toEqual([1, 2]);

        // Removed from another window or the command line: the tree read again lacks it.
        await api.taskRemove("storefront", "fix-login-redirect", true);
        await useStore.getState().refresh(api);
        expect(useStore.getState().foldedTasks).toEqual([2]);
        expect(remembered()).toBe("[2]");
    });

    it("folds by itself when its last open session is closed or deleted here", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        // fix-login-redirect (1) has sessions 1 and 2, dark-mode (6) has session 7 alone.
        await useStore.getState().close(api, 1, false);
        expect(useStore.getState().foldedTasks).toEqual([]);
        await useStore.getState().close(api, 2, false);
        expect(useStore.getState().foldedTasks).toEqual([1]);
        expect(remembered()).toBe("[1]");
        await useStore.getState().deleteSession(api, 7);
        expect(useStore.getState().foldedTasks).toEqual([1, 6]);

        // Unfolded by the user, it stays so as the tree is read again.
        useStore.getState().toggleTaskFolded(1);
        await useStore.getState().refresh(api);
        expect(useStore.getState().foldedTasks).toEqual([6]);
    });

    it("folds by itself when its last open session goes from another window", async () => {
        const base = createMockApi();
        let heard: (event: SessionEvent) => void = () => {};
        const api: Api = {
            ...base,
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await useStore.getState().refresh(api);
        useStore.setState({ foldedTasks: [] });
        // rule-docs (8) has session 13 alone; invoice-export (2) has sessions 3 and 8.
        await base.sessionClose(13, false);
        heard(published(13, { type: "closed" }));
        expect(useStore.getState().foldedTasks).toEqual([8]);
        await base.sessionDelete(3);
        heard(published(3, { type: "deleted" }));
        await base.sessionDelete(8);
        heard(published(8, { type: "deleted" }));
        expect(useStore.getState().foldedTasks).toEqual([8, 2]);
        disconnect();
    });

    it("folds every task left with no open session when a session is closed with its workers", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ foldedTasks: [] });
        // The rule-engine (7) planner, 9, with those working for it there and in rule-docs (8).
        await useStore.getState().close(api, 9, true);
        // In the order their sessions were closed, the workers first.
        expect(useStore.getState().foldedTasks).toEqual([8, 7]);
    });

    it("folds by itself when a tree read finds its last open session gone", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({ foldedTasks: [] });
        // Closed by the command line, which only says that the tree changed.
        await api.sessionClose(7, false);
        await useStore.getState().refresh(api);
        expect(useStore.getState().foldedTasks).toEqual([6]);
    });
});

describe("setting up an agent", () => {
    it("tells the menus to read the agents again", () => {
        const before = useStore.getState().agentsVersion;
        useStore.getState().agentsChanged();
        expect(useStore.getState().agentsVersion).toBe(before + 1);
    });
});

describe("the settings", () => {
    it("open on the part asked for, and otherwise where they were last", () => {
        useStore.getState().showSettings(true, "shortcuts");
        expect(useStore.getState().settingsTab).toBe("shortcuts");
        useStore.getState().showSettings(false);
        useStore.getState().showSettings(true);
        expect(useStore.getState()).toMatchObject({ settingsOpen: true, settingsTab: "shortcuts" });
        useStore.getState().showSettings(false, "appearance");
    });

    it("open on the part of a tab asked for, and keep each tab's own", () => {
        const { showSettings } = useStore.getState();
        showSettings(true, "sessions", "devices");
        showSettings(true, "usage", "disk");
        showSettings(true, "sessions");
        expect(useStore.getState()).toMatchObject({
            settingsTab: "sessions",
            settingsParts: { sessions: "devices", usage: "disk" },
        });
        showSettings(false, "appearance");
        useStore.setState({ settingsParts: {} });
    });
});

describe("closed sessions", () => {
    it("are counted on their task, listed, and come back when reopened", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().close(api, 3, false);
        const task = () =>
            useStore
                .getState()
                .projects.flatMap((project) => project.tasks)
                .find((candidate) => candidate.name === "invoice-export");
        expect(task()?.closed).toBe(1);
        expect(task()?.sessions.map((session) => session.id)).toEqual([8]);
        const closed = await api.sessionsClosed("storefront", "invoice-export");
        expect(closed.map((session) => session.id)).toEqual([3]);

        await api.sessionReopen(3);
        await useStore.getState().refresh(api);
        expect(task()?.closed).toBe(0);
        expect(task()?.sessions.map((session) => session.id)).toEqual([3, 8]);
    });
});

describe("the sheet that tidies a session", () => {
    it("goes as its session is closed, here or elsewhere, or as its task goes", async () => {
        const api = createMockApi();
        const { refresh, askToTidy, close, forgetTasks } = useStore.getState();
        const tidying = () => useStore.getState().tidying;
        await refresh(api);
        askToTidy({ open: 3 });
        await refresh(api);
        expect(tidying()).toEqual({ open: 3 });
        await close(api, 3, false);
        expect(tidying()).toBeNull();
        askToTidy({ open: 8 });
        await api.sessionClose(8, false);
        await refresh(api);
        expect(tidying()).toBeNull();
        askToTidy({ open: 13 });
        forgetTasks([8]);
        expect(tidying()).toBeNull();
    });

    it("makes way for the question whether to close its session in one step", () => {
        const { askToTidy, askToClose } = useStore.getState();
        askToTidy({ open: 3 });
        const steps: unknown[] = [];
        const stop = useStore.subscribe(({ tidying, closing }) => steps.push([tidying, closing]));
        askToClose(3);
        stop();
        expect(steps).toEqual([[null, 3]]);
        askToClose(null);
    });

    it("of a closed one goes as that is opened again", async () => {
        const api = createMockApi();
        const { refresh, askToTidy, close } = useStore.getState();
        await refresh(api);
        await close(api, 3, false);
        const [closed] = await api.sessionsClosed("storefront", "invoice-export");
        if (closed === undefined) {
            throw new Error("none is closed");
        }
        askToTidy({ closed });
        await refresh(api);
        expect(useStore.getState().tidying).toEqual({ closed });
        await api.sessionReopen(3);
        await refresh(api);
        expect(useStore.getState().tidying).toBeNull();
    });
});

describe("the question whether to close a session", () => {
    it("is not asked again as one closed meanwhile is opened again", async () => {
        const api = createMockApi();
        const { refresh, askToClose } = useStore.getState();
        await refresh(api);
        askToClose(3);
        await refresh(api);
        expect(useStore.getState().closing).toBe(3);
        await api.sessionClose(3, false);
        await refresh(api);
        await api.sessionReopen(3);
        await refresh(api);
        expect(useStore.getState().closing).toBeNull();
    });
});

describe("runInTerminal", () => {
    it("shows the terminal and hands the command over once, to the session it is for", () => {
        useStore.setState({ terminalsOpen: [], terminalCommand: null });
        useStore.getState().runInTerminal(7, "make test");
        expect(useStore.getState().terminalsOpen).toEqual([7]);
        // Another session's terminal leaves it waiting.
        expect(useStore.getState().takeTerminalCommand(8)).toBeNull();
        expect(useStore.getState().takeTerminalCommand(7)).toBe("make test");
        // Asked again, as an effect that runs twice does: nothing left to type.
        expect(useStore.getState().takeTerminalCommand(7)).toBeNull();
    });

    it("shows the shell in place of a Claude Code shown there, so the command runs at once", () => {
        useStore.setState({ terminalCommand: null, claudeTerminals: { 3: "vim", 7: "vim" } });
        useStore.getState().runInTerminal(7, "make deploy");
        // Left waiting behind Claude Code, it would run whenever the shell was next shown.
        expect(useStore.getState().claudeTerminals).toEqual({ 3: "vim" });
        expect(useStore.getState().takeTerminalCommand(7)).toBe("make deploy");
    });
});

describe("Claude Code opened in a session's terminal", () => {
    it("shows the terminal with it, for that session only, until the shell is shown again", () => {
        useStore.setState({ terminalsOpen: [], claudeTerminals: { 3: "vim" } });
        useStore.getState().openClaudeTerminal(7, "privacy-settings");
        expect(useStore.getState().terminalsOpen).toEqual([7]);
        expect(useStore.getState().claudeTerminals).toEqual({ 3: "vim", 7: "privacy-settings" });
        useStore.getState().leaveClaudeTerminal(7);
        expect(useStore.getState().claudeTerminals).toEqual({ 3: "vim" });
    });
});

describe("the removal dialog", () => {
    const words = wordsFor("colony");
    const target = { project: "storefront", task: "fix-login-redirect" };
    const shown = () => {
        const { projects, removals } = useStore.getState();
        const project = projects.find((one) => one.name === target.project);
        if (!project) {
            throw new Error("storefront is not in the tree");
        }
        return removalShown(target, project, words, removals);
    };
    /** The tree read again once the core archived the task, the first step of its removal. */
    const taskArchived = () =>
        useStore.setState((state) => ({
            projects: state.projects.map((project) => ({
                ...project,
                tasks: project.tasks.map((task) =>
                    task.name === target.task ? { ...task, archived: true } : task,
                ),
            })),
        }));

    beforeEach(() => {
        useStore.setState({ projects: sampleProjects(), removals: {} });
    });

    it("says what it said as the user confirmed while the tree changes, until the removal ends", () => {
        const said = shown();
        expect(said.what).toContain("the branch you/fix-login-redirect");
        useStore.getState().removalBegun(removalKey(target), said);

        taskArchived();
        expect(shown()).toEqual(said);

        useStore.getState().removalEnded(removalKey(target));
        expect(useStore.getState().removals).toEqual({});
        expect(shown().what).toContain("and so is its branch");
    });

    it("asks about a member's group task in its place, wherever the asking starts", () => {
        const projects = sampleProjects();
        const storefront = projects.find((one) => one.name === "storefront");
        const member = storefront?.tasks.find((one) => one.name === target.task);
        if (!(storefront && member)) {
            throw new Error("the sample has its task");
        }
        const own = { ...member, id: 9000, name: "checkout", group_task: null };
        const group: Project = { ...storefront, id: 900, name: "shop", group: true, tasks: [own] };
        member.group_task = own.id;
        useStore.setState({ projects: [...projects, group] });
        useStore.getState().askToRemove(target);
        expect(useStore.getState().removing).toEqual({ project: "shop", task: "checkout" });
        const other = { project: "storefront", task: "invoice-export" };
        useStore.getState().askToRemove(other);
        expect(useStore.getState().removing).toBe(other);
        useStore.getState().askToRemove(null);
        expect(useStore.getState().removing).toBeNull();
    });
});

describe("the menu bar", () => {
    beforeEach(() => {
        useStore.setState({ banner: null, settingsOpen: false, inboxOpen: false });
    });

    it("opens the About view, the shortcuts and the settings for its own items", () => {
        menuChosen("about");
        expect(useStore.getState().banner).toBe("about");
        menuChosen("shortcuts");
        expect(useStore.getState().banner).toBe("shortcuts");
        menuChosen("settings");
        expect(useStore.getState().settingsOpen).toBe(true);
    });

    it("shows New task for the menu bar icon's New task, as ⌘N does", () => {
        useStore.setState({ panes: [3, 4], selectedSessionId: 4, draftProject: "fsum" });
        menuChosen("new-task");
        expect(useStore.getState()).toMatchObject({
            panes: [],
            selectedSessionId: null,
            draftProject: null,
        });
    });

    it("opens the inbox for the menu bar icon's More, and leaves it open if it is", () => {
        menuChosen("inbox");
        expect(useStore.getState().inboxOpen).toBe(true);
        // Unlike ⌘I, which closes it again: the window was just brought forward to show it.
        menuChosen("inbox");
        expect(useStore.getState().inboxOpen).toBe(true);
    });

    it("does nothing for an item it does not know", () => {
        menuChosen("quit");
        expect(useStore.getState()).toMatchObject({
            banner: null,
            settingsOpen: false,
            inboxOpen: false,
        });
    });

    it("reads the installed version when it connects", async () => {
        useStore.setState({ version: null });
        const stop = connect(createMockApi());
        await expect.poll(() => useStore.getState().version).toBe("0.1.0");
        stop();
    });
});

describe("a picked element's token", () => {
    it("goes to the box of the session on screen, and to another's draft at its end", () => {
        useStore.setState({
            selectedSessionId: 4,
            panes: [4],
            terminalsOpen: [4],
            drafts: { 5: { text: "see", files: [], images: [] } },
        });
        const { placePick, takePick } = useStore.getState();
        placePick(4, "[Element 1: li]");
        // The box takes the terminal's place, to have the token put in.
        expect(useStore.getState().terminalsOpen).toEqual([]);
        expect(takePick(5)).toBeNull();
        expect(takePick(4)).toBe("[Element 1: li]");
        expect(takePick(4)).toBeNull();
        placePick(5, "[Element 2: a]");
        expect(useStore.getState().drafts[5]?.text).toBe("see [Element 2: a] ");
    });

    it("is no longer asked for once the Browser pane is closed", () => {
        const { toggleBrowser, askToPick } = useStore.getState();
        toggleBrowser(4, true);
        askToPick(true);
        toggleBrowser(4, true);
        expect(useStore.getState().pickAsked).toBe(true);
        toggleBrowser(4, false);
        expect(useStore.getState().pickAsked).toBe(false);
    });
});

describe("the Browser pane", () => {
    it("is open for the tasks it was opened in only, and goes with its task", () => {
        useStore.setState({ browserOpen: [] });
        const { toggleBrowser, askBrowser, forgetTasks } = useStore.getState();
        toggleBrowser(4);
        expect(useStore.getState().browserOpen).toEqual([4]);
        // An agent of another task asking to show its browser opens that task's pane.
        askBrowser({ task: 7, tab: "T1" });
        expect(useStore.getState().browserOpen).toEqual([4, 7]);
        toggleBrowser(4);
        expect(useStore.getState().browserOpen).toEqual([7]);
        forgetTasks([7]);
        expect(useStore.getState().browserOpen).toEqual([]);
    });
});

describe("the Device pane", () => {
    it("is open for the tasks it was opened in only, apart from the browser's", () => {
        useStore.setState({ devicePaneOpen: [], browserOpen: [] });
        const { toggleDevicePane, forgetTasks } = useStore.getState();
        toggleDevicePane(4);
        toggleDevicePane(7, true);
        toggleDevicePane(7, true);
        expect(useStore.getState().devicePaneOpen).toEqual([4, 7]);
        expect(useStore.getState().browserOpen).toEqual([]);
        toggleDevicePane(4);
        expect(useStore.getState().devicePaneOpen).toEqual([7]);
        forgetTasks([7]);
        expect(useStore.getState().devicePaneOpen).toEqual([]);
    });

    it("goes with a task the tree no longer lists", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        const listed = useStore.getState().projects.flatMap((project) => project.tasks);
        const kept = listed.find((task) => !task.archived)?.id ?? -1;
        useStore.setState({ devicePaneOpen: [kept, 9_999] });
        await useStore.getState().refresh(api);
        expect(useStore.getState().devicePaneOpen).toEqual([kept]);
    });
});

describe("a device started from the window", () => {
    afterEach(() => vi.useRealTimers());

    /** The sample read, with nothing under way; and the id of a task with no device running. */
    async function sample(api: Api) {
        useStore.setState({ devicesStarting: {} });
        await useStore.getState().refresh(api);
        const tasks = useStore.getState().projects.flatMap((project) => project.tasks);
        return tasks.find((task) => task.name === "rule-engine")?.id ?? -1;
    }

    it("is under way from the press until a tree read shows it, then drawn from its record", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const task = await sample(api);
        const devices = () => {
            const tasks = useStore.getState().projects.flatMap((project) => project.tasks);
            return tasks.find((one) => one.id === task)?.devices ?? [];
        };
        const opened = useStore.getState().openDevice(api, task, "android");
        expect(useStore.getState().devicesStarting).toEqual({ [task]: ["android"] });
        expect(devices()).toEqual([]);

        // The tree read shows it being made, booting: its record takes over.
        await useStore.getState().refresh(api);
        expect(useStore.getState().devicesStarting).toEqual({});
        expect(devices()).toEqual([{ platform: "android", ready: false, windowed: false }]);
        await vi.advanceTimersByTimeAsync(MADE_IN + BOOTS_IN);
        await opened;
        expect(useStore.getState().problem).toBeNull();
    });

    it("says nothing of a start refused as it was stopped from here while made", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const task = await sample(api);
        const opened = useStore.getState().openDevice(api, task, "ios");
        await vi.advanceTimersByTimeAsync(MADE_IN / 2);
        await useStore.getState().stopDevice(api, task, "ios");
        await vi.advanceTimersByTimeAsync(MADE_IN);
        await opened;
        expect(useStore.getState().problem).toBeNull();
        expect(useStore.getState().devicesStarting).toEqual({});

        // Stopped from elsewhere, the refusal is said.
        const again = useStore.getState().openDevice(api, task, "ios");
        await vi.advanceTimersByTimeAsync(MADE_IN / 2);
        await api.deviceStop(task, "ios");
        await vi.advanceTimersByTimeAsync(MADE_IN);
        await again;
        expect(useStore.getState().problem).toContain("it was stopped while it was made");
    });

    it("asks once while under way, and goes with a refusal, which is said", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const task = await sample(api);
        const asked = vi.spyOn(api, "deviceOpen");
        const opened = useStore.getState().openDevice(api, task, "ios");
        await useStore.getState().openDevice(api, task, "ios");
        expect(asked).toHaveBeenCalledTimes(1);
        await vi.advanceTimersByTimeAsync(MADE_IN + BOOTS_IN);
        await opened;

        const settings = await api.settings();
        await api.setSettings({ ...settings, android_avd: "" });
        await useStore.getState().openDevice(api, task, "android");
        expect(useStore.getState().devicesStarting).toEqual({});
        expect(useStore.getState().problem).toContain("no device is picked for it");
    });

    it("is forgotten with its task, removed here or anywhere else", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const task = await sample(api);
        void useStore.getState().openDevice(api, task, "android");
        useStore.getState().forgetTasks([task]);
        expect(useStore.getState().devicesStarting).toEqual({});

        useStore.setState({ devicesStarting: { [task]: ["ios"], 9999: ["android"] } });
        await useStore.getState().refresh(api);
        expect(useStore.getState().devicesStarting).toEqual({ [task]: ["ios"] });
        await vi.advanceTimersByTimeAsync(MADE_IN + BOOTS_IN);
    });
});

describe("a snoozed session", () => {
    beforeEach(() => {
        vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => undefined });
        useStore.setState({ foldedTasks: [], snoozedShown: [], snoozing: null });
    });
    afterEach(() => {
        vi.restoreAllMocks();
        vi.unstubAllGlobals();
    });
    const inSeconds = (seconds: number) => Math.floor(Date.now() / 1000) + seconds;
    const session = (id: number) => findSession(useStore.getState().projects, id);
    const folded = () => useStore.getState().foldedTasks;
    /** Moves the clock the snoozes are looked at by on `by` milliseconds from now. */
    const later = (by: number) => {
        const now = Date.now() + by;
        vi.spyOn(Date, "now").mockReturnValue(now);
    };

    it("folds its task as the last awake one, and stays unfolded once the user unfolds it", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        // rule-docs (8) has session 13 alone.
        await api.sessionSnooze(13, inSeconds(3600));
        await useStore.getState().refresh(api);
        expect(folded()).toEqual([8]);
        useStore.getState().toggleTaskFolded(8);
        await useStore.getState().refresh(api);
        expect(folded()).toEqual([]);
    });

    it("wakes on time with nothing read: its task unfolds, and an unread one is in the inbox", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        // The sample's session 5, unread, is snoozed for a minute; its task folded by the user.
        const { snoozeNow, projects } = useStore.getState();
        expect(inbox(projects, snoozeNow).map((item) => item.session.id)).not.toContain(5);
        useStore.setState({ foldedTasks: [4, 1] });
        later(61_000);
        useStore.getState().wakeDue();
        const state = useStore.getState();
        expect(state.foldedTasks).toEqual([1]);
        expect(inbox(state.projects, state.snoozeNow)).toContainEqual(
            expect.objectContaining({
                kind: "unread",
                session: expect.objectContaining({ id: 5 }),
            }),
        );
    });

    it("wakes early on a permission request, and its task unfolds", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await api.sessionSnooze(13, inSeconds(3600));
        await useStore.getState().refresh(api);
        expect(folded()).toEqual([8]);
        useStore.getState().apply({
            session_id: 13,
            status: "waiting",
            event: {
                type: "permission_request",
                request_id: "r",
                tool_name: "Bash",
                input: {},
                description: null,
            },
        });
        expect(session(13)?.snoozed_until).toBeNull();
        expect(folded()).toEqual([]);
    });

    it("opened, has its task and its Snoozed fold unfolded", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await api.sessionSnooze(13, inSeconds(3600));
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 13);
        expect(folded()).toEqual([]);
        expect(useStore.getState().snoozedShown).toEqual([8]);
        // An awake one opens nothing of the kind.
        await useStore.getState().open(api, 3);
        expect(useStore.getState().snoozedShown).toEqual([8]);
    });

    it("folds its task when the last awake one is closed", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        // invoice-export (2) has sessions 3 and 8.
        await api.sessionSnooze(3, inSeconds(3600));
        await useStore.getState().refresh(api);
        expect(folded()).toEqual([]);
        await useStore.getState().close(api, 8, false);
        expect(folded()).toEqual([2]);
    });

    it("wakes from its fold's button: the core is asked with no time, and the tree read again", async () => {
        await useStore.getState().refresh(moduleApi);
        await moduleApi.sessionSnooze(13, inSeconds(3600));
        await useStore.getState().refresh(moduleApi);
        expect(session(13)?.snoozed_until).not.toBeNull();
        const asked = vi.spyOn(moduleApi, "sessionSnooze");
        await snoozeSession(13, null);
        expect(asked).toHaveBeenCalledWith(13, null);
        expect(session(13)?.snoozed_until).toBeNull();
    });

    it("is forgotten with its task and its session: the fold and the dialog", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.getState().toggleSnoozedShown(8);
        useStore.getState().askToSnooze(13);
        expect(useStore.getState().snoozing).toBe(13);
        useStore.getState().forgetTasks([8]);
        expect(useStore.getState().snoozedShown).toEqual([]);
        expect(useStore.getState().snoozing).toBeNull();
        useStore.getState().askToSnooze(3);
        await useStore.getState().close(api, 3, false);
        expect(useStore.getState().snoozing).toBeNull();
    });
});

describe("schedules", () => {
    const listening = () => {
        const counts = { schedules: 0, settings: 0 };
        let heard: (event: SessionEvent) => void = () => {};
        const base = createMockApi();
        const api: Api = {
            ...base,
            schedules: async () => {
                counts.schedules += 1;
                return base.schedules();
            },
            settings: async () => {
                counts.settings += 1;
                return base.settings();
            },
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        return { api, counts, hear: (event: SessionEvent) => heard(event) };
    };
    const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

    it("are read again on a change of them only once read, and nothing else is", async () => {
        const { api, counts, hear } = listening();
        useStore.setState({ schedules: null });
        const disconnect = connect(api);
        await settle();
        const settings = counts.settings;
        hear(published(0, { type: "config_changed", kind: "schedule" }));
        await settle();
        // Nothing shows them before the list is opened.
        expect(counts.schedules).toBe(0);

        await useStore.getState().readSchedules(api);
        hear(published(0, { type: "config_changed", kind: "schedule" }));
        await settle();
        expect(counts.schedules).toBe(2);
        expect(counts.settings).toBe(settings);
        expect(useStore.getState().schedules?.length).toBeGreaterThan(0);
        expect(useStore.getState().events[0]).toBeUndefined();
        disconnect();
    });

    it("leave the configuration alone when an account's models change: the agents are read", async () => {
        const { api, counts, hear } = listening();
        const disconnect = connect(api);
        await settle();
        const settings = counts.settings;
        const agents = useStore.getState().agentsVersion;
        hear(published(0, { type: "config_changed", kind: "models" }));
        await settle();
        // Every menu of models reads the agents again, and nothing else is read.
        expect(useStore.getState().agentsVersion).toBe(agents + 1);
        expect(counts.settings).toBe(settings);
        expect(counts.schedules).toBe(0);
        expect(useStore.getState().events[0]).toBeUndefined();
        disconnect();
    });

    it("take a late answer only if none asked for later was taken", async () => {
        const { api } = listening();
        const list = await api.schedules();
        let answerFirst: (value: typeof list) => void = () => {};
        const first = new Promise<typeof list>((resolve) => {
            answerFirst = resolve;
        });
        const reading = useStore.getState().readSchedules(api, first);
        await useStore.getState().readSchedules(api, Promise.resolve(list.slice(1)));
        answerFirst(list);
        await reading;
        expect(useStore.getState().schedules).toEqual(list.slice(1));
    });

    /** Connects, in `style`, with nothing on the problem line; what hears, and the way back. */
    async function heardIn(style: Style) {
        const { api, hear } = listening();
        const disconnect = connect(api);
        await settle();
        const settings = useStore.getState().settings;
        if (settings === null) {
            throw new Error("the settings were read");
        }
        useStore.setState({ problem: null, settings: { ...settings, style } });
        return {
            hear,
            done: () => {
                useStore.setState({ settings });
                disconnect();
            },
        };
    }

    it("say on the problem line that one was paused, and why", async () => {
        const { hear, done } = await heardIn("plain");
        const why = "Its session is closed";
        hear(published(0, { type: "schedule_paused", schedule: 3, why, kind: "session_closed" }));
        expect(useStore.getState().problem).toBe("A schedule was paused: Its session is closed.");
        expect(useStore.getState().events[0]).toBeUndefined();
        done();
    });

    it("say why one was paused in the user's style, as its kind says", async () => {
        const { hear, done } = await heardIn("colony");
        const why = "Its session is closed";
        hear(published(0, { type: "watch_paused", watch: 2, why, kind: "session_closed" }));
        expect(useStore.getState().problem).toBe("A watch was paused: Its spawn is closed.");
        done();
    });
});

describe("a clean-up", () => {
    const run = (extra: Partial<CleanupRun>): CleanupRun => ({
        kind: "put_away",
        began: 1000,
        total: 2,
        finished: 0,
        current: null,
        cleaned: { deleted: [], kept: [], notes: [] },
        ended: false,
        failed: null,
        ...extra,
    });

    beforeEach(() => useStore.setState({ cleaning: null }));

    it("is followed as heard, and an answer older than what was heard is not taken", async () => {
        let heard: (event: SessionEvent) => void = () => {};
        let answer: (run: CleanupRun | null) => void = () => {};
        const api: Api = {
            ...createMockApi(),
            cleanupRun: () => new Promise((resolve) => (answer = resolve)),
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));

        const asking = useStore.getState().readCleaning(api);
        const going = run({ finished: 1, current: "demo:two" });
        heard(published(0, { type: "cleanup", run: going }));
        expect(useStore.getState().cleaning).toEqual(going);
        answer(run({ finished: 1 }));
        await asking;
        expect(useStore.getState().cleaning).toEqual(going);
        const ended = run({ finished: 2, ended: true });
        heard(published(0, { type: "cleanup", run: ended }));
        expect(useStore.getState().cleaning).toEqual(ended);
        expect(useStore.getState().events[0]).toBeUndefined();
        disconnect();
    });

    it("that is refused says so, unless one is under way already", async () => {
        const refusing = (now: CleanupRun | null): Api => ({
            ...createMockApi(),
            cleanupClean: async () => {
                throw new Error("a clean-up is under way already: wait for it to end");
            },
            cleanupRun: async () => now,
        });
        const ask = { kind: "branches" as const, items: [], keys: ["demo:x"], atRisk: [] };

        await useStore.getState().cleanUp(refusing(null), ask);
        expect(useStore.getState().cleaning).toMatchObject({
            kind: "branches",
            ended: true,
            failed: "a clean-up is under way already: wait for it to end",
        });

        const underWay = run({ began: Date.now() + 1000 });
        await useStore.getState().cleanUp(refusing(underWay), ask);
        expect(useStore.getState().cleaning).toEqual(underWay);
    });
});

describe("the game on New brood", () => {
    it("starts folded, and stays as it is set until set again", () => {
        expect(useStore.getInitialState().gameOpen).toBe(false);
        useStore.getState().setGameOpen(true);
        expect(useStore.getState().gameOpen).toBe(true);
        useStore.getState().setGameOpen(false);
        expect(useStore.getState().gameOpen).toBe(false);
    });

    it("is kept in memory only", () => {
        const setItem = vi.fn();
        vi.stubGlobal("localStorage", { getItem: () => null, setItem });
        useStore.getState().setGameOpen(true);
        useStore.getState().setGameOpen(false);
        expect(setItem).not.toHaveBeenCalled();
        vi.unstubAllGlobals();
    });
});

describe("a session in a window of its own, from the main window", () => {
    const draft = { text: "half a thought", files: [], images: [] };
    beforeEach(() => useStore.setState({ drafts: {} }));
    const centre = () => {
        const { panes, selectedSessionId, windowed } = useStore.getState();
        return { panes, selectedSessionId, windowed };
    };
    /** Sessions 3 and 4 side by side, 4 focused, with something typed in 4's box. */
    const split = async (api: Api) => {
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 4);
        useStore.getState().editDraft(4, draft);
    };

    it("pops out of its pane with its draft, which leaves this window", async () => {
        const api = createMockApi();
        const opened = vi.spyOn(api, "sessionWindowOpen").mockResolvedValue(true);
        await split(api);
        await useStore.getState().popOut(api, 4);
        expect(opened).toHaveBeenCalledWith(4, draft);
        expect(centre()).toEqual({ panes: [3], selectedSessionId: 3, windowed: [4] });
        expect(useStore.getState().drafts[4]).toBeUndefined();
    });

    it("leaves the new task of its repository when it was alone on screen", async () => {
        const api = createMockApi();
        vi.spyOn(api, "sessionWindowOpen").mockResolvedValue(true);
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 4);
        const { projects } = useStore.getState();
        const session = findSession(projects, 4);
        const home = session && findSessionHome(projects, session);
        await useStore.getState().popOut(api, 4);
        expect(centre()).toEqual({ panes: [], selectedSessionId: null, windowed: [4] });
        expect(useStore.getState().draftProject).toBe(home?.project.name);
    });

    it("keeps its draft here when its window was there already, which takes none", async () => {
        const api = createMockApi();
        vi.spyOn(api, "sessionWindowOpen").mockResolvedValue(false);
        await split(api);
        await useStore.getState().popOut(api, 4);
        expect(useStore.getState().drafts[4]).toEqual(draft);
    });

    it("is back on screen here with its draft when its window cannot open", async () => {
        const api = createMockApi();
        vi.spyOn(api, "sessionWindowOpen").mockRejectedValue("no window");
        await split(api);
        await useStore.getState().popOut(api, 4);
        expect(centre()).toEqual({ panes: [4], selectedSessionId: 4, windowed: [] });
        expect(useStore.getState().drafts[4]).toEqual(draft);
        expect(useStore.getState().problem).toContain("no window");
    });

    it("has its window brought forward when chosen, and never enters a pane", async () => {
        const api = createMockApi();
        vi.spyOn(api, "sessionWindowOpen").mockResolvedValue(true);
        const forward = vi.spyOn(api, "sessionWindowForward").mockResolvedValue(true);
        await split(api);
        await useStore.getState().popOut(api, 4);
        await useStore.getState().open(api, 4);
        await useStore.getState().openBeside(api, 4);
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(forward).toHaveBeenCalledTimes(2);
        expect(forward).toHaveBeenCalledWith(4);
        expect(centre()).toEqual({ panes: [3], selectedSessionId: 3, windowed: [4] });
    });

    it("opens in a pane when chosen if its window went unheard, and opens no window", async () => {
        const api = createMockApi();
        const opened = vi.spyOn(api, "sessionWindowOpen").mockResolvedValue(true);
        vi.spyOn(api, "sessionWindowForward").mockResolvedValue(false);
        await split(api);
        await useStore.getState().popOut(api, 4);
        opened.mockClear();
        await useStore.getState().open(api, 4);
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(opened).not.toHaveBeenCalled();
        // Opened plainly: in the focused pane's place.
        expect(centre()).toEqual({ panes: [4], selectedSessionId: 4, windowed: [] });
    });

    it("is never placed beside the session of an agent that asked", async () => {
        const api = createMockApi();
        vi.spyOn(api, "sessionWindowOpen").mockResolvedValue(true);
        await split(api);
        await useStore.getState().popOut(api, 4);
        await useStore.getState().placeBeside(api, 3, 4);
        expect(useStore.getState().panes).toEqual([3]);
    });

    it("comes back when its window closes: docked back it opens, with the draft it hands back", async () => {
        const base = createMockApi();
        let closed: (closed: { session: number; open: boolean }) => void = () => {};
        const back = { text: "a whole thought", files: [], images: [] };
        const api: Api = {
            ...base,
            sessionWindowOpen: async () => true,
            sessionWindows: async () => [8],
            sessionWindowDraft: async (id) => (id === 4 ? back : null),
            onSessionWindowClosed: async (listener) => {
                closed = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        // Popped out while the windows there are read: both are kept.
        useStore.setState({ windowed: [2] });
        await split(api);
        expect(useStore.getState().windowed).toEqual([2, 8]);
        useStore.setState({ windowed: [8] });
        await useStore.getState().popOut(api, 4);
        closed({ session: 8, open: false });
        closed({ session: 4, open: true });
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(centre()).toEqual({ panes: [4], selectedSessionId: 4, windowed: [] });
        expect(useStore.getState().drafts[4]).toEqual(back);
        disconnect();
    });

    it("has its window closed by this one when its task is removed here", async () => {
        const base = createMockApi();
        const api: Api = {
            ...base,
            sessionWindowOpen: async () => true,
            sessionWindowDock: vi.fn(async () => {}),
        };
        const disconnect = connect(api);
        await split(api);
        await useStore.getState().popOut(api, 4);
        const { projects } = useStore.getState();
        const session = findSession(projects, 4);
        const home = session && findSessionHome(projects, session);
        const project = home?.project.name ?? "";
        const task = home?.task.name ?? "";
        // As the removal dialog does: leave, remove, forget, read the tree again.
        useStore.getState().leaveForRemoval({ project, task });
        await api.taskRemove(project, task, true);
        useStore.getState().forgetTasks([home?.task.id ?? -1]);
        expect(api.sessionWindowDock).not.toHaveBeenCalled();
        await useStore.getState().refresh(api);
        expect(api.sessionWindowDock).toHaveBeenCalledWith(4, null, false);
        expect(useStore.getState().windowed).toEqual([]);
        disconnect();
    });

    it("tells the sessions' own windows of what it saves", async () => {
        const api = createMockApi();
        const told = vi.spyOn(api, "configurationSaved");
        await useStore.getState().saveStylesheet(api, "body { color: red; }");
        await useStore.getState().acceptStylesheet(api, "body { color: blue; }");
        await useStore.getState().changeSettings(api, { text_scale: 110 });
        expect(told).toHaveBeenCalledTimes(3);
    });
});

describe("a session's own window", () => {
    const draft = { text: "half a thought", files: [], images: [] };
    beforeEach(() => useStore.setState({ drafts: {} }));
    /** A session window for session 4, with every call it makes to the app watched. */
    const windowFor = (id: number) => {
        const base = createMockApi();
        const heard: {
            event: (event: SessionEvent) => void;
            closeAsked: () => void;
            saved: () => void;
        } = { event: () => {}, closeAsked: () => {}, saved: () => {} };
        const api: Api = {
            ...base,
            sessionWindowDraft: vi.fn(async () => draft),
            sessionWindowDock: vi.fn(async () => {}),
            sessionShow: vi.fn(async () => {}),
            onSessionEvent: async (listener) => {
                heard.event = listener;
                return () => {};
            },
            onWindowCloseAsked: async (listener) => {
                heard.closeAsked = listener;
                return () => {};
            },
            onConfigurationSaved: async (listener) => {
                heard.saved = listener;
                return () => {};
            },
        };
        const disconnect = connectWindow(api, id);
        return { base, api, heard, disconnect };
    };
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

    it("holds its session alone, with the draft handed over with it", async () => {
        const { api, disconnect } = windowFor(4);
        await useStore.getState().refresh(api);
        await settled();
        const { panes, selectedSessionId, windowOf, drafts } = useStore.getState();
        expect({ panes, selectedSessionId, windowOf }).toEqual({
            panes: [4],
            selectedSessionId: 4,
            windowOf: 4,
        });
        expect(drafts[4]).toEqual(draft);
        disconnect();
    });

    it("shows another session where it is, and keeps its own", async () => {
        const { api, disconnect } = windowFor(4);
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().openBeside(api, 8);
        await useStore.getState().placeBeside(api, 4, 8);
        expect(api.sessionShow).toHaveBeenCalledWith(3);
        expect(api.sessionShow).toHaveBeenCalledWith(8);
        expect(useStore.getState().panes).toEqual([4]);
        disconnect();
    });

    it("places nothing beside its session when an agent asks, though one pane leaves room", async () => {
        const { api, disconnect } = windowFor(4);
        await useStore.getState().refresh(api);
        await useStore.getState().placeBeside(api, 4, 8);
        const { panes, selectedSessionId } = useStore.getState();
        expect({ panes, selectedSessionId }).toEqual({ panes: [4], selectedSessionId: 4 });
        disconnect();
    });

    it("docks back with its draft, and hands it back when the user closes it", async () => {
        const { api, heard, disconnect } = windowFor(4);
        await useStore.getState().refresh(api);
        useStore.getState().editDraft(4, { text: "more" });
        const now = useStore.getState().drafts[4];
        await useStore.getState().dockBack(api);
        expect(api.sessionWindowDock).toHaveBeenCalledWith(4, now, true);
        heard.closeAsked();
        expect(api.sessionWindowDock).toHaveBeenCalledWith(4, now, false);
        disconnect();
    });

    const ways: [string, (window: ReturnType<typeof windowFor>) => Promise<void>][] = [
        [
            "closed here",
            async ({ api }) => {
                await useStore.getState().close(api, 4, false);
            },
        ],
        [
            "deleted here",
            async ({ api }) => {
                await useStore.getState().deleteSession(api, 4);
            },
        ],
        [
            "closed elsewhere",
            async ({ base, heard }) => {
                await base.sessionClose(4, false);
                heard.event(published(4, { type: "closed" }));
            },
        ],
        [
            "deleted elsewhere",
            async ({ base, heard }) => {
                await base.sessionDelete(4);
                heard.event(published(4, { type: "deleted" }));
            },
        ],
        [
            "its task forgotten",
            async () => {
                const { projects } = useStore.getState();
                const session = findSession(projects, 4);
                const home = session && findSessionHome(projects, session);
                useStore.getState().forgetTasks([home?.task.id ?? -1]);
            },
        ],
        [
            "its task removed, the tree read again",
            async ({ api }) => {
                const { projects } = useStore.getState();
                const session = findSession(projects, 4);
                const home = session && findSessionHome(projects, session);
                await api.taskRemove(home?.project.name ?? "", home?.task.name ?? "", true);
                await useStore.getState().refresh(api);
            },
        ],
    ];

    it.each(ways)("closes itself once its session is %s, handing nothing back", async (_, goes) => {
        const window = windowFor(4);
        await useStore.getState().refresh(window.api);
        expect(window.api.sessionWindowDock).not.toHaveBeenCalled();
        await goes(window);
        expect(useStore.getState().panes).toEqual([]);
        expect(window.api.sessionWindowDock).toHaveBeenCalledWith(4, null, false);
        window.disconnect();
    });

    it("reads the configuration again when the main window saved it", async () => {
        const { api, heard, disconnect } = windowFor(4);
        await useStore.getState().refresh(api);
        const settings = vi.spyOn(api, "settings");
        const stylesheet = vi.spyOn(api, "stylesheet");
        heard.saved();
        expect(settings).toHaveBeenCalledTimes(1);
        expect(stylesheet).toHaveBeenCalledTimes(1);
        disconnect();
    });

    it("does not close when another session goes", async () => {
        const { api, disconnect } = windowFor(4);
        await useStore.getState().refresh(api);
        await useStore.getState().close(api, 3, false);
        expect(useStore.getState().panes).toEqual([4]);
        expect(api.sessionWindowDock).not.toHaveBeenCalled();
        disconnect();
    });
});

describe("how sending a task's pull request news by itself stands", () => {
    const stands = (paused: boolean): PullFixes => ({
        paused,
        per_hour: 3,
        sent_last_hour: paused ? 3 : 0,
        last_sent_at: null,
    });
    // Each ask waits on an answer the test gives, by the task it is for.
    const held = () => {
        const answers: { task: string; answer: (fixes: PullFixes | null) => void }[] = [];
        const ask = (_project: string, task: string) =>
            new Promise<PullFixes | null>((answer) => answers.push({ task, answer }));
        const api: Api = { ...createMockApi(), taskPullFixes: ask, taskPullResume: ask };
        return { api, answers };
    };

    it("is kept apart for each task, and an answer asked earlier never replaces a later one", async () => {
        useStore.setState({ pullFixes: {}, pullResuming: [] });
        const { api, answers } = held();
        const store = useStore.getState();
        const first = store.readPullFixes(api, "bonsai-lint", "issue-57", 9);
        const other = store.readPullFixes(api, "storefront", "fix-login-redirect", 1);
        expect(useStore.getState().pullFixes).toEqual({});
        const resumed = store.resumePullFixes(api, "bonsai-lint", "issue-57", 9);
        expect(useStore.getState().pullResuming).toEqual([9]);
        // Resume answers before the read asked ahead of it: the read's answer comes too late.
        answers[2]?.answer(null);
        await resumed;
        answers[0]?.answer(stands(true));
        answers[1]?.answer(stands(false));
        await Promise.all([first, other]);
        expect(useStore.getState().pullFixes).toEqual({ 9: null, 1: stands(false) });
        expect(useStore.getState().pullResuming).toEqual([]);
    });

    it("goes with its task", async () => {
        useStore.setState({ pullFixes: { 1: stands(false), 9: null }, pullResuming: [9] });
        useStore.getState().forgetTasks([9]);
        expect(useStore.getState().pullFixes).toEqual({ 1: stands(false) });
        expect(useStore.getState().pullResuming).toEqual([]);
    });
});

describe("a pull request card's failed checks", () => {
    it("fold away for the tasks they were folded in only, and the fold goes with its task", () => {
        useStore.setState({ failuresFolded: [] });
        const { toggleFailuresFolded, forgetTasks } = useStore.getState();
        toggleFailuresFolded(4);
        toggleFailuresFolded(7);
        expect(useStore.getState().failuresFolded).toEqual([4, 7]);
        toggleFailuresFolded(4);
        expect(useStore.getState().failuresFolded).toEqual([7]);
        forgetTasks([7]);
        expect(useStore.getState().failuresFolded).toEqual([]);
    });
});

describe("the parts of the task panel", () => {
    const stored = new Map<string, string>();
    const remembered = () => JSON.parse(stored.get("swarmed.folded-panel-parts") ?? "null");
    beforeEach(() => {
        stored.clear();
        vi.stubGlobal("localStorage", {
            getItem: (key: string) => stored.get(key) ?? null,
            setItem: (key: string, value: string) => stored.set(key, value),
        });
        useStore.setState({ panelFolds: {}, publishing: [], messageWriting: [] });
    });
    afterEach(() => vi.unstubAllGlobals());

    it("fold for the task they were folded in, and are remembered on this machine", () => {
        const { togglePanelPart } = useStore.getState();
        togglePanelPart("pull", 4);
        togglePanelPart("tabs", 4);
        togglePanelPart("pull", 1);
        expect(remembered()).toEqual({ pull: [4, 1], tabs: [4] });
        togglePanelPart("pull", 4);
        expect(useStore.getState().panelFolds).toEqual({ pull: [1], tabs: [4] });
        expect(remembered()).toEqual({ pull: [1], tabs: [4] });
    });

    it("are forgotten with their task, removed here or anywhere else", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.setState({
            panelFolds: { pull: [1, 2, 4], actions: [1, 999] },
            publishing: [4],
            messageWriting: [4],
        });
        useStore.getState().forgetTasks([4]);
        expect(useStore.getState().panelFolds).toEqual({ pull: [1, 2], actions: [1, 999] });
        expect(useStore.getState().publishing).toEqual([]);
        expect(useStore.getState().messageWriting).toEqual([]);

        await api.taskRemove("storefront", "fix-login-redirect", true);
        await useStore.getState().refresh(api);
        expect(useStore.getState().panelFolds).toEqual({ pull: [2], actions: [1] });
        expect(remembered()).toEqual({ pull: [2], actions: [1] });
    });

    it("say while a task's work is published, once however often it is noted", () => {
        const { notePublishing, noteMessageWriting } = useStore.getState();
        notePublishing(4, true);
        notePublishing(4, true);
        notePublishing(1, true);
        expect(useStore.getState().publishing).toEqual([4, 1]);
        notePublishing(4, false);
        expect(useStore.getState().publishing).toEqual([1]);
        noteMessageWriting(4, true);
        expect(useStore.getState().messageWriting).toEqual([4]);
        noteMessageWriting(4, false);
        expect(useStore.getState().messageWriting).toEqual([]);
    });
});

describe("the sessions opened last", () => {
    beforeEach(() => useStore.setState({ recentSessions: [] }));

    it("puts each session opened first, once, the newest first", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        await useStore.getState().open(api, 4);
        await useStore.getState().openBeside(api, 9);
        await useStore.getState().open(api, 3);
        expect(useStore.getState().recentSessions).toEqual([3, 9, 4]);
    });

    it("keeps ten at most", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        for (const id of [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]) {
            await useStore.getState().open(api, id);
        }
        expect(useStore.getState().recentSessions).toEqual([12, 11, 10, 9, 8, 7, 6, 5, 4, 3]);
    });

    it("lets a session go once it is closed, deleted, or its task forgotten", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        for (const id of [1, 2, 3, 4, 9]) {
            await useStore.getState().open(api, id);
        }
        await useStore.getState().close(api, 9, false);
        expect(useStore.getState().recentSessions).toEqual([4, 3, 2, 1]);
        await useStore.getState().deleteSession(api, 4);
        expect(useStore.getState().recentSessions).toEqual([3, 2, 1]);
        // fix-login-redirect, task 1, holds sessions 1 and 2.
        useStore.getState().forgetTasks([1]);
        expect(useStore.getState().recentSessions).toEqual([3]);
    });
});

describe("a saved prompt put into the message box on screen", () => {
    beforeEach(() => useStore.setState({ promptWaiting: null, terminalsOpen: [], drafts: {} }));

    it("waits for the open session's box, which takes its terminal's place, and is taken once", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        useStore.setState({ terminalsOpen: [3, 4] });
        useStore.getState().putPrompt("Review {{what}}");
        expect(useStore.getState().promptWaiting).toEqual({ into: 3, text: "Review {{what}}" });
        expect(useStore.getState().terminalsOpen).toEqual([4]);
        // Another box leaves it waiting; nothing is sent, and no draft is touched here.
        expect(useStore.getState().takePrompt("new-task")).toBeNull();
        expect(useStore.getState().takePrompt(4)).toBeNull();
        expect(useStore.getState().takePrompt(3)).toBe("Review {{what}}");
        expect(useStore.getState().takePrompt(3)).toBeNull();
        expect(useStore.getState().drafts).toEqual({});
    });

    it("waits for New task's box when no session is on screen", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.getState().startNew("storefront");
        useStore.getState().putPrompt("Plan it");
        expect(useStore.getState().takePrompt("new-task")).toBe("Plan it");
    });

    it("goes nowhere with no box on screen", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        useStore.getState().showReviews("storefront");
        useStore.getState().putPrompt("Plan it");
        expect(useStore.getState().promptWaiting).toBeNull();
    });

    it("goes with the session it waits for", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().open(api, 3);
        useStore.getState().putPrompt("Plan it");
        await useStore.getState().close(api, 3, false);
        expect(useStore.getState().promptWaiting).toBeNull();
    });
});

describe("the search and the palette", () => {
    beforeEach(() => useStore.setState({ searchOpen: false, searchWords: "", paletteOpen: false }));

    it("keeps the last words searched for, unless the search is opened with others", () => {
        const { showSearch, setSearchWords } = useStore.getState();
        setSearchWords("redirect");
        showSearch(false);
        showSearch(true);
        expect(useStore.getState()).toMatchObject({ searchOpen: true, searchWords: "redirect" });
        showSearch(true, "vat column");
        expect(useStore.getState()).toMatchObject({ searchOpen: true, searchWords: "vat column" });
    });

    it("opens and closes the palette", () => {
        useStore.getState().showPalette(true);
        expect(useStore.getState().paletteOpen).toBe(true);
        useStore.getState().showPalette(false);
        expect(useStore.getState().paletteOpen).toBe(false);
    });
});

describe("the actions kept per repository", () => {
    beforeEach(() => useStore.setState({ actionsOf: {}, problem: null }));

    const action = (name: string): Action => ({
        name,
        icon: "",
        prompt: `Do ${name}.`,
        command: "",
        background: false,
        of_project: false,
    });

    it("are read into the store by repository, for the action bar and the palette alike", async () => {
        const api: Api = {
            ...createMockApi(),
            actions: async (project) => [action(`${project ?? "none"} one`)],
        };
        await useStore.getState().readActions(api, "storefront");
        await useStore.getState().readActions(api, CHATS);
        expect(useStore.getState().actionsOf).toEqual({
            storefront: [action("storefront one")],
            [CHATS]: [action(`${CHATS} one`)],
        });
    });

    it("keep the read asked for last, whichever answers first", async () => {
        const answers: ((actions: Action[]) => void)[] = [];
        const api: Api = {
            ...createMockApi(),
            actions: () => new Promise((resolve) => answers.push(resolve)),
        };
        const first = useStore.getState().readActions(api, "storefront");
        const second = useStore.getState().readActions(api, "storefront");
        answers[1]?.([action("new")]);
        await second;
        answers[0]?.([action("old")]);
        await first;
        expect(useStore.getState().actionsOf.storefront).toEqual([action("new")]);
    });

    it("say what went wrong, and keep what was read before, or none", async () => {
        const failing: Api = {
            ...createMockApi(),
            actions: async () => {
                throw new Error("actions.toml: cannot be read");
            },
        };
        await useStore.getState().readActions(failing, "storefront");
        expect(useStore.getState().actionsOf.storefront).toEqual([]);
        expect(useStore.getState().problem).toContain("cannot be read");
        useStore.setState({ actionsOf: { storefront: [action("kept")] } });
        await useStore.getState().readActions(failing, "storefront");
        expect(useStore.getState().actionsOf.storefront).toEqual([action("kept")]);
    });

    it("go with their repository once it is removed", async () => {
        const api = createMockApi();
        await useStore.getState().refresh(api);
        await useStore.getState().readActions(api, "storefront");
        await useStore.getState().readActions(api, "bonsai-lint");
        await api.projectRemove("bonsai-lint", false);
        await useStore.getState().refresh(api);
        expect(Object.keys(useStore.getState().actionsOf)).toEqual(["storefront"]);
    });
});

describe("voice input", () => {
    const box = { session: 3 } as const;
    /** An app that counts what it is asked to do, and whose answers come when the test says. */
    const listening = () => {
        const asked = { start: 0, stop: 0 };
        const api: Api = {
            ...createMockApi(),
            dictationStart: async () => {
                asked.start += 1;
            },
            dictationStop: async () => {
                asked.stop += 1;
            },
        };
        const hear = (event: Parameters<State["hearDictation"]>[1]) =>
            useStore.getState().hearDictation(api, event);
        return { api, asked, hear };
    };
    type State = ReturnType<typeof useStore.getState>;
    const draft = () => useStore.getState().drafts[3]?.text ?? "";

    beforeEach(() =>
        useStore.setState({
            drafts: { 3: { ...NO_DRAFT, text: "Fix" } },
            newTaskDrafts: {},
            dictation: { run: null, next: null },
            dictationNotice: null,
            dictationAsked: null,
        }),
    );

    it("writes what is heard into the box's draft, at the caret, and never sends", async () => {
        const { api, asked, hear } = listening();
        const sent = vi.spyOn(api, "sessionSend");
        useStore.getState().dictate(api, { target: box, selection: null, byHold: false });
        expect(asked.start).toBe(1);
        hear({ kind: "listening" });
        hear({ kind: "text", text: "the bug" });
        hear({ kind: "text", text: "the bug then send" });
        expect(draft()).toBe("Fix the bug then send");
        expect(useStore.getState().dictation.run?.shown?.caret).toBe(21);
        expect(sent).not.toHaveBeenCalled();
    });

    it("places nothing more once the draft is sent, and lets the run end", () => {
        const { api, asked, hear } = listening();
        useStore.getState().dictate(api, { target: box, selection: null, byHold: false });
        hear({ kind: "text", text: "the bug" });
        // Sent as the box shows it: the box drops the run first.
        useStore.getState().stopDictation(api, box, true);
        useStore.getState().editDraft(3, NO_DRAFT);
        hear({ kind: "text", text: "the bug in login" });
        expect(draft()).toBe("");
        expect(asked.stop).toBe(1);
        hear({ kind: "ended" });
        expect(useStore.getState().dictation).toEqual({ run: null, next: null });
    });

    it("starts a run asked for while one ends only once that one has ended", () => {
        const { api, asked, hear } = listening();
        const other = { newTask: "storefront" };
        useStore.getState().dictate(api, { target: box, selection: null, byHold: false });
        useStore.getState().dictate(api, { target: other, selection: null, byHold: false });
        expect(asked).toEqual({ start: 1, stop: 1 });
        // What the first says before its end is still its own.
        hear({ kind: "text", text: "now" });
        expect(draft()).toBe("Fix now");
        hear({ kind: "ended" });
        expect(asked.start).toBe(2);
        hear({ kind: "text", text: "a new task" });
        expect(useStore.getState().newTaskDrafts.storefront?.text).toBe("a new task");
    });

    it("says under the box what was refused, until another run starts", () => {
        const { api, hear } = listening();
        useStore.getState().dictate(api, { target: box, selection: null, byHold: false });
        hear({ kind: "refused", what: "speech_recognition" });
        hear({ kind: "ended" });
        expect(useStore.getState().dictationNotice?.text).toContain("Speech Recognition");
        useStore.getState().dictate(api, { target: box, selection: null, byHold: false });
        expect(useStore.getState().dictationNotice).toBeNull();
    });

    it("says a start the app refused, and ends the run", async () => {
        const api: Api = {
            ...createMockApi(),
            dictationStart: async () => {
                throw new Error("no recogniser");
            },
        };
        useStore.getState().dictate(api, { target: box, selection: null, byHold: false });
        await vi.waitFor(() => expect(useStore.getState().dictation.run).toBeNull());
        expect(useStore.getState().dictationNotice?.text).toContain("no recogniser");
    });

    it("stops a run the window left listening before it was loaded again", () => {
        const { api, asked } = listening();
        const disconnect = connect(api);
        expect(asked.stop).toBe(1);
        disconnect();
    });

    it("lets go of a run held to talk, but not of one started by a click", () => {
        const { api, asked } = listening();
        useStore.getState().dictate(api, { target: box, selection: null, byHold: false });
        useStore.getState().letGoOfDictation(api);
        expect(asked.stop).toBe(0);
        expect(useStore.getState().dictation.run?.phase).toBe("starting");
    });

    it("asks the box on screen for a run held to talk, which letting go takes back", () => {
        useStore.setState({ projects: sampleProjects(), panes: [3], selectedSessionId: 3 });
        useStore.getState().askToDictate(true);
        expect(useStore.getState().dictationAsked).toEqual({ into: 3, byHold: true });
        expect(useStore.getState().takeDictationAsk(4)).toBeNull();
        expect(useStore.getState().takeDictationAsk(3)).toEqual({ byHold: true });
        expect(useStore.getState().takeDictationAsk(3)).toBeNull();
        const { api, asked } = listening();
        useStore.getState().askToDictate(true);
        useStore.getState().letGoOfDictation(api);
        expect(useStore.getState().dictationAsked).toBeNull();
        useStore.getState().dictate(api, { target: box, selection: null, byHold: true });
        useStore.getState().letGoOfDictation(api);
        expect(asked.stop).toBe(1);
    });
});

describe("the lists of sites in the tasks' browsers", () => {
    it("are read again on a change of them, and nothing else is", async () => {
        const counts = { settings: 0 };
        let heard: (event: SessionEvent) => void = () => {};
        const base = createMockApi();
        const api: Api = {
            ...base,
            settings: async () => {
                counts.settings += 1;
                return base.settings();
            },
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        const { browserSitesChanged, secretsChanged, actionsChanged } = useStore.getState();
        const settings = counts.settings;
        heard(published(0, { type: "config_changed", kind: "browser_sites" }));
        await new Promise((resolve) => setTimeout(resolve, 0));
        const now = useStore.getState();
        expect(now.browserSitesChanged).toBe(browserSitesChanged + 1);
        expect([now.secretsChanged, now.actionsChanged]).toEqual([secretsChanged, actionsChanged]);
        expect(counts.settings).toBe(settings);
        disconnect();
    });
});

describe("remote access", () => {
    it("reads its status and its devices again on a change of each, and nothing else", async () => {
        const counts = { settings: 0 };
        let heard: (event: SessionEvent) => void = () => {};
        const base = createMockApi();
        const api: Api = {
            ...base,
            settings: async () => {
                counts.settings += 1;
                return base.settings();
            },
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        const before = useStore.getState();
        const settings = counts.settings;
        heard(published(0, { type: "config_changed", kind: "remote_access" }));
        heard(published(0, { type: "config_changed", kind: "paired_devices" }));
        heard(published(0, { type: "config_changed", kind: "paired_devices" }));
        await new Promise((resolve) => setTimeout(resolve, 0));
        const now = useStore.getState();
        expect(now.remoteAccessChanged).toBe(before.remoteAccessChanged + 1);
        expect(now.pairedDevicesChanged).toBe(before.pairedDevicesChanged + 2);
        expect([now.browserSitesChanged, now.actionsChanged]).toEqual([
            before.browserSitesChanged,
            before.actionsChanged,
        ]);
        expect(counts.settings).toBe(settings);
        disconnect();
    });
});

describe("repository secrets", () => {
    it("are read again on a change of them, and nothing else is", async () => {
        const counts = { settings: 0 };
        let heard: (event: SessionEvent) => void = () => {};
        const base = createMockApi();
        const api: Api = {
            ...base,
            settings: async () => {
                counts.settings += 1;
                return base.settings();
            },
            onSessionEvent: async (listener) => {
                heard = listener;
                return () => {};
            },
        };
        const disconnect = connect(api);
        await new Promise((resolve) => setTimeout(resolve, 0));
        const { secretsChanged, actionsChanged } = useStore.getState();
        const settings = counts.settings;
        heard(published(3, { type: "config_changed", kind: "secret" }));
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(useStore.getState().secretsChanged).toBe(secretsChanged + 1);
        expect(useStore.getState().actionsChanged).toBe(actionsChanged);
        expect(counts.settings).toBe(settings);
        disconnect();
    });
});
