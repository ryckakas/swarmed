import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import type { AgentEvent, FileChange, Turn, TurnChanges } from "../api/types";
import { CONVERSATION_SHOWN, type FileShown, type PhoneShows, useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { findSession } from "../tree";
import { Conversation } from "./Conversation";
import { Fingers } from "./hold";
import { OnGlass } from "./useHold";

// With what a part keeps and does over time: what moves under a finger, and what is read when.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

const read = vi.hoisted(() => ({
    taskChanges: vi.fn<() => Promise<unknown>>(),
    sessionTurns: vi.fn<() => Promise<unknown>>(),
    sessionTurnChanges: vi.fn<() => Promise<unknown>>(),
}));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: { ...createMockApi("?remote"), ...read } };
});

// What stands around the list, and keeps things of its own.
const NOTHING = vi.hoisted(() => () => null);
vi.mock("../components/SetupPanel", () => ({ SetupPanel: NOTHING }));
vi.mock("../components/Transcript", () => ({ Transcript: NOTHING }));
vi.mock("../components/options", async (original) => ({
    ...(await original<typeof import("../components/options")>()),
    useSendsToBackground: () => false,
}));
vi.mock("./Dock", () => ({ Dock: NOTHING }));
vi.mock("./FilePage", () => ({ FilePage: NOTHING }));
vi.mock("./MessageBox", () => ({ MessageBox: NOTHING }));
vi.mock("./NextStrip", () => ({ NextStrip: NOTHING }));
vi.mock("./ReviewFoot", () => ({ ReviewFoot: NOTHING }));

const TASK = 1;
const SESSION = 1;
const FILE: FileShown = {
    taskId: TASK,
    source: { kind: "task", project: "storefront", task: "fix-login-redirect" },
    path: "a.ts",
    at: null,
};
const TURN: Turn = { message: 0, words: "Fix it", at_ms: 0, ended: true, beside: [] };
const SAID: AgentEvent = { type: "text", text: "First I look at the login." };
const asks = (id: string): AgentEvent => ({
    type: "permission_request",
    request_id: id,
    tool_name: "Bash",
    input: { command: "ls" },
    description: null,
});

const changed = (...paths: string[]): FileChange[] =>
    paths.map((path) => ({ path, kind: "modified", added: 1, removed: 0 }));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const moved = vi.fn();
const fingers = Object.assign(new Fingers(), { changed: moved });

/** Draws the conversation once, as it is at once after something changed. */
function drawnOnce(): string {
    const session = findSession(initial.projects, SESSION);
    if (!session) {
        throw new Error("the sample has no such session");
    }
    const screen = createElement(Conversation, { session, onBack: () => undefined });
    return drawnAgain(createElement(OnGlass, { value: fingers }, screen));
}

/** Draws the conversation until what it asked for is there and drawn. */
async function drawn(): Promise<string> {
    for (let times = 0; times < 4; times++) {
        drawnOnce();
        await new Promise((done) => setTimeout(done, 0));
    }
    return drawnOnce();
}

function shows(change: Partial<PhoneShows>) {
    const shown = initial.phoneShows[SESSION] ?? CONVERSATION_SHOWN;
    initial.phoneShows = { [SESSION]: { ...shown, ...change } };
}

/** As a tool call of the task's agent ends, after which its files are read again. */
function edited() {
    initial.edits = { [TASK]: (initial.edits[TASK] ?? 0) + 1 };
}

/** How often something else came under the finger as `happens` was drawn. */
async function movedBy(happens: () => void): Promise<number> {
    await drawn();
    moved.mockClear();
    happens();
    await drawn();
    return moved.mock.calls.length;
}

beforeEach(() => {
    forgotten();
    initial.projects = sampleProjects();
    initial.events = { [SESSION]: [SAID] };
    initial.phoneShows = {};
    initial.turnShown = {};
    initial.edits = {};
    read.taskChanges.mockReset().mockResolvedValue(changed("a.ts", "b.ts"));
    read.sessionTurns.mockReset().mockResolvedValue([TURN]);
    const ofTurn: TurnChanges = { files: changed("a.ts"), skipped: [], ended: true };
    read.sessionTurnChanges.mockReset().mockResolvedValue(ofTurn);
});
afterEach(() => {
    Object.assign(initial, before);
});

