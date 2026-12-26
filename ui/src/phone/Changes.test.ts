import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerLost, LINK_UP, type LinkStanding } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { AgentEvent, Project, Session } from "../api/types";
import { HostAway } from "../components/NeedsHost";
import { Touch } from "../components/touch";
import { type Review, useReview } from "../components/useReview";
import { drawnWords } from "../drawnWords";
import { type ReviewComment, reviewMessage } from "../review";
import { CONVERSATION_SHOWN, type PhoneShows, useStore } from "../store";
import { findSession } from "../tree";
import { wordsFor } from "../wording";
import { CommentsSheet } from "./CommentsSheet";
import { Conversation } from "./Conversation";
import { SheetRoom } from "./Sheet";

// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));

// The window is one in a browser elsewhere, paired with the Mac. Every call it makes is noted.
const calls = vi.hoisted(() => ({ made: [] as string[] }));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    const noted = Object.entries(createMockApi("?remote")).map(([method, call]) =>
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

// What the screens read is asked for as they are drawn, and is there the next time they are.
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
const store = () => useStore.getState();

const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };

/** The sample's session on `fix-login-redirect`, and one in a chat. */
const FIX = { task: 1, session: 1 };
const CHAT = 6;

const ASKS: AgentEvent[] = [
    { type: "text", text: "First I look at the login." },
    { type: "tool_use", id: "t", name: "Bash", input: { command: "ls" } },
    {
        type: "permission_request",
        request_id: "r",
        tool_name: "Bash",
        input: { command: "ls" },
        description: null,
    },
];

const onLogin: ReviewComment = {
    path: "src/auth/login.ts",
    line: 14,
    side: "new",
    code: "    if (!session && !isLoginPage(request)) {",
    text: "Say why here.",
};
// In a file git ignores, on a line no diff has any longer.
const onEnv: ReviewComment = {
    path: ".env.local",
    line: 900,
    side: "new",
    code: "NAME=made-up",
    text: "Not in here",
    unquoted: true,
};

function session(id: number): Session {
    const found = findSession(initial.projects, id);
    if (!found) {
        throw new Error("the sample has no such session");
    }
    return found;
}

function drawn(node: ReactNode, link: LinkStanding = LINK_UP): string {
    initial.link = link;
    return renderToStaticMarkup(
        createElement(Touch, { value: true }, createElement(HostAway, { value: !link.up }, node)),
    );
}

const conversation = (id: number) =>
    createElement(Conversation, { session: session(id), onBack: () => undefined });

/** The conversation of session `id` as it shows `shows`, once all it asks for was read. */
async function conversationOf(id: number, shows: Partial<PhoneShows>, link?: LinkStanding) {
    initial.selectedSessionId = id;
    initial.phoneShows = { [id]: { ...CONVERSATION_SHOWN, ...shows } };
    let html = drawn(conversation(id), link);
    for (let asked = 0; asked < reads.asked.size; ) {
        asked = reads.asked.size;
        await Promise.all(reads.asked.values());
        html = drawn(conversation(id), link);
    }
    return html;
}

/** The sheet of all comments, opened from the whole of what the storefront's task changed. */
const sheetOf = (sessionId: number) =>
    drawn(
        createElement(
            SheetRoom,
            { value: {} as HTMLElement },
            createElement(CommentsSheet, {
                sessionId,
                source: { kind: "task", project: "storefront", task: "fix-login-redirect" },
                onClose: () => undefined,
            }),
        ),
    );

/** The words on each button of `html`, whatever is off. */
const buttons = (html: string) =>
    Array.from(html.matchAll(/<button\b[^>]*>(.*?)<\/button>/g), ([, inside = ""]) =>
        drawnWords(inside),
    );

/** What the foot says, without what holds its room. */
function footOf(html: string): string {
    const foot = html.slice(html.indexOf('class="phone-review"'));
    return drawnWords(foot.replace(/<span class="phone-review-room".*?<\/span>/, ""), "|");
}

/** The sample with a group's task in place of the chat, `fix-login-redirect` and another in it. */
function grouped(): Project[] {
    const projects = sampleProjects();
    const chats = projects.find((one) => one.chats);
    const [asked] = chats?.tasks ?? [];
    const fix = projects.find((one) => one.name === "storefront")?.tasks[0];
    const lint = projects.find((one) => one.name === "bonsai-lint")?.tasks[0];
    if (!(chats && asked && fix && lint)) {
        throw new Error("the sample has no such tasks");
    }
    fix.group_task = asked.id;
    lint.group_task = asked.id;
    const members = ["storefront", "bonsai-lint"];
    Object.assign(chats, { name: "shop", chats: false, group: true, members });
    return projects;
}

