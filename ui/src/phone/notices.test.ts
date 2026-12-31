import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { LINK_UP, type LinkStanding, type PhoneApp, type RemoteLink } from "../api/client";
import type { Project, Session } from "../api/types";
import { Layers, type PageHistory } from "../back";
import { CONVERSATION_SHOWN, connect, type FileShown, useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { noticePressed, saysWaiting, useNotices } from "./notices";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("") };
});

const AWAY: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
const NO_HISTORY: PageHistory = {
    state: () => null,
    push: () => undefined,
    go: () => undefined,
    onArrived: () => undefined,
};
const FILE: FileShown = {
    taskId: 1,
    source: { kind: "task", project: "garden", task: "shed" },
    path: "shed.ts",
    at: null,
};

const store = () => useStore.getState();
const settled = () => vi.advanceTimersByTimeAsync(0);
const before = store();
const ends: (() => void)[] = [];

/** One that asks for a decision, unless it stands otherwise. */
const session = (id: number, status: Session["status"] = "waiting", more: Partial<Session> = {}) =>
    ({
        id,
        task_id: 1,
        status,
        unread: false,
        waits_on: null,
        title: `s${id}`,
        snoozed_until: null,
        active_at: 0,
        status_since: 0,
        ...more,
    }) as Session;

/** A host with `sessions`, all of one task. */
const listing = (...sessions: Session[]) =>
    [
        {
            name: "garden",
            tasks: [{ id: 1, name: "shed", sessions, archived: false, done_at: null }],
        },
    ] as unknown as Project[];

beforeEach(() => {
    vi.useFakeTimers();
    vi.stubGlobal("document", new EventTarget());
    useStore.setState({ ...useStore.getInitialState(), onePane: true });
});
afterEach(() => {
    for (const end of ends.splice(0)) {
        end();
    }
    forgotten();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    vi.useRealTimers();
    delete api.remote;
    useStore.setState(before, true);
});

/**
 * A page connected to a host that lists `projects`, or that says why it lists none, over a link the
 * test takes down and brings up.
 */
function linked(projects: Project[] | string) {
    let standing: LinkStanding = LINK_UP;
    const listeners = new Set<() => void>();
    api.remote = {
        standing: () => standing,
        onStanding: (listener: () => void) => {
            listeners.add(listener);
            return () => listeners.delete(listener);
        },
        retry: () => undefined,
    } as unknown as RemoteLink;
    const overview = vi.spyOn(api, "overview");
    if (typeof projects === "string") {
        overview.mockRejectedValue(projects);
    } else {
        overview.mockResolvedValue(projects);
    }
    ends.push(connect(api));
    const link = (next: LinkStanding) => {
        standing = next;
        for (const listener of listeners) {
            listener();
        }
    };
    return { link, overview };
}

describe("the sessions that still wait", () => {
    /** What an app is told from now on. */
    function told() {
        const waiting = vi.fn<PhoneApp["waiting"]>();
        ends.push(saysWaiting({ waiting }));
        return () => waiting.mock.calls.map(([sessions]) => sessions);
    }

    it("are said once they were read, and each time they change", async () => {
        const lists = told();
        const { overview } = linked(
            listing(session(15), session(12, "errored"), session(3, "working")),
        );
        expect(lists()).toEqual([]);
        await settled();
        expect(lists()).toEqual([[12, 15]]);
        overview.mockResolvedValue(listing(session(12, "idle", { unread: true })));
        await store().refresh(api);
        expect(lists()).toEqual([[12, 15], [12]]);
        overview.mockResolvedValue(listing(session(12, "idle")));
        await store().refresh(api);
        expect(lists()).toEqual([[12, 15], [12], []]);
    });

    it("are not said again as something else changes", async () => {
        const lists = told();
        linked(listing(session(12)));
        await settled();
        useStore.setState({ projects: listing(session(12), session(3, "working")) });
        useStore.setState({ phoneTab: "tasks", snoozeNow: Date.now() + 1 });
        expect(lists()).toEqual([[12]]);
    });

    it("do not have the one that is open on the page", async () => {
        const lists = told();
        linked(listing(session(12), session(15)));
        await settled();
        await store().open(api, 12);
        store().startNew();
        expect(lists()).toEqual([[12, 15], [15], [12, 15]]);
    });

    it("do not have one that sleeps, until it wakes", async () => {
        vi.setSystemTime(1_000_000);
        const lists = told();
        linked(listing(session(12), session(15, "waiting", { snoozed_until: 2000 })));
        await settled();
        vi.setSystemTime(2_000_000);
        store().wakeDue();
        expect(lists()).toEqual([[12], [12, 15]]);
    });

    it("are said again after each new link, once they were read over it", async () => {
        const lists = told();
        const { link, overview } = linked(listing(session(12)));
        await settled();
        link(AWAY);
        useStore.setState({ projects: listing(session(12), session(15)) });
        await settled();
        expect(lists()).toEqual([[12]]);
        let answer: (projects: Project[]) => void = () => undefined;
        overview.mockImplementation(
            () =>
                new Promise((done) => {
                    answer = done;
                }),
        );
        link(LINK_UP);
        await settled();
        expect(lists()).toEqual([[12]]);
        answer(listing(session(12)));
        await settled();
        expect(lists()).toEqual([[12], [12]]);
    });

    it("are not said by a page that could read none", async () => {
        const lists = told();
        linked("no such table: projects");
        await settled();
        expect(store().load).toEqual({ error: "no such table: projects" });
        expect(lists()).toEqual([]);
    });
});

