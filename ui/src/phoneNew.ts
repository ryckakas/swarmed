import type { Effort, Project, Supervision } from "./api/types";
import { CHATS } from "./chats";
import { CLAUDE } from "./claude";
import { type Draft, isMaking, NO_DRAFT } from "./sending";

// New on the phone screens (`phone/New.tsx`): where it starts something and what is chosen for it.
// Kept in the store, as the tab is gone while another shows, and by place, so that one can be
// started while the words for the next are typed. Pure, so it can be tested.
//
// There the words come first and the place second. So the words, and what is chosen of the agent,
// go along as the place changes, where the window keeps a box for each repository and leaves them
// behind. The box of a repository is the window's own all the same (`newTaskDrafts`).

/** The tab New is, by its id (`phone/tabs.tsx`). */
export const NEW_TAB = "new";

/** Where New starts something. */
export interface NewPlace {
    /** The repository or the group by its name, or `CHATS`. */
    home: string;
    /** A task there, by its id, for a session in it; left out for a task or a chat of its own. */
    task?: number;
}

/** What is chosen for what is started; what is left open is the host's to say. */
export interface NewChoices {
    /** The agent it runs on, by its id. */
    agent: string;
    /** The model, by its value; empty for the agent's default, or the role's. */
    model: string;
    effort: Effort | null;
    supervision: Supervision | null;
    role: string | null;
    /** The branch it starts on; empty for a new one. */
    branch: string;
    environment: string | undefined;
    account: string | undefined;
}

/** Everything left open. */
export const NO_CHOICES: NewChoices = {
    agent: CLAUDE,
    model: "",
    effort: null,
    supervision: null,
    role: null,
    branch: "",
    environment: undefined,
    account: undefined,
};

/** What New still has to say of the last start at a place, once that is no longer under way. */
export type NewStarted =
    /**
     * Its answer was lost, sent with `words` (`lostStarts.ts`). The Mac is asked what came of it
     * (`sought`), and says that it got nothing (`not_done`). Or the tree tells: it was not read again
     * so far, as the Mac cannot say (`asked`), or got it and no longer knows more (`gone`); or it was
     * without it, which it may all the same come to (`missing`).
     */
    | { known: "sought" | "not_done" | "gone" | "asked" | "missing"; words: Draft }
    /** It is there: its first session, whether the answer was `lost`, and if so the words `unsent`. */
    | { known: "there"; session: number | null; lost: boolean; unsent: boolean };

/** The part of the store's state this goes by. */
export interface PhoneNewState {
    projects: Project[];
    newTaskDrafts: Record<string, Draft>;
    newSessionDrafts: Record<number, Draft>;
    /** What is being made, by `placeKey`. */
    creating: Record<string, string>;
    newStarted: Record<string, NewStarted>;
    /** What the box of a repository was filled for, by its name: an issue, a pull request. */
    newTaskIssues: Record<string, unknown>;
    newTaskPulls: Record<string, unknown>;
}

/** What is kept of `place` is kept by: a repository's name, which never starts with a `#`. */
export function placeKey({ home, task }: NewPlace): string {
    return task === undefined ? home : `#${task}`;
}

/** The place shown for `place`: one that is gone gives way to its repository, or to the chats. */
export function placeShown(place: NewPlace | null, projects: Project[]): NewPlace {
    const home = projects.find((project) => project.name === place?.home);
    if (place === null || home === undefined) {
        return { home: CHATS };
    }
    return home.tasks.some((task) => task.id === place.task) ? place : { home: home.name };
}

/** What stands in the box of `place`. */
export function wordsAt(
    state: Pick<PhoneNewState, "newTaskDrafts" | "newSessionDrafts">,
    { home, task }: NewPlace,
): Draft {
    const words = task === undefined ? state.newTaskDrafts[home] : state.newSessionDrafts[task];
    return words ?? NO_DRAFT;
}

/** What may be started, or is, so that the same words are not to start it a second time. */
const HELD: readonly NewStarted["known"][] = ["sought", "gone", "asked"];

/**
 * Whether nothing can be started at `place` for now: something is, or the Mac did not say so far
 * whether it was, or as what. Read from the store as Start is pressed, never from what is drawn: of two taps in
 * one frame, the second finds what the first set.
 */
export function startHeld(
    { creating, newStarted }: Pick<PhoneNewState, "creating" | "newStarted">,
    place: NewPlace,
): boolean {
    const key = placeKey(place);
    const known = newStarted[key]?.known;
    return creating[key] !== undefined || (known !== undefined && HELD.includes(known));
}

/**
 * Whether the words in the box of `from` go along to `to`. Not those of a start under way, nor to
 * a place where one is, which takes its words out of its box as it is there. Not while photos are
 * made smaller for them, which are for the box they were added to (`phone/makePhotos.ts`). And not
 * those that were written for an issue or a pull request of their repository, which mean nothing in
 * another.
 */
export function goesAlong(state: PhoneNewState, from: NewPlace, to: NewPlace): boolean {
    const linked =
        from.task === undefined &&
        (state.newTaskIssues[from.home] ?? state.newTaskPulls[from.home]) !== undefined;
    const held = startHeld(state, from) || startHeld(state, to) || isMaking(wordsAt(state, from));
    return placeKey(from) !== placeKey(to) && !(held || linked);
}

/** `all` with what is chosen at `place` changed by `change`; everything left open is dropped. */
export function withChoices(
    all: Record<string, NewChoices>,
    place: NewPlace,
    change: Partial<NewChoices>,
): Record<string, NewChoices> {
    const { [placeKey(place)]: before = NO_CHOICES, ...others } = all;
    const now = { ...before, ...change };
    const open = (Object.keys(NO_CHOICES) as (keyof NewChoices)[]).every(
        (name) => now[name] === NO_CHOICES[name],
    );
    return open ? others : { ...others, [placeKey(place)]: now };
}

/** What is chosen of the agent. The rest is of one repository: its branch, environment, account. */
function ofTheAgent({ agent, model, effort, supervision, role }: NewChoices): Partial<NewChoices> {
    return { agent, model, effort, supervision, role };
}

/**
 * `all` once the words went along from `from` to `to`, and with them what is chosen of the agent.
 * What is of one repository stays with it.
 */
export function choicesAlong(
    all: Record<string, NewChoices>,
    from: NewPlace,
    to: NewPlace,
): Record<string, NewChoices> {
    const left = withChoices(all, from, ofTheAgent(NO_CHOICES));
    return withChoices(left, to, ofTheAgent(all[placeKey(from)] ?? NO_CHOICES));
}

/** `kept`, which is by `placeKey`, of the places `projects` still lists; the chats always are. */
export function placesListed<T>(kept: Record<string, T>, projects: Project[]): Record<string, T> {
    const names = Object.keys(kept);
    if (names.length === 0) {
        return kept;
    }
    const listed = new Set([
        CHATS,
        ...projects.flatMap(({ name, tasks }) => [
            name,
            ...tasks.map(({ id }) => placeKey({ home: name, task: id })),
        ]),
    ]);
    return names.every((name) => listed.has(name))
        ? kept
        : Object.fromEntries(Object.entries(kept).filter(([name]) => listed.has(name)));
}