/** The group's own task, and its second member. */
function groupIds() {
    const of = (name: string) => initial.projects.find((one) => one.name === name)?.tasks[0]?.id;
    const [group, second] = [of("shop"), of("bonsai-lint")];
    if (group === undefined || second === undefined) {
        throw new Error("there is no such group");
    }
    return { group, second };
}

/** `projects` with every session changed by `change`. */
const withSessions = (projects: Project[], change: Partial<Session>): Project[] =>
    projects.map((project) => ({
        ...project,
        tasks: project.tasks.map((task) => ({
            ...task,
            sessions: task.sessions.map((one) => ({ ...one, ...change })),
        })),
    }));

beforeEach(() => {
    initial.projects = sampleProjects();
    initial.snoozeNow = Date.now();
    initial.events = { [FIX.session]: ASKS, [CHAT]: [] };
    initial.reviews = {};
    calls.made = [];
    reads.said.clear();
    reads.asked.clear();
});
afterEach(() => {
    Object.assign(initial, before);
    vi.restoreAllMocks();
});

describe("the tabs of a conversation", () => {
    it("are there where the task has changes, a group's too, and not in a chat or for a helper", async () => {
        const tabs = (html: string) => html.includes('role="tablist"');
        expect(tabs(await conversationOf(FIX.session, {}))).toBe(true);
        expect(tabs(await conversationOf(CHAT, { tab: "changes" }))).toBe(false);
        initial.projects = grouped();
        expect(tabs(await conversationOf(CHAT, {}))).toBe(true);
        initial.projects = withSessions(sampleProjects(), { interactive: true });
        expect(tabs(await conversationOf(FIX.session, { tab: "changes" }))).toBe(false);
    });

    it("read no changes while the conversation is shown", async () => {
        await conversationOf(FIX.session, {});
        expect(calls.made).not.toContain("taskChanges");
        expect(calls.made).not.toContain("sessionTurns");
        await conversationOf(FIX.session, { tab: "changes" });
        expect(calls.made).toContain("taskChanges");
    });

    it("dock what the agent asks in both, over the message box or what sends the comments", async () => {
        for (const [tab, under] of [
            ["talk", "phone-composer"],
            ["changes", "phone-review"],
        ] as const) {
            const html = await conversationOf(FIX.session, { tab });
            const dock = html.indexOf('class="phone-dock"');
            expect(dock, tab).toBeGreaterThan(html.indexOf("phone-next-room"));
            expect(html.indexOf(under), tab).toBeGreaterThan(dock);
            expect(html).toContain("Allow");
        }
    });

    it("carry how many comments are not sent yet, all of a group's together", async () => {
        const tab = async (id: number) =>
            buttons(await conversationOf(id, {})).find((one) => one.startsWith(words.changes));
        expect(await tab(FIX.session)).toBe(words.changes);
        initial.reviews = { [FIX.task]: [onLogin, onEnv] };
        expect(await tab(FIX.session)).toBe(`${words.changes}2, 2 comments not sent`);
        initial.projects = grouped();
        const { group, second } = groupIds();
        initial.reviews = { [FIX.task]: [onLogin, onEnv], [second]: [onLogin], [group]: [onEnv] };
        expect(await tab(CHAT)).toBe(`${words.changes}4, 4 comments not sent`);
    });

    it("say in words where the changes are, from a Mac that serves none", async () => {
        const { remote } = api;
        if (!remote) {
            throw new Error("the window is not paired");
        }
        const serves = remote.offers;
        vi.spyOn(remote, "offers").mockImplementation(
            (command) => command !== "task_changes" && serves(command),
        );
        const html = await conversationOf(FIX.session, { tab: "changes" });
        expect(html).toContain("What this task changed is in Swarmed on the Mac.");
        expect(html).toContain("Allow");
        expect(html).not.toContain("phone-review");
        expect(calls.made).not.toContain("taskChanges");
    });

    it("lie out of reach under an open file, with what the agent asks, and stay drawn", async () => {
        const file = {
            taskId: FIX.task,
            source: { kind: "task", project: "storefront", task: "fix-login-redirect" },
            path: "README.md",
            at: null,
        } as const;
        const open = await conversationOf(FIX.session, { tab: "changes", file });
        expect(open).toMatch(
            /<div class="phone-conversation-under" data-covered="true"[^>]* inert="">/,
        );
        expect(open).toContain("phone-dock");
        expect(open).toContain("login.ts");
        const closed = await conversationOf(FIX.session, { tab: "changes" });
        expect(closed).toMatch(
            /<div class="phone-conversation-under" data-covered="false" data-viewing="false">/,
        );
    });
});

