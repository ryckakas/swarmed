import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { CHATS } from "./chats";
import {
    choicesAlong,
    goesAlong,
    type NewStarted,
    NO_CHOICES,
    type PhoneNewState,
    placeKey,
    placeShown,
    placesListed,
    startHeld,
    withChoices,
    wordsAt,
} from "./phoneNew";
import { NO_DRAFT } from "./sending";

const projects = sampleProjects();
const repository = projects.find(
    ({ chats, group, tasks }) => !(chats || group) && tasks.length > 0,
);
const task = repository?.tasks[0];
if (!(repository && task)) {
    throw new Error("the sample has no repository with a task");
}
const home = { home: repository.name };
const inTask = { home: repository.name, task: task.id };
const chat = { home: CHATS };

const NOTHING: PhoneNewState = {
    projects,
    newTaskDrafts: {},
    newSessionDrafts: {},
    creating: {},
    newStarted: {},
    newTaskIssues: {},
    newTaskPulls: {},
};

describe("the place New shows", () => {
    it("is the chats until one was chosen", () => {
        expect(placeShown(null, projects)).toEqual(chat);
        expect(placeShown(null, [])).toEqual(chat);
    });

    it("is what was chosen while that is there", () => {
        expect(placeShown(home, projects)).toEqual(home);
        expect(placeShown(inTask, projects)).toEqual(inTask);
    });

    it("falls back to the repository of a task that is gone, and to the chats", () => {
        expect(placeShown({ ...home, task: 987_654 }, projects)).toEqual(home);
        expect(placeShown({ home: "gone", task: task.id }, projects)).toEqual(chat);
    });

    it("has a box and a key of its own for a task, apart from its repository's", () => {
        const words = { ...NO_DRAFT, text: "here" };
        const state = { newTaskDrafts: { [home.home]: words }, newSessionDrafts: {} };
        expect(wordsAt(state, home)).toBe(words);
        expect(wordsAt(state, inTask)).toBe(NO_DRAFT);
        expect(placeKey(inTask)).not.toBe(placeKey(home));
    });
});

describe("the words in New's box", () => {
    it("go along to another place, and nowhere where it stays the same", () => {
        expect(goesAlong(NOTHING, chat, home)).toBe(true);
        expect(goesAlong(NOTHING, home, inTask)).toBe(true);
        expect(goesAlong(NOTHING, home, { ...home })).toBe(false);
    });

    it("stay while they are being started, and out of a box that is closed for a start", () => {
        const starting = { ...NOTHING, creating: { [placeKey(inTask)]: "" } };
        expect(goesAlong(starting, inTask, home)).toBe(false);
        expect(goesAlong(starting, home, inTask)).toBe(false);
        expect(goesAlong(starting, home, chat)).toBe(true);
    });

    it("stay while the Mac did not say whether it started them, and no longer once it is known", () => {
        const known = (started: NewStarted): PhoneNewState => ({
            ...NOTHING,
            newStarted: { [placeKey(home)]: started },
        });
        for (const held of ["sought", "gone", "asked"] as const) {
            const state = known({ known: held, words: NO_DRAFT });
            expect([startHeld(state, home), goesAlong(state, home, chat)]).toEqual([true, false]);
            expect(startHeld(state, chat)).toBe(false);
        }
        for (const free of ["not_done", "missing"] as const) {
            const state = known({ known: free, words: NO_DRAFT });
            expect([startHeld(state, home), goesAlong(state, home, chat)]).toEqual([false, true]);
        }
    });

    it("stay while photos are made for them, which would come to a box that is empty by then", () => {
        const making = { ...NO_DRAFT, making: [{ id: 1 }] };
        const state = { ...NOTHING, newTaskDrafts: { [home.home]: making } };
        expect(goesAlong(state, home, chat)).toBe(false);
        expect(goesAlong(state, chat, home)).toBe(true);
    });

    it("stay with the repository whose issue or pull request they were written for", () => {
        const issue = { ...NOTHING, newTaskIssues: { [home.home]: { number: 4 } } };
        const pull = { ...NOTHING, newTaskPulls: { [home.home]: { number: 5 } } };
        expect(goesAlong(issue, home, chat)).toBe(false);
        expect(goesAlong(pull, home, chat)).toBe(false);
        expect(goesAlong(issue, inTask, chat)).toBe(true);
        expect(goesAlong(pull, chat, home)).toBe(true);
    });
});

describe("what is chosen in New", () => {
    it("is kept by place, and nothing where all is left open again", () => {
        const all = withChoices({}, home, { model: "opus" });
        expect(all).toEqual({ [home.home]: { ...NO_CHOICES, model: "opus" } });
        expect(withChoices(all, home, { model: "" })).toEqual({});
        expect(withChoices(all, home, NO_CHOICES)).toEqual({});
    });

    it("goes along with the words but for what is of the repository", () => {
        const all = withChoices({}, home, {
            role: "reviewer",
            supervision: "ask",
            branch: "develop",
            environment: "small",
            account: "second",
        });
        expect(choicesAlong(all, home, chat)).toEqual({
            [CHATS]: { ...NO_CHOICES, role: "reviewer", supervision: "ask" },
            [home.home]: {
                ...NO_CHOICES,
                branch: "develop",
                environment: "small",
                account: "second",
            },
        });
    });

    it("is what was seen last where the other place had something chosen too", () => {
        const before = withChoices({}, chat, { model: "opus", role: "planner" });
        const all = withChoices(before, home, { branch: "develop", effort: "high" });
        expect(choicesAlong(all, chat, home)).toEqual({
            [home.home]: { ...NO_CHOICES, model: "opus", role: "planner", branch: "develop" },
        });
    });

    it("is forgotten with its place, but never that of a chat", () => {
        const gone = { home: "gone" };
        const kept = {
            [placeKey(home)]: 1,
            [placeKey(inTask)]: 2,
            [placeKey(chat)]: 3,
        };
        expect(placesListed(kept, projects)).toBe(kept);
        const more = { ...kept, [placeKey(gone)]: 4, [placeKey({ ...home, task: 987_654 })]: 5 };
        expect(placesListed(more, projects)).toEqual(kept);
        expect(placesListed(kept, [])).toEqual({ [CHATS]: 3 });
    });
});
