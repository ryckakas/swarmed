import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppShare, AppShares, SharedContent } from "../api/client";
import { sampleProjects } from "../api/mock";
import { Layers, type PageHistory } from "../back";
import { CHATS } from "../chats";
import { handOverDrafts } from "../keepDrafts";
import type { NewPlace } from "../phoneNew";
import { type Draft, NO_DRAFT } from "../sending";
import { CONVERSATION_SHOWN, useStore } from "../store";
import type { Made } from "./pixels";
import {
    asksWhere,
    closeShare,
    dropShare,
    type Goal,
    putShare,
    useShare,
    whatWaits,
} from "./share";

/** The names of all that was asked of the host, and what is being drawn until a test has it done. */
const { asked, drawing } = vi.hoisted(() => ({
    asked: [] as string[],
    drawing: [] as ((made: Made) => void)[],
}));
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    const host = createMockApi("") as unknown as Record<string, unknown>;
    const noted = (name: string) => {
        const call = host[name];
        return typeof call !== "function"
            ? call
            : (...given: unknown[]) => {
                  asked.push(name);
                  return call(...given);
              };
    };
    return { api: new Proxy(host, { get: (_, name) => noted(String(name)) }) };
});
vi.mock("./pixels", () => ({
    makeSmaller: () => new Promise<Made>((done) => drawing.push(done)),
}));
vi.mock("../keepDrafts", () => ({ handOverDrafts: vi.fn() }));

const NO_HISTORY: PageHistory = {
    state: () => null,
    push: () => undefined,
    go: () => undefined,
    onArrived: () => undefined,
};
const SHARE: AppShare = { id: 3, hasText: true, images: 2, again: false };
const CONTENT: SharedContent = {
    text: "See https://example.com/a?b=1",
    images: ["/share/a1", "/share/b2"],
};
const MADE: Made = { data: "AAAA", size: { width: 4, height: 3 } };

const projects = sampleProjects();
const shop = projects.find(({ chats, group, tasks }) => !(chats || group) && tasks[0]);
const task = shop?.tasks.find(({ sessions }) => sessions.length > 0);
const session = task?.sessions[0]?.id;
if (!(shop && task) || session === undefined) {
    throw new Error("the sample has no repository with a session");
}
const NEW_TASK: NewPlace = { home: shop.name };
const NEW_CHAT: NewPlace = { home: CHATS };
const TO_SESSION: Goal = { session };

const store = () => useStore.getState();
const settled = () => new Promise((done) => setTimeout(done, 0));
const said = vi.fn<(what: string, id: number) => void>();
/** What the page was told is waiting. */
let tell: (share: AppShare | null) => void;
/** What the app answers, as a test has it. */
let app: AppShares;
let layers: Layers;
let stop: () => void;

const image = () => new Blob(["a JPEG"], { type: "image/jpeg" });

beforeEach(() => {
    asked.length = 0;
    drawing.length = 0;
    said.mockClear();
    vi.mocked(handOverDrafts).mockClear();
    useShare.setState({ asked: null });
    useStore.setState({ ...useStore.getInitialState(), projects, load: "ready", onePane: true });
    layers = new Layers(NO_HISTORY);
    app = {
        onShare: (listener) => {
            tell = listener;
            return () => undefined;
        },
        take: vi.fn(async (id: number) => {
            said("take", id);
            return CONTENT;
        }),
        image: vi.fn(async () => image()),
        placed: (id) => said("placed", id),
        dropped: (id) => said("dropped", id),
        later: (id) => said("later", id),
    };
    stop = asksWhere(app, layers);
});
afterEach(async () => {
    // The page makes all its photos one after the other, those of the next test too.
    await allMade();
    stop();
    useStore.setState(useStore.getInitialState(), true);
});