describe("the list of changes", () => {
    it("has a row for each file, with its folder, its counts and its comments, and no diff", async () => {
        initial.reviews = { [FIX.task]: [onLogin, { ...onLogin, line: 15 }] };
        const html = await conversationOf(FIX.session, { tab: "changes" });
        const row = buttons(html).find((one) => one.includes("login.ts"));
        expect(row).toMatch(/^Mlogin\.ts, modifiedsrc\/auth\/2, 2 comments not sent\+\d+−\d+$/);
        expect(buttons(html).find((one) => one.includes("logo.png"))).toContain("binary");
        expect(calls.made).not.toContain("taskDiff");
        expect(html).toContain("Committing, pushing, the pull request and browsing files are in");
    });

    it("shows one turn's files where a turn is chosen", async () => {
        initial.turnShown = { [FIX.session]: 0 };
        const html = await conversationOf(FIX.session, { tab: "changes" });
        expect(calls.made).toContain("sessionTurnChanges");
        expect(calls.made).not.toContain("taskChanges");
        expect(calls.made).not.toContain("sessionTurnDiff");
        expect(html).toContain(".env.local");
        expect(html).not.toContain("logo.png");
    });

    it("holds the room of the turns and the files while they are first read", () => {
        initial.phoneShows = { [FIX.session]: { ...CONVERSATION_SHOWN, tab: "changes" } };
        const html = drawn(conversation(FIX.session));
        expect(html).toContain("changes-pick-skeleton");
        expect(html).toContain(words.readingChanges);
        expect(html.match(/phone-row phone-file-row/g)?.length).toBeGreaterThan(3);
    });

    it("shows a group's task one repository at a time, each with its comments", async () => {
        initial.projects = grouped();
        const { second } = groupIds();
        initial.reviews = { [second]: [onLogin] };
        const chosen = (html: string) =>
            /<button[^>]*data-value="([^"]*)"[^>]*aria-checked="true"/.exec(html)?.[1];
        const html = await conversationOf(CHAT, { tab: "changes" });
        expect(chosen(html)).toBe("storefront");
        expect(buttons(html)).toContain("bonsai-lint1, 1 comment not sent");
        const other = await conversationOf(CHAT, { tab: "changes", repository: "bonsai-lint" });
        expect(chosen(other)).toBe("bonsai-lint");
    });

    it("says why it could not be read, and while the Mac is away that it was not yet", async () => {
        vi.spyOn(api, "taskChanges").mockRejectedValue("git is not there");
        const html = await conversationOf(FIX.session, { tab: "changes" });
        expect(html).toContain("git is not there");
        const away = await conversationOf(FIX.session, { tab: "changes" }, DOWN);
        expect(away).toContain("These changes were not loaded yet.");
        expect(away).not.toContain("git is not there");
    });
});

describe("the foot of the changes", () => {
    it("says how to comment while there is none, and has no Send then", async () => {
        const html = await conversationOf(FIX.session, { tab: "changes" });
        expect(footOf(html)).toContain("Tap a line in a file to comment on it.");
        expect(buttons(html)).not.toContain("Send to the agent");
    });

    it("counts what it sends, and names what it does not", async () => {
        initial.projects = grouped();
        const { group, second } = groupIds();
        initial.reviews = { [FIX.task]: [onLogin, onEnv], [second]: [onLogin] };
        const html = await conversationOf(CHAT, { tab: "changes" });
        expect(footOf(html)).toContain("2 comments, 1 more in bonsai-lint");
        expect(buttons(html)).toContain("Send to the agent");
        // On a turn of the group's session, which goes in a message of its own.
        initial.reviews = { [group]: [onLogin] };
        const none = await conversationOf(CHAT, { tab: "changes" });
        expect(footOf(none)).toContain("1 comment on turns");
        expect(buttons(none)).not.toContain("Send to the agent");
    });

    it("sends nothing without the Mac, and says why where nothing else on the screen does", async () => {
        initial.reviews = { [FIX.task]: [onLogin] };
        initial.events = { [FIX.session]: [] };
        const html = await conversationOf(FIX.session, { tab: "changes" }, DOWN);
        expect(html).toMatch(/<fieldset class="needs-host" disabled=""><button[^>]*>Send to the/);
        expect(html).toMatch(/<button[^>]*class="phone-review-said"[^>]*><span>1 comment</);
        expect(footOf(html)).toContain("You can send them when the Mac can be reached.");
        initial.events = { [FIX.session]: ASKS };
        const asked = await conversationOf(FIX.session, { tab: "changes" }, DOWN);
        expect(asked).toContain("You can answer when the Mac can be reached.");
        expect(footOf(asked)).not.toContain("You can send");
    });

    it("says in words that some may have arrived, in room that is there all the time", async () => {
        const MAYBE = "Maybe sent already: the Mac did not say if it got them.";
        const room = `<span class="phone-review-room" aria-hidden="true">${MAYBE}</span>`;
        const none = await conversationOf(FIX.session, { tab: "changes" });
        expect(none).toContain(room);
        expect(footOf(none)).not.toContain(MAYBE);
        initial.reviews = { [FIX.task]: [{ ...onLogin, maybeSent: true }] };
        const html = await conversationOf(FIX.session, { tab: "changes" });
        expect(html).toContain(room);
        expect(footOf(html)).toContain(MAYBE);
    });
});

