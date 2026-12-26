import { createElement, type EffectCallback, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerLost, LINK_UP, NotSent } from "../api/client";
import { sampleProjects } from "../api/mock";
import { commandOf } from "../api/mockPairing";
import type { Project } from "../api/types";
import { parseDiff } from "../diff";
import { ON_THE_MAC_TITLE } from "../remoteAccess";
import { diffComment, type ReviewComment, reviewMessage } from "../review";
import { useStore } from "../store";
import { wordsFor } from "../wording";
import { ReviewBar } from "./ReviewBar";
import { TaskPanel } from "./TaskPanel";
import { type Review, useReview } from "./useReview";

// The window is one in a browser elsewhere, paired with the Mac. Every call it makes is noted.
const calls = vi.hoisted(() => ({ made: [] as string[] }));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    const mock = createMockApi("?remote");
    const noted = Object.entries(mock).map(([method, call]) =>
        typeof call === "function"
            ? [
                  method,
                  (...given: unknown[]) => {
                      calls.made.push(method);
                      return (call as (...given: unknown[]) => unknown)(...given);
                  },
              ]
            : [method, call],
    );
    return { api: Object.fromEntries(noted) };
});

// Drawn to text no effect runs and nothing is unfolded: here effects run as what holds them is
// drawn, and what is unfolded at first is said by the test.
const unfolded = vi.hoisted(() => ({ paths: [] as string[] }));
vi.mock("react", async (original) => {
    const react = await original<typeof import("react")>();
    return {
        ...react,
        useEffect: (effect: EffectCallback) => void effect(),
        useState: (first: unknown) =>
            react.useState(first instanceof Set ? new Set(unfolded.paths) : first),
    };
});

// What the panel reads is asked for as it is drawn, and is there the next time it is drawn.
const reads = vi.hoisted(() => ({
    said: new Map<string, object | string>(),
    asked: new Map<string, Promise<unknown>>(),
}));
vi.mock("../useKeptRead", async (original) => ({
    ...(await original<typeof import("../useKeptRead")>()),
    useKeptRead: (key: string | null, _version: unknown, read: () => Promise<object>) => {
        if (key === null) {
            return null;
        }
        if (!reads.asked.has(key)) {
            const said = read().catch(String);
            reads.asked.set(
                key,
                said.then((one) => reads.said.set(key, one)),
            );
        }
        return reads.said.get(key) ?? null;
    },
}));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const words = wordsFor(undefined);
const drawn = (node: ReactNode) => renderToStaticMarkup(node);

const FIX = { task: 1, session: 1 };
const COMMITTING = "Committing, pushing and the pull request are in Swarmed on the Mac.";
const NOTE = "Its files, changes, pull request and what runs in the background are in Swarmed";

/** The task panel with session `id` open, once all it asks for was read, and all that asks for. */
async function panelOf(id: number): Promise<string> {
    initial.selectedSessionId = id;
    const panel = () => drawn(createElement(TaskPanel, { width: 320, onResize: () => undefined }));
    let html = panel();
    for (let asked = 0; asked < reads.asked.size; ) {
        asked = reads.asked.size;
        await Promise.all(reads.asked.values());
        html = panel();
    }
    return html;
}

/** What `html` says of its button or tab that reads `said`: whether it is off, and why. */
function control(html: string, said: string) {
    for (const [, attributes = "", inside = ""] of html.matchAll(
        /<button\b([^>]*)>(.*?)<\/button>/g,
    )) {
        const label = /\baria-label="([^"]*)"/.exec(attributes)?.[1];
        if (said === (label ?? inside.replace(/<[^>]*>/g, ""))) {
            const title = /\btitle="([^"]*)"/.exec(attributes)?.[1];
            return { off: /\bdisabled=""/.test(attributes), title };
        }
    }
    return undefined;
}

/** Draws nothing, and tells what the review of the sample's first task is. */
function Probe({ tell }: { tell: (review: Review) => void }) {
    tell(useReview(FIX.task));
    return null;
}

const ON_THE_MAC = { off: true, title: ON_THE_MAC_TITLE };

/** The sample with a group's task in place of the chat, session 15's task its one member. */
function grouped(): Project[] {
    const projects = sampleProjects();
    const member = projects.flatMap((one) => one.tasks).find((one) => one.name === "issue-57");
    const chats = projects.find((one) => one.chats);
    const [asked] = chats?.tasks ?? [];
    if (!(member && chats && asked)) {
        throw new Error("the sample has no such tasks");
    }
    member.group_task = asked.id;
    return projects.map((one) =>
        one === chats
            ? { ...one, name: "shop", chats: false, group: true, members: ["bonsai-lint"] }
            : one,
    );
}

/** What was called that the Mac serves no window elsewhere. */
const refused = () =>
    calls.made.filter(
        (method) => !(method.startsWith("on") || api.remote?.offers(commandOf(method))),
    );

beforeEach(async () => {
    initial.projects = sampleProjects();
    initial.panelOpen = true;
    initial.settings = { ...(await api.settings()), line_authors: true };
    calls.made = [];
    unfolded.paths = [];
    reads.said.clear();
    reads.asked.clear();
});
afterEach(() => {
    Object.assign(initial, before);
    vi.restoreAllMocks();
});

