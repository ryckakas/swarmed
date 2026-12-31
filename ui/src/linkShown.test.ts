import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
    AnswerLost,
    type Api,
    LINK_UP,
    LinkError,
    type LinkStanding,
    NotSent,
    type RemoteLink,
} from "./api/client";
import { createMockApi } from "./api/mock";
import type { AgentEvent, Project } from "./api/types";
import { LinkShown, READ_AGAIN } from "./linkShown";
import { connect, reportUnasked, useStore } from "./store";

const GONE: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };

const REQUEST: AgentEvent = {
    type: "permission_request",
    request_id: "r1",
    tool_name: "Bash",
    input: { command: "ls" },
    description: null,
};

const store = () => useStore.getState();
const settled = () => vi.advanceTimersByTimeAsync(0);
const stops: (() => void)[] = [];

beforeEach(() => {
    vi.useFakeTimers();
    useStore.setState({ ...useStore.getInitialState(), onePane: true });
});

afterEach(() => {
    for (const stop of stops.splice(0)) {
        stop();
    }
    vi.useRealTimers();
});

/** Answers handed out one by one, as the test lets each go. */
function answers<T>() {
    const asked: { give: (value: T) => void; fail: (error: unknown) => void }[] = [];
    const ask = () => new Promise<T>((give, fail) => asked.push({ give, fail }));
    return { asked, ask };
}

/** A phone on the sample, connected over a link the test takes down and brings up. */
async function phone(own: Partial<Api> = {}) {
    const mock = createMockApi();
    const projects = await mock.overview();
    let standing: LinkStanding = LINK_UP;
    const listeners = new Set<() => void>();
    const retry = vi.fn();
    const remote = {
        standing: () => standing,
        onStanding: (listener: () => void) => {
            listeners.add(listener);
            return () => listeners.delete(listener);
        },
        retry,
    } as unknown as RemoteLink;
    let lagged = () => undefined as undefined;
    const overview = vi.fn<() => Promise<Project[]>>(async () => projects);
    const api: Api = {
        ...mock,
        overview,
        onEventsLagged: async (heard) => {
            lagged = () => void heard();
            return () => undefined;
        },
        ...own,
        remote,
    };
    let stop = connect(api);
    stops.push(() => stop());
    await settled();
    /** The window is drawn anew, with what `meanwhile` does while none is there. */
    const drawnAnew = (meanwhile?: () => void) => {
        stop();
        meanwhile?.();
        stop = connect(api);
    };
    const says = (next: LinkStanding) => {
        standing = next;
        for (const listener of listeners) {
            listener();
        }
    };
    /** A new link was made: as `http.ts` does, it is up, and right after everything is read again. */
    const made = () => {
        says(LINK_UP);
        lagged();
    };
    return { api, projects, overview, retry, says, made, drawnAnew };
}

