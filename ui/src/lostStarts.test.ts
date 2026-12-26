import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type Api, LINK_UP, type LinkStanding } from "./api/client";
import { sampleProjects } from "./api/mock";
import type { Project, Session, Task } from "./api/types";
import { CHATS } from "./chats";
import { type Press, startLost, startsAnew, WRITTEN_WITHIN, wordsLeave } from "./lostStarts";
import { type NewPlace, NO_CHOICES, placeKey } from "./phoneNew";
import { NO_DRAFT } from "./sending";
import { useStore } from "./store";

const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
const store = () => useStore.getState();
const words = (text: string) => ({ ...NO_DRAFT, text });

const [shop] = sampleProjects().filter(({ chats, group, tasks }) => !(chats || group) && tasks[0]);
const old = shop?.tasks.find(({ sessions }) => sessions.length > 0);
if (!(shop && old)) {
    throw new Error("the sample has no repository with a session");
}
const HOME: NewPlace = { home: shop.name };
const IN_TASK: NewPlace = { home: shop.name, task: old.id };
const CHAT: NewPlace = { home: CHATS };

/** What the Mac holds, as it answers once it is asked again. */
let tree: Project[];
const api = { overview: vi.fn(async () => tree) } as unknown as Api;

const session = (id: number, spawned = false): Session => ({
    ...(old.sessions[0] as Session),
    id,
    spawned,
});

/** The tree once the Mac also has a task called `name`, with one session. */
function withTask(name: string, id = 900): Project[] {
    const made: Task = { ...old, id, name, sessions: [session(id + 1)] } as Task;
    return sampleProjects().map((project) =>
        project.name === shop?.name ? { ...project, tasks: [...project.tasks, made] } : project,
    );
}

/** The tree once the task of `IN_TASK` also has `made`. */
function withSession(made: Session): Project[] {
    return sampleProjects().map((project) => ({
        ...project,
        tasks: project.tasks.map((task) =>
            task.id === old?.id ? { ...task, sessions: [...task.sessions, made] } : task,
        ),
    }));
}

function pressed(place: NewPlace, text = "Fix it"): Press {
    store().editNewWords(place, words(text));
    const before = place.task === undefined ? shop?.tasks : old?.sessions;
    return { place, words: words(text), before: new Set(before?.map(({ id }) => id)) };
}

const said = (place: NewPlace) => store().newStarted[placeKey(place)];
const boxOf = (place: NewPlace) =>
    place.task === undefined
        ? store().newTaskDrafts[place.home]
        : store().newSessionDrafts[place.task];
const later = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