describe("the task panel of a paired window", () => {
    it("shows a repository's task's changes, and greys out its files and what runs", async () => {
        const html = await panelOf(FIX.session);
        expect(control(html, words.changes)).toEqual({ off: false, title: undefined });
        expect(html).toContain("login.ts");
        expect(control(html, words.files)).toEqual(ON_THE_MAC);
        expect(control(html, words.background)).toEqual(ON_THE_MAC);
        expect(html).not.toContain(NOTE);
        const line = html.indexOf(COMMITTING);
        expect(line).toBeGreaterThan(-1);
        expect(line).toBeLessThan(html.indexOf('role="tablist"'));
    });

    it("shows a group's task's changes, by its repositories", async () => {
        initial.projects = grouped();
        const html = await panelOf(6);
        expect(control(html, words.changes)?.off).toBe(false);
        expect(html).toContain("login.ts");
        expect(html).toContain(COMMITTING);
        expect(calls.made).toContain("taskChanges");
        expect(refused()).toEqual([]);
    });

    it("leaves a chat's note as it was: it has no changes", async () => {
        const html = await panelOf(6);
        expect(html).toContain(NOTE);
        expect(html).not.toContain('role="tablist"');
        expect(html).not.toContain(COMMITTING);
    });

    it("has the note where the Mac serves no changes yet", async () => {
        const { remote } = api;
        if (!remote) {
            throw new Error("the window is not paired");
        }
        const serves = remote.offers;
        vi.spyOn(remote, "offers").mockImplementation(
            (command) => command !== "task_changes" && serves(command),
        );
        const html = await panelOf(FIX.session);
        expect(html).toContain(NOTE);
        expect(html).not.toContain('role="tablist"');
        expect(calls.made).not.toContain("taskChanges");
    });
});

describe("the Changes tab of a paired window", () => {
    const FILES = ["public/logo.png", "docs/scan.tiff", "README.md", "src/auth/login.ts"];

    it("asks the Mac for nothing it refuses, whatever is unfolded", async () => {
        unfolded.paths = FILES;
        const html = await panelOf(FIX.session);
        expect(refused()).toEqual([]);
        expect(calls.made.filter((method) => method === "taskDiff")).toHaveLength(FILES.length);
        expect(html).toContain("isLoginPage");
    });

    it("shows a picture and a page as their diffs, their other ways greyed out", async () => {
        unfolded.paths = FILES;
        const html = await panelOf(FIX.session);
        for (const way of ["Side by side", "Swipe", "Onion skin", "Preview", "Open in viewer"]) {
            expect(control(html, way), way).toEqual(ON_THE_MAC);
        }
        expect(control(html, "Diff")).toEqual({ off: false, title: undefined });
        expect(html).toContain("Binary files a/public/logo.png");
    });

    it("greys out the editor and who wrote each line, and holds no gutter for it", async () => {
        unfolded.paths = ["src/auth/login.ts"];
        const html = await panelOf(FIX.session);
        expect(control(html, "Opens src/auth/login.ts in your editor")).toEqual(ON_THE_MAC);
        expect(control(html, words.whoWroteIt)).toEqual(ON_THE_MAC);
        expect(html).not.toContain("data-authors");
    });

    it("shows one turn's changes, and says of a file git ignores since that it does", async () => {
        initial.turnShown = { [FIX.session]: 0 };
        unfolded.paths = [".env.local"];
        const html = await panelOf(FIX.session);
        expect(html).toContain("SESSION_NAME=made-up-for-the-sample");
        expect(html).toContain("Git ignores this file");
        expect(html).not.toContain("logo.png");
        expect(calls.made).not.toContain("taskChanges");
        expect(refused()).toEqual([]);
    });

    it("holds the room of the turns, of what can be done and of the list while they are read", () => {
        initial.selectedSessionId = FIX.session;
        const html = drawn(createElement(TaskPanel, { width: 320, onResize: () => undefined }));
        expect(html).toContain("changes-pick-skeleton");
        expect(html).toContain(words.readingChanges);
        expect(control(html, words.expandAll)?.off).toBe(true);
        // Nor is a turn's place taken by the whole task's while it is not known which it is.
        initial.turnShown = { [FIX.session]: 0 };
        reads.asked.clear();
        calls.made = [];
        drawn(createElement(TaskPanel, { width: 320, onResize: () => undefined }));
        expect(calls.made).not.toContain("taskChanges");
    });
});