describe("how the link stands on screen", () => {
    it("is down at once, and up once the tree was read over the new link", async () => {
        const { overview, projects, says, made } = await phone();
        const { asked, ask } = answers<Project[]>();
        overview.mockImplementation(ask);
        // Read before the link was lost, and answered only once it is back.
        void store().refresh(createReading(overview));
        says(GONE);
        expect(store().link).toEqual(GONE);
        made();
        expect(store().link).toEqual({ ...GONE, trying: true });
        expect(asked).toHaveLength(2);
        asked[0]?.give(projects);
        await settled();
        expect(store().link).toEqual({ ...GONE, trying: true });
        asked[1]?.give(projects);
        await settled();
        expect(store().link).toEqual(LINK_UP);
    });

    it("has the tree read where the old link turned out to hold, which reads nothing", async () => {
        const { overview, says } = await phone();
        overview.mockClear();
        says({ ...GONE, trying: true });
        says(LINK_UP);
        expect(store().link.up).toBe(false);
        await settled();
        expect(overview).toHaveBeenCalledTimes(1);
        expect(store().link).toEqual(LINK_UP);
    });

    it("stays down while the tree cannot be read, which is read again after a pause", async () => {
        const { overview, says, made } = await phone();
        overview.mockRejectedValue("the database is locked");
        says(GONE);
        made();
        await settled();
        expect(store().link).toEqual({ ...GONE, trying: true });
        const before = overview.mock.calls.length;
        await vi.advanceTimersByTimeAsync(READ_AGAIN);
        expect(overview).toHaveBeenCalledTimes(before + 1);
        overview.mockResolvedValue([]);
        // Asked for by hand, nothing is waited for.
        store().retryLink();
        await settled();
        expect(store().link).toEqual(LINK_UP);
        await vi.advanceTimersByTimeAsync(READ_AGAIN * 3);
        expect(overview).toHaveBeenCalledTimes(before + 2);
    });

    it("is not up by a tree answered as the link went down again", async () => {
        const { overview, projects, says, made } = await phone();
        const { asked, ask } = answers<Project[]>();
        overview.mockImplementation(ask);
        says(GONE);
        made();
        const again = { ...GONE, since: 2000 };
        says(again);
        asked[0]?.give(projects);
        await settled();
        expect(store().link).toEqual(again);
    });

    it("has the link tried by hand while that is what is missing", async () => {
        const { retry, says } = await phone();
        says(GONE);
        store().retryLink();
        expect(retry).toHaveBeenCalledTimes(1);
    });

    it("is up in the app's own windows, which have none", async () => {
        stops.push(connect(createMockApi()));
        await settled();
        expect(store().link).toEqual(LINK_UP);
        store().retryLink();
        expect(store().link).toEqual(LINK_UP);
    });
});

describe("a window drawn anew while it waits for the tree over a new link", () => {
    it("is up with the tree that it reads itself, and with no other", async () => {
        const { overview, projects, says, made, drawnAnew } = await phone();
        const { asked, ask } = answers<Project[]>();
        overview.mockImplementation(ask);
        says(GONE);
        made();
        drawnAnew();
        await settled();
        expect(store().link).toEqual({ ...GONE, trying: true });
        // One by the window before, one by this.
        expect(asked).toHaveLength(2);
        asked[0]?.give(projects);
        await settled();
        expect(store().link.up).toBe(false);
        asked[1]?.give(projects);
        await settled();
        expect(store().link).toEqual(LINK_UP);
    });

    it("reads the tree again where that fails, after a pause and by hand", async () => {
        const { overview, retry, says, made, drawnAnew } = await phone();
        overview.mockRejectedValue("the database is locked");
        says(GONE);
        made();
        drawnAnew();
        await settled();
        const before = overview.mock.calls.length;
        await vi.advanceTimersByTimeAsync(READ_AGAIN);
        expect(overview).toHaveBeenCalledTimes(before + 1);
        overview.mockResolvedValue([]);
        store().retryLink();
        await settled();
        expect(retry).not.toHaveBeenCalled();
        expect(store().link).toEqual(LINK_UP);
    });

    it("has a tree read where the only one under way was asked for before", async () => {
        const link = { standing: () => LINK_UP, onStanding: () => () => undefined, retry: vi.fn() };
        const tree = { last: () => 7, begin: vi.fn() };
        const show = vi.fn();
        const shown = new LinkShown(link, tree, GONE, show);
        await settled();
        expect(tree.begin).toHaveBeenCalledTimes(1);
        expect(shown.answered(7)).toBe(false);
        expect(shown.answered(8)).toBe(true);
        shown.stop();
    });
});

