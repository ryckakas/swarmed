import type { Found, Project, SearchHit, Session } from "./api/types";
import type { RowKind } from "./components/TreeParts";
import type { AnswerFor, Answering } from "./components/useAnswerFor";
import {
    foundInOrder,
    goStep,
    kindName,
    MOST_PER_SECTION,
    placeParts,
    stepSaid,
    taskOf,
    typedWords,
} from "./palette";
import { findSession } from "./tree";
import { capitalized, type Words } from "./wording";

// The Search tab of the phone screens: what it shows of the two things it asks for, places by name
// (`find`) and what was said (`sessions_search`), and what a tap on a result does, as data. Pure, so
// it can be tested; `phone/Search.tsx` draws it, and `phone/searchGoing.ts` does what a result says.
//
// What a result does is the palette's (`goStep`), but for two things. It is worked out anew as the
// sessions change, and not once with the answer, since the results stay while a conversation is
// open over them, in which one can be closed or reopened. And nothing makes a session unseen: where
// the palette would, the New tab opens for that task, with what the session would start on.

/** What is on the Search tab, of what was found for `words`. */
export interface Searched {
    words: string;
    names: Found[];
    /** Where the words were said; `null` until that is known. */
    said: SearchHit[] | null;
}

/** What the store keeps of the Search tab while another shows. */
export interface PhoneSearch {
    /** What was found last, there again at once as the tab is. */
    shown: Searched | null;
    /** The result the Mac was asked to reopen or bring back, by its key, until it has answered. */
    going: string | null;
}

/** The words typed as they are asked for: one space apart, so that one typed after them asks nothing. */
export function searchedWords(text: string): string {
    return text.trim().split(/\s+/).join(" ");
}

/** What `answer` found for `words`; `null` for an answer to others, or none. */
function foundFor<T>(answer: AnswerFor<T> | null, words: string): T | null {
    return answer?.words === words ? answer.found : null;
}

/**
 * What the tab shows, after `shown`, once this was answered while `words` are typed. What was found
 * for older words stays until the names for these came, and then all of it goes in one step: said
 * words that came first wait for them, or the names would push them away under a finger. The very
 * same where nothing changed.
 */
export function searchedAfter(
    shown: Searched | null,
    words: string,
    names: AnswerFor<Found[]> | null,
    said: AnswerFor<SearchHit[]> | null,
): Searched | null {
    if (words === "") {
        return null;
    }
    const before = shown?.words === words ? shown : null;
    const named = foundFor(names, words) ?? before?.names;
    if (named === undefined) {
        return shown;
    }
    const heard = foundFor(said, words) ?? before?.said ?? null;
    if (before?.names === named && before.said === heard) {
        return before;
    }
    return { words, names: named, said: heard };
}

/**
 * How it stands with one of the two things asked for: known, being asked for, failed, or waiting for
 * the Mac to be reached. Never known because it failed: that would read as nothing found.
 */
export type SearchStanding = "known" | "asking" | "failed" | "waits";

/**
 * How it stands with what is asked for `words`, of which `answer` came last and is asked for anew
 * while `asking`. `known` says that something is shown for them, from before or from now.
 */
export function searchStanding(
    words: string,
    { answer, asking }: Answering<unknown>,
    known: boolean,
    up: boolean,
): SearchStanding {
    const failed = answer?.words === words && answer.found === null && !asking;
    if (known && !failed) {
        return "known";
    }
    if (!up) {
        return "waits";
    }
    return failed ? "failed" : "asking";
}

/**
 * How it stands with each part of the tab: the names, and under them what was said, which is not
 * there (`null`) before anything is, unless both are being asked for. Under older results it speaks
 * for those: the names alone say how it stands with the words typed.
 */
export function partsStanding(
    words: string,
    shown: Searched | null,
    names: Answering<Found[]>,
    said: Answering<SearchHit[]>,
    up: boolean,
): { names: SearchStanding; said: SearchStanding | null } {
    const current = shown?.words === words;
    const named = searchStanding(words, names, current, up);
    if (shown === null) {
        return { names: named, said: named === "asking" ? named : null };
    }
    if (current) {
        return { names: named, said: searchStanding(words, said, shown.said !== null, up) };
    }
    if (shown.said !== null) {
        return { names: named, said: "known" };
    }
    return { names: named, said: up ? "asking" : "waits" };
}