describe("comments sent from a paired window", () => {
    const store = () => useStore.getState();
    const onLogin: ReviewComment = {
        path: "src/auth/login.ts",
        line: 14,
        side: "new",
        code: "    if (!session && !isLoginPage(request)) {",
        text: "Say why here.",
    };
    // In a file nobody has unfolded, on a line no diff has any longer.
    const onReadme: ReviewComment = {
        path: "README.md",
        line: 900,
        side: "new",
        code: "gone since",
        text: "Shorten th",
    };

    /** The review as it is now, and what its bar says. */
    function reviewed(): { review: Review; bar: string } {
        initial.reviews = store().reviews;
        initial.selectedSessionId = FIX.session;
        let review: Review | undefined;
        drawn(createElement(Probe, { tell: (one) => (review = one) }));
        if (!review) {
            throw new Error("nothing was drawn");
        }
        const html = drawn(createElement(ReviewBar, { taskId: FIX.task }));
        return { review, bar: html.replace(/<[^>]*>/g, " ") };
    }
    const settled = () => new Promise((done) => setTimeout(done, 0));

    beforeEach(() => {
        const projects = sampleProjects().map((project) => ({
            ...project,
            tasks: project.tasks.map((task) => ({
                ...task,
                sessions: task.sessions.map((one) => ({ ...one, status: "idle" as const })),
            })),
        }));
        useStore.setState({
            projects,
            reviews: {},
            events: { [FIX.session]: [] },
            selectedSessionId: FIX.session,
            link: LINK_UP,
            problem: null,
        });
        vi.spyOn(api, "sessionSend").mockResolvedValue();
    });

    it("go as one message, and what goes is what the bar counts: half written, folded or gone", async () => {
        store().comment(FIX.task, onLogin);
        store().comment(FIX.task, onReadme);
        const { review, bar } = reviewed();
        expect(bar).toContain("2 comments");
        expect(review.comments).toEqual([onLogin, onReadme]);
        const counted = reviewMessage(review.comments);
        review.send();
        await settled();
        expect(api.sessionSend).toHaveBeenCalledTimes(1);
        const [id, message] = vi.mocked(api.sessionSend).mock.calls[0] ?? [];
        expect(id).toBe(FIX.session);
        expect(message).toBe(counted);
        expect(message).toContain("README.md:900\n> gone since\nShorten th");
        expect(message).toContain("Say why here.");
        expect(reviewed().bar).toBe("");
    });

    it("are kept side by side at one number on other code, and emptied one by one", async () => {
        const before = { ...onLogin, code: "    if (!session) {", text: "Handle no session." };
        store().comment(FIX.task, before);
        store().comment(FIX.task, onLogin);
        const { review, bar } = reviewed();
        expect(bar).toContain("2 comments");
        expect(review.comments).toEqual([before, onLogin]);
        review.send();
        await settled();
        const message = vi.mocked(api.sessionSend).mock.calls[0]?.[1];
        expect(message).toContain("src/auth/login.ts:14\n> if (!session) {\nHandle no session.");
        expect(message).toContain("Say why here.");

        store().comment(FIX.task, before);
        store().comment(FIX.task, onLogin);
        store().comment(FIX.task, { ...onLogin, text: "" });
        expect(reviewed().review.comments).toEqual([before]);
        expect(reviewed().bar).toContain("1 comment ");
    });

    it("leave out the line of a file git ignores", async () => {
        const diff = await api.sessionTurnDiff(FIX.session, 0, ".env.local");
        const line = parseDiff(diff.text).find((one) => one.text.startsWith("SESSION_NAME"));
        const made = line && diffComment(".env.local", line, "Rename it.", diff.ignored);
        if (!made) {
            throw new Error("the sample has no such line");
        }
        store().comment(FIX.task, made);
        reviewed().review.send();
        await settled();
        const message = vi.mocked(api.sessionSend).mock.calls[0]?.[1];
        expect(message).toContain("Rename it.");
        expect(message).toContain(".env.local:2");
        expect(message).not.toContain("made-up-for-the-sample");
    });

    it("go once, however often Send is pressed", async () => {
        store().comment(FIX.task, onLogin);
        const { review } = reviewed();
        review.send();
        review.send();
        await settled();
        expect(api.sessionSend).toHaveBeenCalledTimes(1);
    });

    it.each([
        ["not sent", new NotSent(), "Not sent: the Mac cannot be reached right now."],
        ["sent, its answer lost", new AnswerLost(), "The Mac did not say whether it got this."],
    ])("come back when the message was %s, which is said", async (_, error, said) => {
        vi.mocked(api.sessionSend).mockRejectedValue(error);
        store().comment(FIX.task, onLogin);
        store().comment(FIX.task, onReadme);
        reviewed().review.send();
        // Written while it is under way: one on a line that comes back, and one on another.
        store().comment(FIX.task, { ...onLogin, text: "And test it." });
        store().comment(FIX.task, { ...onLogin, line: 15, code: "}", text: "New." });
        await settled();
        expect(store().problem).toBe(said);
        const back = store().reviews[FIX.task] ?? [];
        expect(back).toHaveLength(3);
        expect(back).toContainEqual(onReadme);
        expect(back).toContainEqual({ ...onLogin, text: "Say why here.\n\nAnd test it." });
        expect(reviewed().bar).toContain("3 comments");
    });

    it("do not come back to a task that is gone", async () => {
        vi.mocked(api.sessionSend).mockRejectedValue(new NotSent());
        store().comment(FIX.task, onLogin);
        reviewed().review.send();
        useStore.setState({ projects: [] });
        await settled();
        expect(store().reviews[FIX.task]).toBeUndefined();
    });
});