const sheet = () => useShare.getState().asked;
const boxOf = (goal: Goal): Draft => {
    const { drafts, newTaskDrafts, newSessionDrafts } = store();
    if ("session" in goal) {
        return drafts[goal.session] ?? NO_DRAFT;
    }
    const { home, task: of } = goal.place;
    return (of === undefined ? newTaskDrafts[home] : newSessionDrafts[of]) ?? NO_DRAFT;
};
/** Has all the photos made that are waited for, one after the other. */
async function allMade() {
    while (drawing.length > 0) {
        drawing.shift()?.(MADE);
        await settled();
    }
}
/** Opens a sheet of some other kind, and gives what tells whether it was closed. */
function lays() {
    const close = vi.fn();
    const gone = layers.add({ place: layers.nextPlace(), over: true, close });
    close.mockImplementation(gone);
    return close;
}

describe("what is said of a share", () => {
    it.each([
        [{ hasText: true, images: 0 }, "Text was shared from another app."],
        [{ hasText: false, images: 1 }, "An image was shared from another app."],
        [{ hasText: true, images: 1 }, "Text and an image were shared from another app."],
        [{ hasText: false, images: 20 }, "20 images were shared from another app."],
    ])("is its kind: %j", (kind, words) => {
        expect(whatWaits({ id: 1, again: false, ...kind })).toBe(words);
        expect(whatWaits({ id: 1, again: true, ...kind })).toBe(
            `${words} You may have put it somewhere already.`,
        );
    });

    it("never says that the user did it, as any app can", () => {
        expect(whatWaits(SHARE)).not.toMatch(/you shared/i);
    });
});

describe("a share that waits", () => {
    it("is asked about over all else, and nothing of it is taken before the user chose", () => {
        const other = lays();
        tell(SHARE);
        expect(other).toHaveBeenCalledOnce();
        expect(sheet()).toEqual({ share: SHARE, going: false, problem: null });
        expect(app.take).not.toHaveBeenCalled();
        expect(app.image).not.toHaveBeenCalled();
        expect(store().drafts).toEqual({});
    });

    it("stays as it is asked about where the app tells of it once more", () => {
        tell(SHARE);
        const before = sheet();
        const own = lays();
        tell({ ...SHARE, again: true });
        expect(sheet()).toBe(before);
        expect(own).not.toHaveBeenCalled();
    });

    it("closes no other sheet as it goes, and says nothing back", () => {
        tell(SHARE);
        const other = lays();
        tell(null);
        expect(sheet()).toBeNull();
        expect(other).not.toHaveBeenCalled();
        closeShare(app);
        expect(said).not.toHaveBeenCalled();
    });

    it("is put off as the user turns away, and dropped as they say so", () => {
        tell(SHARE);
        closeShare(app);
        expect(sheet()).toBeNull();
        tell(SHARE);
        dropShare(app);
        expect(sheet()).toBeNull();
        expect(said.mock.calls).toEqual([
            ["later", 3],
            ["dropped", 3],
        ]);
        expect(app.take).not.toHaveBeenCalled();
    });
});

