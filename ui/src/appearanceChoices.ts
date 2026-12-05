// What the settings' Appearance offers, in the style's words. Pure, so it can be tested.

import type { Layout, Style } from "./api/types";
import { type Words, wordsFor } from "./wording";

/**
 * Real labels of a style, as its card shows them: the buttons that start a task and a session,
 * and the settings' name. Each style says at least one of them its own way.
 */
export function styleSample(style: Style): string {
    const words = wordsFor(style);
    return [words.startTask, words.newSession, words.settings].join(" · ");
}

/** The layouts on offer, with the names to show and what each is for, in the style's words. */
export function layoutChoices(words: Words): [Layout, string, string][] {
    return [
        ["classic", "Classic", `Dense, with small text: the most ${words.sessions} in view.`],
        ["senior", "Senior", "Larger text, taller rows, larger buttons, stronger contrast."],
        ["custom", "Custom", "Your own sizes, spacing, fonts and colours, as JSON."],
    ];
}

/** The options, with the current value added if a hand-edited settings file holds another. */
export function withCurrent(options: [string, string][], current: string): [string, string][] {
    const known = options.some(([value]) => value === current);
    return known ? options : [...options, [current, `${current}%`]];
}