describe("the sheet of all comments", () => {
    it("lists them in the order they are sent in, where they are and what they say", () => {
        initial.reviews = { [FIX.task]: [onLogin, { ...onEnv, side: "old", maybeSent: true }] };
        const html = sheetOf(FIX.session);
        expect(buttons(html).slice(1)).toEqual([
            ".env.local:900 (removed), maybe sent alreadyNot in here",
            "src/auth/login.ts:14Say why here.",
            "Clear all 2",
        ]);
        expect(html).toContain("Look in the conversation before you send them again.");
        // What a file git ignores holds may be a secret.
        expect(html).not.toContain("NAME=");
    });

    it("does not say all of a single one", () => {
        initial.reviews = { [FIX.task]: [onLogin] };
        expect(buttons(sheetOf(FIX.session))).toContain("Clear it");
    });

    it("puts a group's under what they are sent with, each lot dropped by itself", () => {
        initial.projects = grouped();
        const { group, second } = groupIds();
        initial.reviews = { [FIX.task]: [onLogin], [second]: [onEnv], [group]: [onLogin] };
        const html = sheetOf(CHAT);
        const heads = Array.from(html.matchAll(/<h3>([^<]*)/g), ([, name]) => name);
        expect(heads).toEqual(["storefront", "bonsai-lint", "On turns"]);
        expect(buttons(html).filter((one) => one.startsWith("Clear"))).toEqual([
            "Clear 1 in storefront",
            "Clear 1 in bonsai-lint",
            "Clear 1 on turns",
        ]);
    });
});

describe("comments sent from the phone screens", () => {
    /** Sends the comments of task `taskId` as Send in the foot does. */
    async function send(taskId: number, sessionId: number) {
        initial.reviews = store().reviews;
        initial.selectedSessionId = sessionId;
        const reviews: Review[] = [];
        drawn(
            createElement(() => {
                reviews.push(useReview(taskId));
                return null;
            }),
        );
        reviews[0]?.send();
        await new Promise((done) => setTimeout(done, 0));
    }

    beforeEach(() => {
        const projects = withSessions(sampleProjects(), { status: "idle" });
        const events = { [FIX.session]: [] };
        const at = { projects, events, selectedSessionId: FIX.session };
        useStore.setState({ ...at, reviews: {}, link: LINK_UP, problem: null });
        vi.spyOn(api, "sessionSend").mockResolvedValue();
    });

    it("on two files, one of them ignored by git, arrive as the one message that was counted", async () => {
        store().comment(FIX.task, onLogin);
        store().comment(FIX.task, onEnv);
        initial.reviews = store().reviews;
        const html = await conversationOf(FIX.session, { tab: "changes" });
        expect(footOf(html)).toContain("2 comments");
        const counted = reviewMessage(store().reviews[FIX.task] ?? []);
        await send(FIX.task, FIX.session);
        expect(api.sessionSend).toHaveBeenCalledTimes(1);
        const [id, message] = vi.mocked(api.sessionSend).mock.lastCall ?? [];
        expect([id, message]).toEqual([FIX.session, counted]);
        expect(message).toContain("src/auth/login.ts:14");
        expect(message).toContain(".env.local:900 (its text left out: git ignores this file)");
        expect(message).not.toContain("NAME=");
        expect(store().reviews[FIX.task]).toBeUndefined();
    });

    it("of one repository leave another's where they are, and the tab still counts those", async () => {
        initial.projects = withSessions(grouped(), { status: "idle" });
        const { second } = groupIds();
        const events = { [CHAT]: [] };
        useStore.setState({ projects: initial.projects, events, selectedSessionId: CHAT });
        store().comment(FIX.task, onLogin);
        store().comment(second, onEnv);
        await send(FIX.task, CHAT);
        expect(api.sessionSend).toHaveBeenCalledTimes(1);
        expect(store().reviews).toEqual({ [second]: [onEnv] });
        initial.reviews = store().reviews;
        const html = await conversationOf(CHAT, { tab: "talk" });
        expect(buttons(html)).toContain(`${words.changes}1, 1 comment not sent`);
    });

    it("come back marked where the answer was lost", async () => {
        vi.mocked(api.sessionSend).mockRejectedValue(new AnswerLost());
        store().comment(FIX.task, onLogin);
        await send(FIX.task, FIX.session);
        expect(store().reviews[FIX.task]).toEqual([{ ...onLogin, maybeSent: true }]);
        expect(store().problem).not.toBeNull();
    });
});
