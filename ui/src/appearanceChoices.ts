// What the settings' Appearance offers, in the style's words. Pure, so it can be tested.

import type { Layout, Style } from "./api/types";
import { isSwarm } from "./appearance";
import { type Words, wordsFor } from "./wording";

/** Real labels of a style: its buttons that start a task and add a repository, and a fold. */
function labelsOf(style: Style): string {
    const words = wordsFor(style);
    return [words.startTask, words.addRepository, words.done(2)].join(" · ");
}

/**
 * Real labels of a style, as its card shows them: the buttons that start a task and add a
 * repository, and the fold of tasks done. A style that says them as the plain words do says
 * that it draws the swarm's eggs and larvae, which is what sets it apart.
 */
export function styleSample(style: Style): string {
    const sample = labelsOf(style);
    const sameWords = style !== "plain" && sample === labelsOf("plain");
    return sameWords && isSwarm(style) ? `${sample}, with eggs and larvae` : sample;
}

/** The layouts on offer, with the names to show and what each is for, in the style's words. */
export function layoutChoices(words: Words): [Layout, string, string][] {
    return [
        ["classic", "Classic", `Dense, with small text: the most ${words.sessions} in view.`],
        ["senior", "Senior", "Larger text, taller rows, larger buttons, stronger contrast."],
        ["custom", "Custom", "Your own sizes, spacing, fonts and colours, as JSON."],
    ];
}

/**
 * The text sizes, with the current one added if a hand-edited settings file holds another, said
 * as edited by hand: "112%, by hand". It is offered only while it is in use.
 */
export function withCurrent(options: [string, string][], current: string): [string, string][] {
    const known = options.some(([value]) => value === current);
    return known ? options : [...options, [current, `${current}%, by hand`]];
}