describe("a notice that was pressed", () => {
    const open = vi.fn(async (_: unknown, id: number) =>
        useStore.setState({ selectedSessionId: id, panes: [id] }),
    );
    /** What the host answers once the test says so: the sessions there are by then. */
    let answer: (projects: Project[]) => Promise<void>;
    let layers: Layers;

    beforeEach(() => {
        open.mockClear();
        layers = new Layers(NO_HISTORY);
        const refresh = vi.fn(
            () =>
                new Promise<void>((done) => {
                    answer = async (projects) => {
                        useStore.setState({ projects });
                        done();
                        await settled();
                    };
                }),
        );
        useStore.setState({
            projects: listing(session(5), session(12)),
            load: "ready",
            phoneTab: "tasks",
            open,
            refresh,
        });
    });

    /** Opens a sheet or a dialog, and gives what tells whether it was closed. */
    function lays(over: boolean) {
        const close = vi.fn();
        const gone = layers.add({ place: layers.nextPlace(), over, close });
        close.mockImplementation(gone);
        return close;
    }
    /** The link comes, and what was read over it with it. */
    const comes = (projects: Project[]) =>
        useStore.setState({ projects, load: "ready", link: LINK_UP });
    const opened = () => open.mock.calls.map(([, id]) => id);

    it("opens its session at once where the page knows it, with home under it", () => {
        noticePressed(12, layers);
        expect(opened()).toEqual([12]);
        expect(store().phoneTab).toBe("waiting");
        expect(store().refresh).not.toHaveBeenCalled();
    });

    it("does so without a link too", () => {
        useStore.setState({ link: AWAY });
        noticePressed(12, layers);
        expect(opened()).toEqual([12]);
    });

    it("closes the sheets and dialogs, and nothing of another conversation", () => {
        useStore.setState({
            selectedSessionId: 5,
            panes: [5],
            phoneShows: { 5: { ...CONVERSATION_SHOWN, file: FILE } },
        });
        const [file, sheet, dialog] = [lays(false), lays(true), lays(true)];
        noticePressed(12, layers);
        expect(dialog).toHaveBeenCalledBefore(sheet);
        expect(file).not.toHaveBeenCalled();
        expect(store().phoneShows[5]?.file).toBe(FILE);
    });

    it("shows what was said in its session, whatever that was left with", () => {
        const left = { "task:shed.ts": { top: 40, left: 0 } };
        const shows = { ...CONVERSATION_SHOWN, tab: "changes" as const, file: FILE, left };
        useStore.setState({ phoneShows: { 12: { ...shows, view: "v" } } });
        noticePressed(12, layers);
        expect(store().phoneShows[12]).toEqual({ ...CONVERSATION_SHOWN, left });
    });

    it("has the sessions read anew for one that the page does not know", async () => {
        noticePressed(30, layers);
        expect(store().refresh).toHaveBeenCalledExactlyOnceWith(api);
        expect(opened()).toEqual([]);
        expect(store().phoneTab).toBe("tasks");
        await answer(listing(session(12), session(30)));
        expect(opened()).toEqual([30]);
        expect(store().phoneTab).toBe("waiting");
    });

    it("leads home where there is no such session", async () => {
        useStore.setState({ selectedSessionId: 5, panes: [5] });
        const sheet = lays(true);
        noticePressed(30, layers);
        await answer(listing(session(5), session(12)));
        expect(opened()).toEqual([]);
        expect(sheet).toHaveBeenCalledOnce();
        expect(store()).toMatchObject({ phoneTab: "waiting", selectedSessionId: null });
    });

    it("waits for a link, and for what is read over it", () => {
        useStore.setState({ link: AWAY });
        noticePressed(30, layers);
        useStore.setState({ snoozeNow: 1 });
        expect(opened()).toEqual([]);
        comes(listing(session(12), session(30)));
        expect(opened()).toEqual([30]);
        expect(store().refresh).not.toHaveBeenCalled();
    });

    it("waits for the first listing of a page that just began", () => {
        useStore.setState({ projects: [], load: "loading", phoneTab: null });
        noticePressed(30, layers);
        expect(opened()).toEqual([]);
        comes(listing(session(30)));
        expect(opened()).toEqual([30]);
    });

    it("waits for the next link where this one is lost as it reads", async () => {
        noticePressed(30, layers);
        useStore.setState({ link: AWAY });
        await answer(store().projects);
        expect(store().phoneTab).toBe("tasks");
        comes(listing(session(30)));
        expect(opened()).toEqual([30]);
    });

    it("opens once, and is nothing any more after that", async () => {
        noticePressed(30, layers);
        comes(listing(session(30)));
        store().startNew();
        await answer(listing(session(12), session(30)));
        expect(opened()).toEqual([30]);
        expect(store().selectedSessionId).toBeNull();
    });

    it("gives way to the one pressed next", () => {
        useStore.setState({ link: AWAY });
        noticePressed(30, layers);
        noticePressed(31, layers);
        comes(listing(session(30), session(31)));
        expect(opened()).toEqual([31]);
    });

    const elsewhere: [string, () => unknown][] = [
        ["on another tab", () => store().showPhoneTab("new")],
        ["in another conversation", () => open(api, 12)],
        ["back at the list", () => store().startNew()],
        ["at the changes", () => store().showOnPhone(5, { tab: "changes" })],
        ["in a file", () => store().showOnPhone(5, { file: FILE })],
        ["in a sheet", () => lays(true)],
        ["done with a sheet", () => layers.add({ place: 9, over: true, close: vi.fn() })()],
    ];
    it.each(elsewhere)("opens nothing once the user is %s", async (_, go) => {
        useStore.setState({ link: AWAY, selectedSessionId: 5, panes: [5] });
        noticePressed(30, layers);
        go();
        open.mockClear();
        const { phoneTab, selectedSessionId } = store();
        comes(listing(session(5), session(12), session(30)));
        expect(opened()).toEqual([]);
        expect(store()).toMatchObject({ phoneTab, selectedSessionId });
    });

    /** The user types in a box, wherever that is. */
    const types = () => document.dispatchEvent(new Event("input"));

    it("opens nothing once the user has typed anything, with a link or without", async () => {
        noticePressed(30, layers);
        types();
        await answer(listing(session(12), session(30)));
        expect(opened()).toEqual([]);
        expect(store().phoneTab).toBe("tasks");

        useStore.setState({ link: AWAY });
        noticePressed(31, layers);
        types();
        comes(listing(session(12), session(31)));
        expect(opened()).toEqual([]);
        expect(store().phoneTab).toBe("tasks");
    });

    it("opens after what was typed before it was pressed", () => {
        useStore.setState({ link: AWAY });
        noticePressed(30, layers);
        types();
        noticePressed(31, layers);
        comes(listing(session(30), session(31)));
        expect(opened()).toEqual([31]);
    });

    it("opens where the conversation on the screen went by itself", () => {
        const shows = { 5: { ...CONVERSATION_SHOWN, tab: "changes" as const } };
        useStore.setState({ link: AWAY, selectedSessionId: 5, panes: [5], phoneShows: shows });
        noticePressed(30, layers);
        useStore.setState({ projects: listing(), selectedSessionId: null, panes: [] });
        comes(listing(session(30)));
        expect(opened()).toEqual([30]);
    });

    it("is no move of the user's to press the tab that is shown", () => {
        useStore.setState({ link: AWAY, phoneTab: null });
        noticePressed(30, layers);
        store().showPhoneTab("waiting");
        comes(listing(session(30)));
        expect(opened()).toEqual([30]);
    });
});