describe("a share that is put into a message", () => {
    const GOALS: [string, Goal][] = [
        ["to a session", TO_SESSION],
        ["for a new task", { place: NEW_TASK }],
        ["for a new chat", { place: NEW_CHAT }],
    ];

    const type = (goal: Goal, text: string) =>
        "session" in goal
            ? store().editDraft(goal.session, { text })
            : store().editNewWords(goal.place, { text });

    it.each(GOALS)("%s stands below what is typed there, with its images", async (_, goal) => {
        type(goal, "Look at this:\n");
        tell(SHARE);
        void putShare(app, layers, goal);
        expect(sheet()).toMatchObject({ going: true });
        await settled();
        expect(sheet()).toBeNull();
        expect(boxOf(goal).text).toBe("Look at this:\n\nSee https://example.com/a?b=1");
        expect(boxOf(goal).making).toHaveLength(2);
        await allMade();
        expect(boxOf(goal).images.map(({ data }) => data)).toEqual(["AAAA", "AAAA"]);
        expect(boxOf(goal).making).toBeUndefined();
    });

    it.each(GOALS)("%s is all that comes of it: nothing goes out", async (_, goal) => {
        tell(SHARE);
        const put = putShare(app, layers, goal);
        await settled();
        await allMade();
        await put;
        const shows = new Set(["sessionEvents", "sessionSeen", "sessionRead", "agentCommands"]);
        expect(asked.filter((name) => !shows.has(name))).toEqual([]);
        expect(store()).toMatchObject({ queues: {}, creating: {}, newStarted: {} });
        expect(said.mock.calls).toEqual([
            ["take", 3],
            ["placed", 3],
        ]);
    });

    it("shows the conversation that it went to, with nothing over it", async () => {
        store().showOnPhone(session, { tab: "changes" });
        const other = lays();
        tell(SHARE);
        await Promise.race([putShare(app, layers, TO_SESSION), settled()]);
        expect(store().selectedSessionId).toBe(session);
        expect(store().phoneShows[session] ?? CONVERSATION_SHOWN).toEqual(CONVERSATION_SHOWN);
        expect(other).toHaveBeenCalledOnce();
    });

    it("shows New for its place, and leaves what is typed for another where it is", async () => {
        store().showPhoneNew(NEW_CHAT);
        store().editNewWords(NEW_CHAT, { text: "What is a comonad?" });
        tell(SHARE);
        await Promise.race([putShare(app, layers, { place: NEW_TASK }), settled()]);
        expect(store()).toMatchObject({ phoneTab: "new", phoneNew: NEW_TASK });
        expect(boxOf({ place: NEW_CHAT }).text).toBe("What is a comonad?");
        expect(boxOf({ place: NEW_TASK }).text).toBe(CONTENT.text);
    });

    it("names nothing the box would read: no file, no session, no paste", async () => {
        const text = "[@1 a] [#4 b] [Element 2 c] [Pasted text #1] [Quote #2] [1] /clear";
        vi.mocked(app.take).mockResolvedValue({ text, images: [] });
        tell(SHARE);
        await putShare(app, layers, TO_SESSION);
        expect(boxOf(TO_SESSION).text).toBe(
            "(@1 a) (#4 b) (Element 2 c) (Pasted text #1) (Quote #2) [1] /clear",
        );
    });

    it("is said to be there only after its photos are made and the app has the text", async () => {
        tell(SHARE);
        const put = putShare(app, layers, TO_SESSION);
        await settled();
        drawing.shift()?.(MADE);
        await settled();
        expect(said).not.toHaveBeenCalledWith("placed", 3);
        expect(handOverDrafts).not.toHaveBeenCalled();
        await allMade();
        await put;
        const [handed = 0] = vi.mocked(handOverDrafts).mock.invocationCallOrder;
        expect(said).toHaveBeenLastCalledWith("placed", 3);
        expect(handed).toBeLessThan(said.mock.invocationCallOrder.at(-1) ?? 0);
        expect(handOverDrafts).toHaveBeenCalledOnce();
    });

    it("stays with the app where its session goes while the photos are made", async () => {
        tell(SHARE);
        const put = putShare(app, layers, TO_SESSION);
        await settled();
        useStore.setState({ projects: [] });
        await put;
        expect(said).toHaveBeenLastCalledWith("later", 3);
    });

    it("has its images fetched one after the other", async () => {
        let [under, most] = [0, 0];
        vi.mocked(app.image).mockImplementation(async () => {
            under += 1;
            most = Math.max(most, under);
            await settled();
            under -= 1;
            return image();
        });
        tell(SHARE);
        void putShare(app, layers, TO_SESSION);
        await settled();
        await settled();
        await settled();
        expect([vi.mocked(app.image).mock.calls.flat(), most]).toEqual([CONTENT.images, 1]);
    });

    it("comes without the images nobody can read, which is said", async () => {
        vi.mocked(app.image).mockResolvedValueOnce(null);
        tell(SHARE);
        const put = putShare(app, layers, TO_SESSION);
        await settled();
        expect(boxOf(TO_SESSION).making).toHaveLength(1);
        expect(store().problem).toBe(
            "An image from another app could not be read, and was left out.",
        );
        await allMade();
        await put;
        expect(said).toHaveBeenLastCalledWith("placed", 3);
    });
});

