import { createElement, isValidElement, type ReactElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { LINK_UP } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { Project, Turn } from "../api/types";
import type { ReviewComment } from "../review";
import { FOLLOWING, scrollKey } from "../scrollSpot";
import { CONVERSATION_SHOWN, type PhoneShows, useStore } from "../store";
import type { Source } from "../useChanges";
import { CommentsSheet } from "./CommentsSheet";
import { ReviewFoot } from "./ReviewFoot";

vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote") };
});

// The parts whose buttons are pressed here, so that a test without a page can press them.
const drawn = vi.hoisted(() => ({ send: undefined as unknown, lots: [] as unknown[] }));
vi.mock("../components/NeedsHost", async (original) => ({
    ...(await original<typeof import("../components/NeedsHost")>()),
    NeedsHost: ({ children }: { children: ReactNode }) => {
        drawn.send = children;
        return children;
    },
}));
vi.mock("./Sheet", () => ({
    Sheet: ({ children }: { children: ReactNode[] }) => {
        drawn.lots = children;
        return children;
    },
}));

/** The turns of the session that are kept: `null` while they are read. */
const kept = vi.hoisted(() => ({ turns: null as Turn[] | null }));
vi.mock("../useChanges", async (original) => ({
    ...(await original<typeof import("../useChanges")>()),
    useTurns: () => kept.turns,
}));

const FIX = { task: 1, session: 1 };
const GROUP_SESSION = 6;
const WHOLE: Source = { kind: "task", project: "storefront", task: "fix-login-redirect" };

const comment: ReviewComment = {
    path: "src/auth/login.ts",
    line: 14,
    side: "new",
    code: "    if (!session && !isLoginPage(request)) {",
    text: "Say why here.",
};
const at = { line: comment.line, side: comment.side, code: comment.code };
const turn = (message: number): Turn => ({
    message,
    words: "Fix it",
    at_ms: 0,
    ended: true,
    beside: [],
});

// A store drawn on the server is its initial state; what a press changes is in the store itself.
const initial = useStore.getInitialState();
const before = { ...initial };
const store = () => useStore.getState();

/** Puts `state` both where it is drawn from and where a press finds it. */
function set(state: Partial<typeof initial>) {
    Object.assign(initial, state);
    useStore.setState(state);
}

/** The sample's chat as a group with `fix-login-redirect` in it, and the group's own task. */
function grouped(): { projects: Project[]; group: number } {
    const projects = sampleProjects();
    const chats = projects.find((one) => one.chats);
    const asked = chats?.tasks[0];
    const fix = projects.find((one) => one.name === "storefront")?.tasks[0];
    if (!(chats && asked && fix)) {
        throw new Error("the sample has no such tasks");
    }
    fix.group_task = asked.id;
    Object.assign(chats, { name: "shop", chats: false, group: true, members: ["storefront"] });
    return { projects, group: asked.id };
}

beforeEach(() => {
    const phoneShows = { [FIX.session]: { ...CONVERSATION_SHOWN, tab: "changes" as const } };
    set({ projects: sampleProjects(), link: LINK_UP, reviews: {}, turnShown: {}, scrolls: {} });
    set({ selectedSessionId: FIX.session, events: { [FIX.session]: [] }, phoneShows });
    kept.turns = null;
});
afterEach(() => {
    set(before);
    vi.restoreAllMocks();
});

describe("Send at the foot of the changes", () => {
    it("shows the conversation at its end, where the message is, whatever was open", async () => {
        const sent = vi.spyOn(api, "sessionSend").mockResolvedValue();
        const file = { taskId: FIX.task, source: WHOLE, path: comment.path, at: null };
        const shows: PhoneShows = { ...CONVERSATION_SHOWN, tab: "changes", file };
        const place = scrollKey(FIX.session);
        const idle = sampleProjects().map((project) => ({
            ...project,
            tasks: project.tasks.map((task) => ({
                ...task,
                sessions: task.sessions.map((one) => ({ ...one, status: "idle" as const })),
            })),
        }));
        set({
            projects: idle,
            reviews: { [FIX.task]: [comment] },
            phoneShows: { [FIX.session]: shows },
            scrolls: { [place]: { following: false, key: 1, offset: 0 } },
        });
        renderToStaticMarkup(
            createElement(ReviewFoot, {
                sessionId: FIX.session,
                taskId: FIX.task,
                source: WHOLE,
            }),
        );
        if (!isValidElement<{ onClick(): void }>(drawn.send)) {
            throw new Error("no Send at the foot");
        }
        drawn.send.props.onClick();
        await new Promise((done) => setTimeout(done, 0));
        expect(sent).toHaveBeenCalledTimes(1);
        expect(store().phoneShows[FIX.session]).toMatchObject({ tab: "talk", file: null });
        expect(store().scrolls[place]).toEqual(FOLLOWING);
        expect(store().reviews[FIX.task]).toBeUndefined();
    });
});

