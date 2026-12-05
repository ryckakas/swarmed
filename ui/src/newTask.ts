// What the new-task screen shows around its box: the saved prompts offered as chips, what one
// does to the text already typed, and the keys listed at its foot. Pure, so it can be tested.

import type { Template } from "./api/types";
import { HOTKEYS, keyCaps, LOCAL_HOTKEYS } from "./hotkeys";
import type { Words } from "./wording";

/** How many saved prompts stand under the box before "More…" shows the rest. */
export const PROMPTS_SHOWN = 4;

/** The saved prompts offered as chips: the first few, or every one once more were asked for. */
export function promptsShown(
    templates: Template[],
    all: boolean,
): { shown: Template[]; more: number } {
    const shown = all ? templates : templates.slice(0, PROMPTS_SHOWN);
    return { shown, more: templates.length - shown.length };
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

/** A key the screen's foot lists, as its caps, and what it does there. */
export interface KeyHint {
    caps: string[];
    label: string;
}

/** The keys of a shortcut handled where it happens, by what the shortcuts list says it does. */
function localKeys(label: string): string | null {
    return LOCAL_HOTKEYS.find((hotkey) => hotkey.label === label)?.keys ?? null;
}

/**
 * The keys the new-task screen lists at its foot, from the shortcuts table so they stay true:
 * what sends, named as the style names starting a task ("new brood") or, with no repository, a
 * chat; a new line; and search.
 */
export function newTaskKeys(words: Words, chat: boolean): KeyHint[] {
    const search = HOTKEYS.find((hotkey) => hotkey.id === "search")?.keys ?? null;
    const listed: [string | null, string][] = [
        [localKeys("Send the message"), chat ? `new ${words.chat}` : lowerFirst(words.startTask)],
        [localKeys("New line in the message"), "new line"],
        [search, lowerFirst(words.searchPlaceholder)],
    ];
    return listed.flatMap(([keys, label]) =>
        keys === null ? [] : [{ caps: keyCaps(keys), label }],
    );
}

function lowerFirst(text: string): string {
    return text.charAt(0).toLowerCase() + text.slice(1);
}
