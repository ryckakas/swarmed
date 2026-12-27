import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
    AnswerGone,
    AnswerLost,
    type Api,
    LINK_UP,
    type LinkStanding,
    NotSent,
} from "./api/client";
import { sampleProjects } from "./api/mock";
import type { Project, Session, Task } from "./api/types";
import { CHATS } from "./chats";
import { type Press, startLost, startsAnew, WRITTEN_WITHIN, wordsLeave } from "./lostStarts";
import { type NewPlace, NO_CHOICES, placeKey, startHeld } from "./phoneNew";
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
/** Of a Mac that cannot say what came of a press. */
const LOST = new AnswerLost();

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
        void startLost(api, pressed(place), name === null ? null : task(name, ago), LOST);
        expect(said(place)).toEqual({ known: "asked", words: words("Fix it") });
        useStore.setState({ link: LINK_UP });
        await later();
    }

    it("is not known to have come to anything while the Mac cannot be reached", async () => {
        void startLost(api, pressed(HOME), task("fix-it"), LOST);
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
        void startLost(api, pressed(HOME), task("fix-it"), LOST);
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
        void startLost(api, pressed(HOME), task("fix-it", 0), LOST);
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

describe("a start the Mac is asked about", () => {
    beforeEach(() => {
        vi.useFakeTimers();
        tree = sampleProjects();
        useStore.setState({ ...useStore.getInitialState(), projects: sampleProjects() });
    });
    afterEach(() => {
        for (const place of [HOME, IN_TASK]) {
            startsAnew(place);
        }
        vi.useRealTimers();
        vi.clearAllMocks();
    });

    const FIX_IT = { name: "fix-it", at: 0 };

    /** Loses the answer to a start at `place`; the Mac says each of `says` in turn. */
    function asked(place: NewPlace, ...says: (() => unknown)[]) {
        const ask = vi.fn(async (): Promise<unknown> => says[ask.mock.calls.length - 1]?.());
        const task = place.task === undefined ? FIX_IT : null;
        const refused = vi.fn();
        startLost(api, pressed(place), task, new AnswerLost(ask)).catch(refused);
        return { ask, refused };
    }
    const throwing = (error: unknown) => () => {
        throw error;
    };

    it("is there as the Mac says, whatever its task is called, and leaves the box", async () => {
        tree = withTask("quite-another");
        useStore.setState({ projects: tree });
        asked(HOME, () => ({ session: session(901) }));
        expect(said(HOME)).toEqual({ known: "sought", words: words("Fix it") });
        await later();
        expect(said(HOME)).toEqual({ known: "there", session: 901, lost: true, unsent: false });
        expect(boxOf(HOME)).toBeUndefined();
    });

    it("puts the words of a session in a task into its message box, unsent", async () => {
        tree = withSession(session(950));
        useStore.setState({ projects: tree });
        asked(IN_TASK, () => session(950));
        await later();
        expect(said(IN_TASK)).toEqual({ known: "there", session: 950, lost: true, unsent: true });
        expect(boxOf(IN_TASK)).toBeUndefined();
        expect(store().drafts[950]?.text).toBe("Fix it");
    });

    it("is offered again at once where the Mac did not get it, and looked for no more", async () => {
        asked(HOME, throwing(new NotSent()));
        await later();
        expect(said(HOME)).toEqual({ known: "not_done", words: words("Fix it") });
        expect(boxOf(HOME)?.text).toBe("Fix it");
        // Another task of that name is not this one.
        useStore.setState({ projects: withTask("fix-it") });
        await later(60_000);
        expect(said(HOME)?.known).toBe("not_done");
        expect(api.overview).not.toHaveBeenCalled();
        store().editNewWords(HOME, NO_DRAFT);
        expect(said(HOME)).toBeUndefined();
    });

    it("is asked about for as long as it takes, and never offered meanwhile", async () => {
        const { ask } = asked(HOME, ...Array<() => never>(5).fill(throwing(again())), () => ({
            session: session(901),
        }));
        function again() {
            // Each says by itself what asks once more.
            return new AnswerLost(() => ask());
        }
        await later(9999);
        expect(said(HOME)?.known).toBe("sought");
        expect(ask).toHaveBeenCalledTimes(5);
        await later(1);
        expect(said(HOME)?.known).toBe("there");
        // The Mac's word was enough: the tree was never searched for it.
        expect(store().newStarted[placeKey(HOME)]).toMatchObject({ session: 901 });
    });

    it("waits for the link before it asks again", async () => {
        const { ask } = asked(HOME, throwing(new AnswerLost(() => ask())), throwing(new NotSent()));
        useStore.setState({ link: DOWN });
        await later(300_000);
        expect(ask).toHaveBeenCalledOnce();
        expect(said(HOME)?.known).toBe("sought");
        useStore.setState({ link: LINK_UP });
        await later();
        expect(said(HOME)?.known).toBe("not_done");
    });

    it("is given up at once as its words leave the box", async () => {
        let say: (answer: unknown) => void = () => undefined;
        const slow = new Promise((done) => {
            say = done;
        });
        asked(HOME, () => slow);
        store().editNewWords(HOME, NO_DRAFT);
        expect(said(HOME)).toBeUndefined();
        store().editNewWords(HOME, words("Another"));
        say({ session: session(901) });
        await later();
        expect(said(HOME)).toBeUndefined();
        expect(boxOf(HOME)?.text).toBe("Another");
    });

    it("is looked for in the tree once the Mac can say no more", async () => {
        tree = withTask("fix-it");
        asked(HOME, throwing(new AnswerLost()));
        await later();
        expect(said(HOME)).toMatchObject({ known: "there", session: 901 });
    });

    describe("that got it and knows no more of it", () => {
        /** The Mac's word comes a minute after the press, or right with it. */
        const gone = (place: NewPlace, ago = 60_000) => {
            const { task } = place;
            const going = task === undefined ? { name: "fix-it", at: Date.now() - ago } : null;
            void startLost(api, pressed(place), going, new AnswerGone());
        };

        it.each([
            ["a task", HOME, () => withTask("fix-it"), 901],
            ["a session in a task", IN_TASK, () => withSession(session(950)), 950],
        ])("is there where the tree has %s", async (_, place, made, id) => {
            tree = made();
            gone(place);
            expect(said(place)?.known).toBe("gone");
            await later();
            expect(said(place)).toMatchObject({ known: "there", session: id, lost: true });
            expect(boxOf(place)).toBeUndefined();
        });

        it("is offered again by hand where a session in a task was refused, with its words", async () => {
            gone(IN_TASK);
            await later();
            expect(api.overview).toHaveBeenCalledOnce();
            expect(said(IN_TASK)).toEqual({ known: "missing", words: words("Fix it") });
            expect(startHeld(store(), IN_TASK)).toBe(false);
            expect(boxOf(IN_TASK)?.text).toBe("Fix it");
        });

        /** Holds a task the tree is without for as long as it may come, counted from now on. */
        async function heldFromNowOn() {
            await later(WRITTEN_WITHIN - 1);
            expect(api.overview).toHaveBeenCalled();
            expect(said(HOME)?.known).toBe("gone");
            expect(startHeld(store(), HOME)).toBe(true);
            await later(3000);
            expect(said(HOME)).toEqual({ known: "missing", words: words("Fix it") });
            expect(startHeld(store(), HOME)).toBe(false);
            expect(boxOf(HOME)?.text).toBe("Fix it");
        }

        it.each([
            ["right with the press", 0],
            // It can say so of one that is still under way, whenever that was pressed.
            ["a minute after the press", 60_000],
        ])("is held while it may be on its way, with the Mac's word %s", async (_, ago) => {
            gone(HOME, ago);
            await heldFromNowOn();
            // Still found once it was offered.
            useStore.setState({ projects: withTask("fix-it") });
            await later();
            expect(said(HOME)).toMatchObject({ known: "there", session: 901 });
            expect(boxOf(HOME)).toBeUndefined();
        });

        it("is held as long where the Mac says so only once it is asked again", async () => {
            const { ask } = asked(
                HOME,
                throwing(new AnswerLost(() => ask())),
                throwing(new AnswerGone()),
            );
            useStore.setState({ link: DOWN });
            await later(60_000);
            expect(said(HOME)?.known).toBe("sought");
            useStore.setState({ link: LINK_UP });
            await later();
            expect(said(HOME)?.known).toBe("gone");
            await heldFromNowOn();
        });
    });

    it("says why the Mac had refused it, with its words still there", async () => {
        const { refused } = asked(HOME, throwing("No room on the disk"));
        await later();
        expect(refused).toHaveBeenCalledExactlyOnceWith("No room on the disk");
        expect(said(HOME)).toBeUndefined();
        expect(boxOf(HOME)?.text).toBe("Fix it");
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