describe("a window drawn anew after the link changed with none there", () => {
    const LATER = { ...GONE, since: 2000 };

    it.each([
        { was: LINK_UP, screen: "up" },
        { was: GONE, screen: "down for longer" },
    ])("says that it is down, where the screen says $screen", async ({ was }) => {
        const { says, made, drawnAnew } = await phone();
        says(was);
        drawnAnew(() => says(LATER));
        expect(store().link).toEqual(LATER);
        made();
        expect(store().link).toEqual({ ...LATER, trying: true });
        await settled();
        expect(store().link).toEqual(LINK_UP);
    });

    it("is up once it read the tree, where the screen says down", async () => {
        const { says, drawnAnew } = await phone();
        says(GONE);
        drawnAnew(() => says(LINK_UP));
        expect(store().link).toEqual({ ...GONE, trying: true });
        await settled();
        expect(store().link).toEqual(LINK_UP);
    });
});

/** An `Api` of which only the tree is read. */
function createReading(overview: () => Promise<Project[]>): Api {
    return { ...createMockApi(), overview };
}

describe("what was loaded as the link is lost", () => {
    it("stays, though the tree cannot be read again", async () => {
        const { api, overview, projects, says } = await phone();
        expect(store().load).toBe("ready");
        overview.mockRejectedValue(new LinkError());
        says(GONE);
        await store().refresh(api);
        expect(store().load).toBe("ready");
        expect(store().projects).toEqual(projects);
        // The line says it already.
        expect(store().problem).toBeNull();
    });

    it("is only the failure where nothing was read yet, until the tree is", async () => {
        const overview = vi.fn<() => Promise<Project[]>>(() => Promise.reject(new LinkError()));
        const { says, made } = await phone({ overview });
        says(GONE);
        expect(store().load).toEqual({ error: "The Mac did not answer." });
        overview.mockResolvedValue([]);
        made();
        await settled();
        expect(store().load).toBe("ready");
    });
});

describe("what could not be read while the link was down", () => {
    it("is read once it is up: the open conversation and its queue", async () => {
        const sessionEvents = vi.fn<Api["sessionEvents"]>(() => Promise.reject(new LinkError()));
        const sessionQueue = vi.fn<Api["sessionQueue"]>(() => Promise.reject(new LinkError()));
        const { api, says } = await phone({ sessionEvents, sessionQueue });
        says(GONE);
        await store().open(api, 4);
        store().readQueue(api, 4);
        await settled();
        expect(store().events[4]).toBeUndefined();
        expect(store().problem).toBeNull();
        sessionEvents.mockResolvedValue({ events: [REQUEST], upto: 3 });
        sessionQueue.mockResolvedValue([]);
        says(LINK_UP);
        await settled();
        expect(store().events[4]).toEqual([REQUEST]);
        expect(store().queues[4]).toEqual([]);
        // Nothing is owed any more.
        sessionQueue.mockClear();
        says(GONE);
        says(LINK_UP);
        await settled();
        expect(sessionQueue).not.toHaveBeenCalled();
    });

    it("is read again with a new link, a history that was being read meanwhile too", async () => {
        const { asked, ask } = answers<{ events: AgentEvent[]; upto: number }>();
        const sessionQueue = vi.fn<Api["sessionQueue"]>(async () => []);
        const { api, says, made } = await phone({ sessionEvents: ask as never, sessionQueue });
        void store().open(api, 4);
        await settled();
        says(GONE);
        made();
        expect(sessionQueue).toHaveBeenCalledWith(4);
        // Of before the link was lost: what was heard of the session since is not in it.
        asked[0]?.give({ events: [], upto: 1 });
        await settled();
        asked[1]?.give({ events: [REQUEST], upto: 3 });
        await settled();
        expect(store().events[4]).toEqual([REQUEST]);
    });
});