describe("a comment gone to from the sheet", () => {
    const closed = vi.fn();

    /** Opens the sheet over `source`, and gives how its only lot's comment is gone to, if it can be. */
    function wayFrom(sessionId: number, source: Source | null) {
        closed.mockReset();
        renderToStaticMarkup(createElement(CommentsSheet, { sessionId, source, onClose: closed }));
        const [lot, ...more] = drawn.lots as ReactElement<{
            onGoTo: ((comment: ReviewComment) => void) | null;
        }>[];
        expect(more).toEqual([]);
        return lot?.props.onGoTo ?? null;
    }

    const shown = (sessionId: number) => store().phoneShows[sessionId];

    it("opens its file at its line as the changes on screen have it, and leaves the turn", () => {
        set({ reviews: { [FIX.task]: [comment] }, turnShown: { [FIX.session]: 2 } });
        const source: Source = { kind: "turn", session: FIX.session, message: 2 };
        wayFrom(FIX.session, source)?.(comment);
        expect(closed).toHaveBeenCalledTimes(1);
        const file = { taskId: FIX.task, source, path: comment.path, at };
        expect(shown(FIX.session)).toMatchObject({ tab: "changes", file });
        expect(store().turnShown).toEqual({ [FIX.session]: 2 });
    });

    it("on a group's repository opens that one whole, where Back leads as well", () => {
        const { projects } = grouped();
        set({ projects, selectedSessionId: GROUP_SESSION, reviews: { [FIX.task]: [comment] } });
        set({ turnShown: { [GROUP_SESSION]: 2 } });
        wayFrom(GROUP_SESSION, { kind: "turn", session: GROUP_SESSION, message: 2 })?.(comment);
        expect(closed).toHaveBeenCalledTimes(1);
        const file = { taskId: FIX.task, source: WHOLE, path: comment.path, at };
        const repository = "storefront";
        expect(shown(GROUP_SESSION)).toMatchObject({ tab: "changes", file, repository });
        expect(store().turnShown[GROUP_SESSION]).toBeUndefined();
    });

    it("on a turn of a group's session waits for the turns, and opens the latest", () => {
        const { projects, group } = grouped();
        set({ projects, selectedSessionId: GROUP_SESSION, reviews: { [group]: [comment] } });
        expect(wayFrom(GROUP_SESSION, WHOLE)).toBeNull();
        kept.turns = [turn(3), turn(5)];
        wayFrom(GROUP_SESSION, WHOLE)?.(comment);
        const source = { kind: "turn", session: GROUP_SESSION, message: 5 };
        const file = { taskId: group, source, path: comment.path, at };
        expect(shown(GROUP_SESSION)).toMatchObject({ tab: "changes", file });
        expect(store().turnShown[GROUP_SESSION]).toBe(5);
    });

    it("on a turn of which none is known names none: the first would be another's changes", () => {
        const { projects, group } = grouped();
        set({ projects, selectedSessionId: GROUP_SESSION, reviews: { [group]: [comment] } });
        kept.turns = [];
        wayFrom(GROUP_SESSION, WHOLE)?.(comment);
        expect(closed).toHaveBeenCalledTimes(1);
        const task = projects.find((one) => one.group)?.tasks[0]?.name;
        const source = { kind: "task", project: "shop", task };
        const file = { taskId: group, source, path: comment.path, at };
        expect(shown(GROUP_SESSION)).toMatchObject({ tab: "changes", file });
        expect(store().turnShown[GROUP_SESSION]).toBeUndefined();
    });
});