/** What a tap on a result does. */
export type SearchStep =
    | { kind: "open"; sessionId: number }
    /** Has the Mac reopen it, then opens it. */
    | { kind: "reopen"; sessionId: number }
    /** Goes to New for a repository, or with `task` for that one, which has no session open. */
    | { kind: "new"; project: string; task: string | null }
    /** Has the Mac bring the task back, then goes to New for it. */
    | { kind: "bring-back"; project: string; task: string };

/** A step the Mac has to do something for before anything opens. */
export type AskedOfTheMac = SearchStep & { kind: "reopen" | "bring-back" };

export function asksTheMac(step: SearchStep): step is AskedOfTheMac {
    return step.kind === "reopen" || step.kind === "bring-back";
}

function stepOf(found: Found, projects: Project[], now: number): SearchStep {
    const step = goStep(found, projects, now);
    switch (step.kind) {
        case "new-task":
            return { kind: "new", project: step.project, task: null };
        case "new-session":
            return { kind: "new", project: step.project, task: step.task };
        default:
            return step;
    }
}

/** One result. `resultLines` has it on as many lines whatever becomes of its session. */
export interface Result {
    /** Stable while it is listed, and another for the same session under the other heading. */
    key: string;
    /** Which of the two it was found by. */
    by: "name" | "said";
    title: string;
    /** What it is and where. */
    place: string;
    /** What a tap does, where that is more than opening it. */
    does: string | null;
    /** What else it is known by, or the words that were said. */
    more: string;
    step: SearchStep;
    /** The open session it is, for its mark; `null` for a closed one, a task or a repository. */
    session: Session | null;
    /** What to draw for a task or a repository; `null` for a session. */
    icon: { of: "project" | "task"; kind: RowKind } | null;
}

/** What the results are worked out with. */
export interface Around {
    projects: Project[];
    /** The time snoozes are looked at, in milliseconds (`snoozeNow`). */
    now: number;
    words: Words;
}

/** The names found, as results, in the palette's order and as many at most. */
export function namedResults({ names, words }: Searched, around: Around): Result[] {
    return foundInOrder(names, typedWords(words)[0] ?? "")
        .slice(0, MOST_PER_SECTION)
        .map((found) => {
            const [where, ...known] = placeParts(found, around.words);
            // A session has its status there instead, which nothing else has.
            const kind =
                found.kind === "session" ? [] : [capitalized(kindName(found, around.words))];
            const place = [...kind, ...(where === undefined ? [] : [where])].join(" · ");
            return resultOf(found, "name", { place, more: known.join(" · ") }, around);
        });
}

/** Whether more has the name than is listed. */
export function moreNamed({ names }: Searched): boolean {
    return names.length > MOST_PER_SECTION;
}

/** The sessions the words were said in, as results; none while that is not known. */
export function saidResults({ said, words }: Searched, around: Around): Result[] {
    return (said ?? []).map((hit) => {
        const found = sessionOf(hit, around.projects);
        const [where = ""] = placeParts(found, around.words);
        const place = hit.matches > 1 ? `${where} · ${hit.matches} places` : where;
        const more = `${hit.by_user ? "You: " : ""}${nearMatch(hit.snippet, words)}`;
        return resultOf(found, "said", { place, more }, around);
    });
}

/** The session of `hit`, as `find` would answer it. */
function sessionOf(hit: SearchHit, projects: Project[]): Found {
    return {
        kind: "session",
        project: hit.project,
        chats: projects.find((one) => one.name === hit.project)?.chats ?? false,
        task: hit.task,
        session_id: hit.session_id,
        title: hit.title,
        branch: null,
        pull: null,
        pull_title: null,
        issue: null,
        put_away: false,
        closed: hit.closed,
    };
}

function resultOf(
    found: Found,
    by: Result["by"],
    lines: Pick<Result, "place" | "more">,
    { projects, now, words }: Around,
): Result {
    const session = findSession(projects, found.session_id) ?? null;
    const today = asNow(found, session, projects);
    const step = stepOf(today, projects, now);
    return {
        ...lines,
        by,
        key: `${by}:${found.kind}:${found.project}:${found.task ?? ""}:${found.session_id ?? ""}`,
        title: today.title || (found.kind === "session" ? words.untitled : ""),
        does: doesSaid(step, today, words),
        step,
        session,
        icon: found.kind === "session" ? null : { of: found.kind, kind: rowKind(found, projects) },
    };
}

