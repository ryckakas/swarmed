// What the new-task screen shows around its box: the saved prompts offered as chips, what one
// does to the text already typed, the issues and From a terminal cards under it and the keys
// listed at its foot. Pure, so it can be tested.

import type {
    Issue,
    IssueList,
    OutsideSession,
    OutsideSessions,
    Project,
    Template,
} from "./api/types";
import { HOTKEYS, type HotkeyId, type KeyHint, keyCaps, LOCAL_HOTKEYS } from "./hotkeys";
import { uncapitalized, type Words } from "./wording";

/**
 * How many issues, conversations from a terminal and sessions to go back to the screen lists
 * under the box.
 */
export const LISTED = 3;

/** A repository's first issues as read for the screen, or why they could not be. */
export type IssuesRead = { project: string } & ({ list: IssueList } | { problem: string });

/**
 * What the issues card under the box shows: skeleton rows while the source is asked, the first
 * `LISTED` issues once it answers, or why there are none. Each is drawn in the same room, so
 * nothing on the screen moves when the answer comes.
 */
export type IssuesCard =
    | { kind: "loading" }
    | { kind: "issues"; list: IssueList; issues: Issue[] }
    | { kind: "empty" }
    | { kind: "unavailable"; why: string }
    | { kind: "failed"; problem: string };

/** What the issues card shows for what was read: loading while nothing is yet (`null`). */
export function issuesCard(read: IssuesRead | null): IssuesCard {
    if (read === null) {
        return { kind: "loading" };
    }
    if ("problem" in read) {
        return { kind: "failed", problem: read.problem };
    }
    const { list } = read;
    if (list.unavailable !== null) {
        return { kind: "unavailable", why: list.unavailable };
    }
    const issues = list.issues.slice(0, LISTED);
    return issues.length === 0 ? { kind: "empty" } : { kind: "issues", list, issues };
}

/** What the issues card says in place of its issues; `null` while it lists them or asks. */
export function issuesNote(card: IssuesCard): string | null {
    switch (card.kind) {
        case "loading":
        case "issues":
            return null;
        case "empty":
            return "No open issues.";
        case "unavailable":
            return `No issues can be listed here: ${card.why}`;
        case "failed":
            return `The issues could not be read: ${card.problem}`;
    }
}

/** The first page of every conversation from a terminal on this machine, or why it could not be read. */
export type OutsideRead = { list: OutsideSessions } | { problem: string };

/**
 * What the From a terminal card shows: skeleton rows while the conversations are read, the
 * newest `LISTED` once they are, a note where there is none to take in, or why they could not be
 * read. Each is drawn in the same room, so nothing beside the card moves when they arrive.
 */
export type OutsideCard =
    | { kind: "loading" }
    | { kind: "conversations"; list: OutsideSessions; shown: OutsideSession[] }
    | { kind: "none" }
    | { kind: "failed"; problem: string };

/** What the From a terminal card shows for what was read: loading while nothing is yet (`null`). */
export function outsideCard(read: OutsideRead | null): OutsideCard {
    if (read === null) {
        return { kind: "loading" };
    }
    if ("problem" in read) {
        return { kind: "failed", problem: read.problem };
    }
    const shown = read.list.sessions.slice(0, LISTED);
    return shown.length === 0
        ? { kind: "none" }
        : { kind: "conversations", list: read.list, shown };
}

/**
 * What the card's way to every conversation says: how many there are, or no count while older
 * ones are left to read, which only the dialog reads.
 */
export function outsideAll(list: OutsideSessions): string {
    return list.older === null ? `All ${list.sessions.length}` : "All";
}

/** What the From a terminal card says in place of its conversations; `null` while it lists or reads them. */
export function outsideCardNote(card: OutsideCard): string | null {
    switch (card.kind) {
        case "loading":
        case "conversations":
            return null;
        case "none":
            return "No conversation from a terminal to take in.";
        case "failed":
            return `The conversations could not be read: ${card.problem}`;
    }
}