describe("a second tap is nobody's", () => {
    it("as the tab changes, before anything of the other one is read", async () => {
        await drawn();
        for (const tab of ["changes", "talk"] as const) {
            moved.mockClear();
            shows({ tab });
            drawnOnce();
            expect(moved).toHaveBeenCalledTimes(1);
            await drawn();
        }
        expect(await movedBy(() => shows({ tab: "talk" }))).toBe(0);
    });

    it("as a file comes over the conversation, and as it goes", async () => {
        shows({ tab: "changes" });
        expect(await movedBy(() => shows({ file: FILE }))).toBe(1);
        expect(await movedBy(() => shows({ file: null }))).toBe(1);
    });

    it("as the list holds other files, and not as it is read again and holds the same", async () => {
        shows({ tab: "changes" });
        expect(await movedBy(edited)).toBe(0);
        expect(
            await movedBy(() => {
                read.taskChanges.mockResolvedValue(changed("a.ts", "aa.ts", "b.ts"));
                edited();
            }),
        ).toBe(1);
    });

    it("as what is said of a turn over its files changes, which moves them all", async () => {
        shows({ tab: "changes" });
        initial.turnShown = { [SESSION]: TURN.message };
        const noted = (more: Partial<TurnChanges>) => () => {
            const files = changed("a.ts");
            read.sessionTurnChanges.mockResolvedValue({ files, skipped: [], ended: true, ...more });
            edited();
        };
        expect(await movedBy(noted({}))).toBe(0);
        expect(await movedBy(noted({ ended: false }))).toBe(1);
        expect(await movedBy(noted({ skipped: [{ path: "dump.csv", bytes: 48_300_000 }] }))).toBe(
            1,
        );
        expect(
            await movedBy(() => {
                read.sessionTurns.mockResolvedValue([{ ...TURN, beside: ["Another"] }]);
                edited();
            }),
        ).toBe(1);
    });

    it("as words come in the place of files, and as they are others", async () => {
        shows({ tab: "changes" });
        const reads = (answer: () => Promise<unknown>) => () => {
            read.taskChanges.mockImplementation(answer);
            edited();
        };
        const fails = (why: string) => () => Promise.reject(new Error(why));
        expect(await movedBy(reads(async () => []))).toBe(1);
        expect(await movedBy(reads(async () => []))).toBe(0);
        expect(await movedBy(reads(fails("No worktree.")))).toBe(1);
        expect(await movedBy(reads(fails("A longer word on why not.")))).toBe(1);
        expect(await movedBy(reads(async () => []))).toBe(1);
    });

    it("as what the agent asks comes over the rows, is another, or goes from them", async () => {
        shows({ tab: "changes" });
        const asked = (...events: AgentEvent[]) => {
            return () => {
                initial.events = { [SESSION]: [SAID, ...events] };
            };
        };
        expect(await movedBy(asked(asks("one")))).toBe(1);
        expect(await movedBy(asked(asks("two")))).toBe(1);
        expect(await movedBy(asked(asks("two"), { type: "text", text: "Meanwhile." }))).toBe(0);
        expect(await movedBy(asked())).toBe(1);
    });
});

describe("the list under an open file", () => {
    const calls = () => [read.taskChanges.mock.calls.length, read.sessionTurns.mock.calls.length];

    it("is not read while the file hides it, stays as it was, and is read once as that goes", async () => {
        shows({ tab: "changes" });
        await drawn();
        expect(calls()).toEqual([1, 1]);
        shows({ file: FILE });
        read.taskChanges.mockResolvedValue(changed("a.ts", "c.ts"));
        for (const _ of [1, 2, 3]) {
            edited();
            const html = await drawn();
            expect(html).toContain(">b.ts<");
            expect(html).not.toContain('aria-busy="true"');
        }
        expect(calls()).toEqual([1, 1]);
        shows({ file: null });
        const html = await drawn();
        expect(calls()).toEqual([2, 2]);
        expect(html).toContain(">c.ts<");
        expect(html).not.toContain(">b.ts<");
    });
});