describe("a share that cannot be put where the user wants it", () => {
    /** Nothing of it is anywhere, and the app goes on to count it as being placed. */
    function assertOffered(problem: RegExp) {
        expect(sheet()).toMatchObject({ share: SHARE, going: false });
        expect(sheet()?.problem).toMatch(problem);
        expect(store()).toMatchObject({ drafts: {}, newTaskDrafts: {}, selectedSessionId: null });
        expect(said.mock.calls.filter(([what]) => what !== "take")).toEqual([]);
        expect(drawing).toEqual([]);
    }

    it("is not put in halfway where the app shuts its door", async () => {
        vi.mocked(app.image).mockResolvedValueOnce(image()).mockRejectedValueOnce(new Error());
        tell(SHARE);
        await putShare(app, layers, TO_SESSION);
        assertOffered(/did not hand over all of it, so nothing was put in/);
        // And can be tried again from there.
        void putShare(app, layers, TO_SESSION);
        await settled();
        expect(boxOf(TO_SESSION).making).toHaveLength(2);
    });

    it("can only be dropped where nothing of it can be read", async () => {
        vi.mocked(app.take).mockResolvedValue({ text: null, images: CONTENT.images });
        vi.mocked(app.image).mockResolvedValue(null);
        tell(SHARE);
        await putShare(app, layers, TO_SESSION);
        assertOffered(/None of it could be read/);
    });

    it("is offered on where its place went while it was read", async () => {
        tell(SHARE);
        const put = putShare(app, layers, { place: { ...NEW_TASK, task: task.id } });
        useStore.setState({ projects: [] });
        await put;
        assertOffered(/no longer there/);
    });

    it("is offered on where something is being started by now", async () => {
        tell(SHARE);
        const put = putShare(app, layers, { place: NEW_TASK });
        store().noteCreating(shop.name, "");
        await put;
        assertOffered(/just being started there/);
    });

    it.each([
        [
            "the user closes the sheet",
            () => closeShare(app),
            [
                ["take", 3],
                ["later", 3],
            ],
        ],
        ["the app says that it is gone", () => tell(null), [["take", 3]]],
    ])("goes nowhere any more once %s", async (_, ends, all) => {
        tell(SHARE);
        const put = putShare(app, layers, TO_SESSION);
        ends();
        await put;
        expect(sheet()).toBeNull();
        expect(store().drafts).toEqual({});
        expect(app.image).not.toHaveBeenCalled();
        expect(said.mock.calls).toEqual(all);
    });

    it("goes nowhere where another one waits by then", async () => {
        let done: (blob: Blob) => void = () => undefined;
        vi.mocked(app.image).mockReturnValueOnce(
            new Promise((come) => {
                done = come;
            }),
        );
        tell(SHARE);
        const put = putShare(app, layers, TO_SESSION);
        await settled();
        tell(null);
        tell({ ...SHARE, id: 4 });
        done(image());
        await put;
        expect(sheet()).toMatchObject({ share: { id: 4 }, going: false, problem: null });
        expect(store().drafts).toEqual({});
        expect(said.mock.calls).toEqual([["take", 3]]);
    });

    it("is asked for once, however often its place is pressed", async () => {
        tell(SHARE);
        void putShare(app, layers, TO_SESSION);
        void putShare(app, layers, { place: NEW_CHAT });
        await settled();
        expect(app.take).toHaveBeenCalledOnce();
        expect(store().newTaskDrafts).toEqual({});
    });
});