/** How many saved prompts stand under the box before "More…" shows the rest. */
export const PROMPTS_SHOWN = 4;

/**
 * The saved prompts offered as chips: the first few in the order the user keeps them in, or every
 * one once more were asked for.
 */
export function promptsShown(
    templates: Template[],
    all: boolean,
): { shown: Template[]; more: number } {
    const shown = all ? templates : templates.slice(0, PROMPTS_SHOWN);
    return { shown, more: templates.length - shown.length };
}

/** What a saved prompt's chip says: its label, or `/name` when it has none. */
export function chipText(template: Template): string {
    const label = template.label.trim();
    return label === "" ? `/${template.name}` : label;
}

/**
 * How many places a prompt renamed from `from` to `to` moves back to stand where it stood in
 * `before`, now that `now` holds it as saved anew, last; 0 when it is where it was or was new.
 * Its chip keeps its place.
 */
export function renamedMoveBy(before: Template[], now: Template[], from: string, to: string) {
    const was = before.findIndex((template) => template.name === from);
    const is = now.findIndex((template) => template.name === to);
    return was < 0 || is < 0 ? 0 : was - is;
}

/**
 * What the box holds once a saved prompt is chosen from its chip, as choosing it from the `/`
 * list puts it in. The prompt goes first; anything the user typed stays, under it, as it does
 * for an issue's (`withIssuePrompt`). A saved prompt a chip put there before, as it was put in,
 * gives way to the new one, so choosing another chip changes the prompt and keeps the rest.
 */
export function withChosenPrompt(typed: string, templates: Template[], text: string): string {
    const kept = withoutChosen(typed.trim(), templates);
    return kept === "" ? text : `${text}\n\n${kept}`;
}

/** `typed` without a saved prompt at its start, as a chip put it there; as it is otherwise. */
function withoutChosen(typed: string, templates: Template[]): string {
    for (const { text } of templates) {
        const prompt = text.trim();
        if (typed === prompt) {
            return "";
        }
        if (typed.startsWith(`${prompt}\n\n`)) {
            return typed.slice(prompt.length).trim();
        }
    }
    return typed;
}

/** The keys of a shortcut handled where it happens, by what the shortcuts list says it does. */
function localKeys(label: string): string | null {
    return LOCAL_HOTKEYS.find((hotkey) => hotkey.label === label)?.keys ?? null;
}

/** The keys of a shortcut in the table, by its id. */
function tableKeys(id: HotkeyId): string | null {
    return HOTKEYS.find((hotkey) => hotkey.id === id)?.keys ?? null;
}

/** What a new task goes into: a repository, a group of them, or none, for a chat. */
export type PlaceKind = "repository" | "group" | "chat";

/** The kind of place a new task goes into, from the repository or group picked, if any. */
export function placeKind(repository: Project | null, group: Project | null): PlaceKind {
    if (repository) {
        return "repository";
    }
    return group ? "group" : "chat";
}

/**
 * The keys the new-task screen lists at its foot, from the shortcuts table so they stay true:
 * what sends, named as the style names starting a task ("new brood") or, with no repository, a
 * chat; what starts it later, for a task in a repository only, as neither a chat nor a group's
 * task is scheduled; a new line; search; and the palette, which goes anywhere from here.
 */
export function newTaskKeys(words: Words, place: PlaceKind): KeyHint[] {
    const listed: [string | null, string][] = [
        [
            localKeys("Send the message"),
            place === "chat" ? `new ${words.chat}` : uncapitalized(words.startTask),
        ],
        [place === "repository" ? tableKeys("send-later") : null, "start later"],
        [localKeys("New line in the message"), "new line"],
        [tableKeys("search"), uncapitalized(words.searchPlaceholder)],
        [tableKeys("palette"), "go to or run anything"],
    ];
    return listed.flatMap(([keys, does]) =>
        keys === null ? [] : [{ keys: [keyCaps(keys).join("")], does }],
    );
}
