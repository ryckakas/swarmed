// Who wrote each line a task's diff adds, as the marks in the diff's gutter (`DiffLines`): a
// colour per session, plain for outside any turn, none for earlier than the checkpoints kept.
// Pure, so it can be tested.

import type { AuthorTurn, LineAuthor, LineAuthors, MarkColour, TurnRef } from "./api/types";
import type { TurnChoice } from "./turnChanges";
import type { LineAuthorWords } from "./wording";

/**
 * The colours sessions are told apart by, taken in the order of their places in the task. Green
 * and red come last: the diff already draws added and removed lines in them.
 */
export const AUTHOR_COLOURS: readonly MarkColour[] = ["blue", "purple", "yellow", "green", "red"];

/** A mark beside an added line: who wrote it, drawn and said. */
export interface AuthorMark {
    /** One for each turn named, side by side as stripes; none for outside any turn. */
    colours: MarkColour[];
    kind: "turn" | "outside";
    /** What pointing at the mark says. */
    label: string;
    /** The turn pressing the mark goes to; none for outside any turn. */
    goTo: TurnChoice | null;
}

/** The marks of one file's added lines, by their numbers in the file now. */
export type AuthorMarks = ReadonlyMap<number, AuthorMark>;

/** The colour of the session at `place` among its task's sessions, oldest first. */
export function authorColour(place: number): MarkColour {
    return AUTHOR_COLOURS[place % AUTHOR_COLOURS.length] ?? "blue";
}

/**
 * The marks of the lines `authors` names: one for each line of a run written during turns or
 * outside any, each line of a run sharing its mark, and none for a line written earlier than the
 * checkpoints kept. A mark's turn to go to is the one of the session on screen (`onScreen`)
 * when it names one, else the first it names. What a mark says is in `words`, the style's.
 */
export function authorMarks(
    authors: LineAuthors,
    onScreen: number | null,
    words: LineAuthorWords,
): AuthorMarks {
    const marks = new Map<number, AuthorMark>();
    for (const run of authors.runs) {
        const mark = markOf(run.by, authors.turns, onScreen, words);
        for (let line = run.from; mark !== null && line <= run.to; line += 1) {
            marks.set(line, mark);
        }
    }
    return marks;
}

function markOf(
    by: LineAuthor,
    turns: AuthorTurn[],
    onScreen: number | null,
    words: LineAuthorWords,
): AuthorMark | null {
    if (by.kind === "outside") {
        return { colours: [], kind: "outside", label: words.outside, goTo: null };
    }
    const first = by.kind === "turns" ? by.turns[0] : undefined;
    if (by.kind !== "turns" || first === undefined) {
        return null;
    }
    const named = by.turns.map((ref) => turnNamed(ref, turns));
    const said = named.map((turn) => turnSaid(turn, words));
    const goTo = by.turns.find((ref) => ref.session === onScreen) ?? first;
    return {
        colours: named.map((turn) => authorColour(turn.place)),
        kind: "turn",
        label: said.length === 1 ? (said[0] ?? "") : words.several(said),
        goTo: { session: goTo.session, message: goTo.message },
    };
}

/**
 * The turn `ref` names, as the list of turns has it. One missing from the list, which the core
 * never leaves out, still takes its session's colour where another of its turns is listed.
 */
function turnNamed(ref: TurnRef, turns: AuthorTurn[]): AuthorTurn {
    const listed = turns.find(
        (turn) => turn.session === ref.session && turn.message === ref.message,
    );
    if (listed) {
        return listed;
    }
    const place = turns.find((turn) => turn.session === ref.session)?.place ?? 0;
    return { session: ref.session, place, title: "", message: ref.message, words: "" };
}

/** A turn as a mark says it: its session's title, its number counted from 1, and its words. */
function turnSaid(turn: AuthorTurn, words: LineAuthorWords): string {
    const title = turn.title === "" ? words.untitled(turn.session) : turn.title;
    return words.turn(title, turn.message + 1, turn.words);
}