/** `found` as the tree has it by now: every open session is in it, with its title. */
function asNow(found: Found, session: Session | null, projects: Project[]): Found {
    const task = taskOf(projects, found);
    return {
        ...found,
        title: session?.title ?? found.title,
        closed: found.kind === "session" && session === null,
        put_away: task ? task.done_at !== null : found.put_away,
    };
}

function rowKind(found: Found, projects: Project[]): RowKind {
    if (found.chats) {
        return "chat";
    }
    return projects.find((one) => one.name === found.project)?.group ? "group" : "repository";
}

/** What a tap does, in words, where it is more than opening what was found. */
function doesSaid(step: SearchStep, found: Found, words: Words): string | null {
    if (step.kind === "reopen") {
        const back = found.put_away ? ` and brings its ${words.terms.task} back` : "";
        return `Closed: a tap reopens it${back}`;
    }
    if (step.kind === "open") {
        return found.put_away ? "Put away" : null;
    }
    const { project, task } = step;
    const kind = step.kind === "bring-back" ? step.kind : "new-session";
    const said =
        task === null
            ? stepSaid({ kind: "new-task", project }, found, words)
            : stepSaid({ kind, project, task }, found, words);
    return said && capitalized(said);
}

/**
 * The two lines under a result's title, as many whatever becomes of its session. What a tap does,
 * where that is more than opening it, stands where it is seen first: before what else a name is
 * known by, or before the place, as the words that were said have the last line to themselves.
 * While the Mac does it that is said there, and why it is off while that is `away`.
 */
export function resultLines(
    { by, place, does, more, step }: Result,
    { going, away }: { going: boolean; away: boolean },
): [string, string] {
    const said = asksTheMac(step) ? askedSaid(step, { going, away }, does) : does;
    const joined = (...parts: (string | null)[]) => parts.filter(Boolean).join(" · ");
    return by === "name" ? [place, joined(said, more)] : [joined(said, place), more];
}

function askedSaid(
    { kind }: AskedOfTheMac,
    { going, away }: { going: boolean; away: boolean },
    does: string | null,
): string | null {
    const reopens = kind === "reopen";
    if (going) {
        return reopens ? "Reopening…" : "Bringing it back…";
    }
    if (away) {
        return reopens
            ? "Closed: it can be reopened once the Mac can be reached"
            : "Put away: it can be brought back once the Mac can be reached";
    }
    return does;
}

/** How many characters stand before the words searched for, on a line cut off at its end. */
const BEFORE_MATCH = 18;

/** `snippet` from a little before `words`, which stand in the middle of it: a narrow line ends sooner. */
export function nearMatch(snippet: string, words: string): string {
    const at = snippet.toLowerCase().indexOf(words.toLowerCase());
    if (at <= BEFORE_MATCH) {
        return snippet;
    }
    const space = snippet.indexOf(" ", at - BEFORE_MATCH);
    const from = space === -1 || space >= at ? at : space + 1;
    return `…${snippet.slice(from)}`;
}

/** Which results are listed, in words, which are others whenever one can have come under a finger. */
export function listedKeys(results: Result[]): string {
    return results.map(({ key }) => key).join(" ");
}

/**
 * What tells the press guard of each part (`SafePresses`) that a finger already on its way down may
 * land on something else there: another once other results are listed, once a tap on one of them
 * does something else, as its session was closed or reopened, and once a search failed, as the way
 * to try again comes with that. The very same while a search is only asked again, for which no press
 * may be lost. What was said also moves with all that stands over it, and never the other way round.
 */
export function movedParts(
    shown: Searched | null,
    named: Result[],
    said: Result[],
    stands: { names: SearchStanding; said: SearchStanding | null },
): { names: string; said: string } {
    const words = shown?.words ?? "";
    const over = [words, listedKeys(named), shown !== null && moreNamed(shown)];
    const failed = stands.names === "failed";
    return {
        names: [words, listedSteps(named), failed].join("\n"),
        said: [...over, failed, listedSteps(said), stands.said === "failed"].join("\n"),
    };
}

function listedSteps(results: Result[]): string {
    return results.map(({ key, step }) => `${key}=${step.kind}`).join(" ");
}