describe("a start whose answer was lost", () => {
    beforeEach(() => {
        vi.useFakeTimers();
        tree = sampleProjects();
        useStore.setState({
            ...useStore.getInitialState(),
            projects: sampleProjects(),
            link: DOWN,
        });
    });
    afterEach(() => {
        for (const place of [HOME, IN_TASK, CHAT]) {
            startsAnew(place);
        }
        vi.useRealTimers();
        vi.clearAllMocks();
    });

    /** A task called `name`, asked for `ago`: long enough to be written down unless told otherwise. */
    const task = (name: string, ago = WRITTEN_WITHIN) => ({ name, at: Date.now() - ago });

    /** Loses the answer to a start at `place`, and has the link come back. */
    async function lose(place: NewPlace, name: string | null, ago?: number) {
        startLost(api, pressed(place), name === null ? null : task(name, ago));
        expect(said(place)).toEqual({ known: "asked", words: words("Fix it") });
        useStore.setState({ link: LINK_UP });
        await later();
    }

    it("is not known to have come to anything while the Mac cannot be reached", async () => {
        startLost(api, pressed(HOME), task("fix-it"));
        await later(60_000);
        expect(said(HOME)?.known).toBe("asked");
        expect(api.overview).not.toHaveBeenCalled();
        expect(boxOf(HOME)?.text).toBe("Fix it");
    });

    it.each(["fix-it", "fix-it-2"])("is there as %s, and its words leave the box", async (name) => {
        store().chooseNew(HOME, { model: "opus" });
        tree = withTask(name);
        await lose(HOME, "fix-it");
        expect(said(HOME)).toEqual({ known: "there", session: 901, lost: true, unsent: false });
        expect(boxOf(HOME)).toBeUndefined();
        expect(store().newChoices).toEqual({});
    });

    it("is not taken for a task that was there before, or one called otherwise", async () => {
        tree = withTask("fix-it-all");
        await lose(HOME, old.name);
        expect(said(HOME)).toEqual({ known: "missing", words: words("Fix it") });
        expect(boxOf(HOME)?.text).toBe("Fix it");
    });

    it("keeps words that were written on since", async () => {
        tree = withTask("fix-it");
        startLost(api, pressed(HOME), task("fix-it"));
        store().editNewWords(HOME, words("Fix it all"));
        useStore.setState({ link: LINK_UP });
        await later();
        expect(said(HOME)?.known).toBe("there");
        expect(boxOf(HOME)?.text).toBe("Fix it all");
    });

    it("is not said to be missing before the Mac had the time to write it down", async () => {
        await lose(HOME, "fix-it", 10_000);
        expect(api.overview).toHaveBeenCalledOnce();
        await later(WRITTEN_WITHIN - 10_000 - 1);
        // Read again all the while, and never offered.
        expect(vi.mocked(api.overview).mock.calls.length).toBeGreaterThan(3);
        expect(said(HOME)?.known).toBe("asked");
        await later(5000);
        expect(said(HOME)).toEqual({ known: "missing", words: words("Fix it") });
        const reads = vi.mocked(api.overview).mock.calls.length;
        await later(60_000);
        expect(api.overview).toHaveBeenCalledTimes(reads);
    });

    it("is known soon after the Mac wrote it down in that time", async () => {
        await lose(HOME, "fix-it", 0);
        expect(said(HOME)?.known).toBe("asked");
        await later(8000);
        tree = withTask("fix-it");
        await later(3000);
        expect(said(HOME)).toMatchObject({ known: "there", session: 901, lost: true });
        expect(boxOf(HOME)).toBeUndefined();
    });

    it("costs no more waiting where the link was away for longer than that", async () => {
        startLost(api, pressed(HOME), task("fix-it", 0));
        await later(WRITTEN_WITHIN);
        expect(said(HOME)?.known).toBe("asked");
        useStore.setState({ link: LINK_UP });
        await later();
        expect(api.overview).toHaveBeenCalledOnce();
        expect(said(HOME)?.known).toBe("missing");
    });

    it("is given up in that time once its words are gone from the box", async () => {
        await lose(HOME, "fix-it", 0);
        store().editNewWords(HOME, NO_DRAFT);
        await later(3000);
        expect(said(HOME)).toBeUndefined();
    });

    it("is said to be missing at once for a chat, which is written down without that work", async () => {
        await lose(CHAT, "fix-it", 0);
        expect(said(CHAT)?.known).toBe("missing");
    });

    it("may still come where it was not there, and is known as it does", async () => {
        await lose(HOME, "fix-it");
        expect(said(HOME)?.known).toBe("missing");
        useStore.setState({ projects: withTask("fix-it") });
        await later();
        expect(said(HOME)).toMatchObject({ known: "there", session: 901, lost: true });
        expect(boxOf(HOME)).toBeUndefined();
    });

    it("is waited for no longer once it is started again, or its words are gone", async () => {
        await lose(HOME, "fix-it");
        startsAnew(HOME);
        useStore.setState({ projects: withTask("fix-it") });
        await later();
        expect(said(HOME)).toBeUndefined();
        expect(boxOf(HOME)?.text).toBe("Fix it");
        useStore.setState({ projects: sampleProjects() });
        await lose(HOME, "fix-it");
        store().editNewWords(HOME, NO_DRAFT);
        expect(said(HOME)).toBeUndefined();
    });

    it("reads the tree again until it can", async () => {
        vi.mocked(api.overview).mockRejectedValueOnce(new Error("no answer"));
        tree = withTask("fix-it");
        await lose(HOME, "fix-it");
        expect(said(HOME)?.known).toBe("asked");
        await later(60_000);
        expect(said(HOME)?.known).toBe("there");
    });

    it("puts the words of a session in a task into its message box, unsent", async () => {
        tree = withSession(session(950));
        await lose(IN_TASK, null);
        expect(said(IN_TASK)).toEqual({ known: "there", session: 950, lost: true, unsent: true });
        expect(boxOf(IN_TASK)).toBeUndefined();
        expect(store().drafts[950]?.text).toBe("Fix it");
    });

    it("is not taken for a session an agent started in that task meanwhile", async () => {
        tree = withSession(session(950, true));
        await lose(IN_TASK, null);
        expect(said(IN_TASK)?.known).toBe("missing");
        expect(store().drafts[950]).toBeUndefined();
    });
});

describe("the words of a start that is there", () => {
    beforeEach(() => {
        useStore.setState({ ...useStore.getInitialState(), projects: sampleProjects() });
    });

    it("leave what was typed beside them, with what is chosen for that", () => {
        const press = pressed(HOME);
        store().chooseNew(HOME, { model: "opus" });
        store().editNewWords(HOME, words("Fix it\n\nThen this"));
        expect(wordsLeave(press)).toBe(true);
        expect(boxOf(HOME)?.text).toBe("Then this");
        expect(store().newChoices[HOME.home]).toEqual({ ...NO_CHOICES, model: "opus" });
    });
});