/** The screens' root, as far as notices go. */
function Root({ app, layers }: { app: PhoneApp | undefined; layers: Layers }) {
    useNotices(app, layers);
    return null;
}

describe("the screens in an app", () => {
    it("hear of notices and say what waits, for as long as they are drawn", () => {
        const pressed: ((session: number) => void)[] = [];
        const stop = vi.fn();
        const waiting = vi.fn();
        const app = {
            onOpen: (listener: (session: number) => void) => {
                pressed.push(listener);
                return stop;
            },
            waiting,
        } as unknown as PhoneApp;
        const open = vi.fn(async () => undefined);
        useStore.setState({ projects: listing(session(12)), load: "ready", open });
        const layers = new Layers(NO_HISTORY);
        drawnAgain(createElement(Root, { app, layers }));
        drawnAgain(createElement(Root, { app, layers }));
        expect(waiting.mock.calls).toEqual([[[12]]]);
        expect(pressed).toHaveLength(1);
        pressed[0]?.(12);
        expect(open).toHaveBeenCalledExactlyOnceWith(api, 12);
        // In a browser there is none.
        drawnAgain(createElement(Root, { app: undefined, layers }));
        expect(stop).toHaveBeenCalledOnce();
        useStore.setState({ projects: listing() });
        expect(waiting).toHaveBeenCalledOnce();
    });
});