describe("an answer the Mac did not say whether it got", () => {
    const history = (...events: AgentEvent[]) => ({ events, upto: 3 });

    it("holds its request until the conversation was read again over the new link", async () => {
        const sessionEvents = vi.fn<Api["sessionEvents"]>(async () => history(REQUEST));
        const { api, says } = await phone({ sessionEvents });
        await store().open(api, 4);
        says(GONE);
        store().answerLost(api, 4, "r1");
        await settled();
        expect(store().lostAnswers).toEqual({ 4: ["r1"] });
        sessionEvents.mockResolvedValue(history());
        // Up without a new link, which would have everything read again by itself.
        says(LINK_UP);
        await settled();
        expect(store().events[4]).toEqual([]);
        expect(store().lostAnswers).toEqual({});
    });

    it("is looked up at once where the link stayed up, and not by a read begun before", async () => {
        const { asked, ask } = answers<{ events: AgentEvent[]; upto: number }>();
        const { api } = await phone({ sessionEvents: ask as never });
        void store().open(api, 4);
        await settled();
        store().answerLost(api, 4, "r1");
        asked[0]?.give(history(REQUEST));
        await settled();
        expect(store().lostAnswers).toEqual({ 4: ["r1"] });
        asked[1]?.give(history(REQUEST));
        await settled();
        // It waits still, and can be pressed again.
        expect(store().events[4]).toEqual([REQUEST]);
        expect(store().lostAnswers).toEqual({});
    });

    it("is looked up by its card too, which reads only what the session asks", async () => {
        const { asked, ask } = answers<{ events: AgentEvent[]; upto: number }>();
        const { api } = await phone({ sessionEvents: ask as never });
        const first = store().followAsked(api, 4);
        store().answerLost(api, 4, "r1");
        asked[0]?.give(history(REQUEST));
        await settled();
        expect(store().asked[4]).toBeUndefined();
        asked[1]?.give(history());
        await first;
        expect(store().asked[4]?.events).toEqual([]);
        expect(store().lostAnswers).toEqual({});
    });
});

describe("a session shown while the link is down", () => {
    it("has nobody told that the Mac could not note it as read", async () => {
        const mark = vi.fn<Api["sessionMarkRead"]>(() => Promise.reject(new NotSent()));
        const { api, projects, says } = await phone({ sessionMarkRead: mark });
        useStore.setState({ onePane: false });
        const session = projects.flatMap((one) => one.tasks).flatMap((task) => task.sessions)[0];
        if (!session) {
            throw new Error("the sample has a session");
        }
        session.unread = true;
        await store().refresh(api);
        says(GONE);
        store().markRead(api, session.id);
        await settled();
        expect(mark).toHaveBeenCalledTimes(1);
        // In no window, as nobody pressed anything.
        expect(store().problem).toBeNull();
    });
});

describe("what is sent without a press", () => {
    it("says nothing of a link that is down, on no screen, and anything else", async () => {
        const { says } = await phone();
        says(GONE);
        for (const onePane of [true, false]) {
            useStore.setState({ onePane });
            for (const error of [new LinkError(), new NotSent(), new AnswerLost()]) {
                reportUnasked(error);
            }
            expect(store().problem).toBeNull();
        }
        reportUnasked("no session 9");
        expect(store().problem).toBe("no session 9");
    });
});

describe("a problem with the link", () => {
    it("is left to the line on the phone screens while the link is down", async () => {
        const { says } = await phone();
        says(GONE);
        store().report(new LinkError());
        expect(store().problem).toBeNull();
        // Someone pressed that: what became of it, the line does not say.
        store().report(new NotSent("Not sent: the Mac did not answer what came before it."));
        expect(store().problem).toContain("did not answer what came before it");
        store().report(new AnswerLost());
        expect(store().problem).toBe("The Mac did not say whether it got this.");
        store().report("no session 9");
        expect(store().problem).toBe("no session 9");
    });

    it("is said in words once the link is up, and in the full window always", async () => {
        const { says } = await phone();
        store().report(new LinkError());
        expect(store().problem).toBe("The Mac did not answer.");
        says(GONE);
        useStore.setState({ onePane: false, problem: null });
        store().report(new NotSent());
        expect(store().problem).toBe("Not sent: the Mac cannot be reached right now.");
    });
});
