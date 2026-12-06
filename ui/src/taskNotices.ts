// A task notification is the block Claude Code writes into a conversation when work it left in
// the background ends: `<task-notification>` with a field per tag inside it (`<task-id>`,
// `<status>`, `<summary>`, `<result>`, `<usage>` and the like). One can reach a user's message
// as text: copied from claude.ai or the Claude app and pasted, often large enough to be sent
// inside a numbered paste wrapper (`pastes.ts`), or typed there under Remote Control. Read here
// only so that the transcript can draw it as a readable card (`TaskNotice.tsx`).
//
// Display only, and the message stays whose it was: nothing here makes such text an agent's
// event, reads the output file it names, acts on what it says or changes a session. Only a
// block whose every part is understood becomes a notice; anything else (no closing tag, text
// between the fields, a field left open) stays the text it was. A tag not known here is kept
// and shown as said, and a repeated task id is drawn each time it comes. Pure.

import type { BackgroundState } from "./api/types";
import { formatDuration } from "./turns";

/**
 * One block, from its opening tag to the first closing one, with no other opening tag between:
 * one never closed is passed over, and costs the one after it nothing.
 */
const NOTICE = /<task-notification>((?:(?!<task-notification>)[\s\S])*?)<\/task-notification>/g;

/** One field inside a block or its usage: a tag, what it says, and the same tag closing it. */
const FIELD = /\s*<([a-z][\w-]*)>([\s\S]*?)<\/\1>/;

/** One figure of a usage written as lines instead of tags: `total_tokens: 1200`. */
const LINE = /^\s*([a-z][\w-]*):\s*(\S.*?)\s*$/;

/** What a field says, by its tag, as read from inside a block. */
interface Field {
    tag: string;
    text: string;
}

/** A figure of the usage a notification reports: what was used, and how much. */
export interface UsageFigure {
    /** As shown: `1,200 tokens`, `4 tool uses`, `9s`. */
    said: string;
}

/** A field shown under the card's fold: what it is, and what it says. */
export interface NoticeDetail {
    label: string;
    text: string;
    /** An id or a path, drawn as code: shown as text, never opened or read. */
    code: boolean;
}

/** A task notification read from a message, for drawing. */
export interface TaskNotice {
    /** The block as it stands in the message, tags and all. */
    raw: string;
    /** Its one line about the task (`<summary>`), as said. */
    summary: string | null;
    /** How it ended (`<status>`), as said. */
    status: string | null;
    /** The task it is about (`<task-id>`); the same one can be reported again. */
    taskId: string | null;
    /** The usage figures it reports that are known here, in the order given. */
    usage: UsageFigure[];
    /** Every other field, in the order given, as said, the result among them. */
    details: NoticeDetail[];
}

/** A piece of text with its task notifications taken out of it, in order. */
export type NoticePiece = { kind: "text"; text: string } | { kind: "notice"; notice: TaskNotice };

/**
 * The states the Background list names for how a task ended, by the status words Claude Code
 * writes for them, so that the card says it in the same words. Read as `claude.rs` reads its
 * own notifications, but for a word it does not know, which the card shows as said. Running is
 * none of them: the card is words someone sent, never work drawn as at work.
 */
const STATES = new Map<string, BackgroundState>([
    ["completed", "completed"],
    ["failed", "failed"],
    ["stopped", "stopped"],
    ["killed", "stopped"],
]);

/** Which of the Background list's states `status` is, or `null` for a word not known here. */
export function noticeState(status: string | null): BackgroundState | null {
    return status === null ? null : (STATES.get(status.toLowerCase()) ?? null);
}

/**
 * What the fields known here are called under the fold, and which are drawn as code. Maps,
 * as the tables below are: a tag is anyone's, and one named `constructor` is no field of ours.
 */
const LABELS = new Map<string, { label: string; code: boolean }>([
    ["result", { label: "Result", code: false }],
    ["note", { label: "Note", code: false }],
    ["task-id", { label: "Task", code: true }],
    ["tool-use-id", { label: "Tool call", code: true }],
    ["output-file", { label: "Output file", code: true }],
]);

/** How many of something, said: `1,200 tokens`, `1 tool use`. */
function counted(one: string, many: string): (count: number) => string {
    return (count) => `${count.toLocaleString("en-US")} ${count === 1 ? one : many}`;
}

/** The usage figures known here, by their tag, with how one is said. */
const FIGURES = new Map<string, (count: number) => string>([
    ["total_tokens", counted("token", "tokens")],
    ["subagent_tokens", counted("token", "tokens")],
    ["tool_uses", counted("tool use", "tool uses")],
    ["duration_ms", formatDuration],
]);

/**
 * `text` with every task notification in it taken out as a notice, and what stands around
 * them as text. A notice is a block of its own, so the one line break that put it on a line of
 * its own is left out on either side of it. A block that cannot be read whole stays text.
 */
export function noticesApart(text: string): NoticePiece[] {
    const pieces: NoticePiece[] = [];
    let from = 0;
    let afterNotice = false;
    const typed = (words: string) => {
        if (words !== "") {
            pieces.push({ kind: "text", text: words });
        }
    };
    for (const match of text.matchAll(NOTICE)) {
        const notice = noticeFrom(match[0], match[1] ?? "");
        if (notice === null) {
            continue;
        }
        typed(besideBlock(text.slice(from, match.index), afterNotice, true));
        pieces.push({ kind: "notice", notice });
        from = match.index + match[0].length;
        afterNotice = true;
    }
    typed(besideBlock(text.slice(from), afterNotice, false));
    return pieces;
}

/**
 * Text between blocks drawn on their own, such as a notice or a quote, without the one line
 * break that sets it apart from the block after it, before it, or both.
 */
export function besideBlock(text: string, afterBlock: boolean, beforeBlock: boolean): string {
    const start = afterBlock && text.startsWith("\n") ? 1 : 0;
    const end =
        beforeBlock && text.endsWith("\n") && text.length > start ? text.length - 1 : undefined;
    return text.slice(start, end);
}

/**
 * The notice a block is, from its whole text and what stands between its tags: `null` if that
 * is not fields alone, or if none of them says what the card shows first.
 */
function noticeFrom(raw: string, inside: string): TaskNotice | null {
    const fields = fieldsIn(inside);
    if (fields === null) {
        return null;
    }
    const first = (tag: string) => fields.find((field) => field.tag === tag) ?? null;
    const summary = first("summary");
    const status = first("status");
    const taskId = first("task-id");
    if (summary === null && status === null && taskId === null) {
        return null;
    }
    const usage: UsageFigure[] = [];
    const details: NoticeDetail[] = [];
    for (const field of fields) {
        if (field === summary || field === status) {
            continue;
        }
        if (field.tag === "usage") {
            usageOf(field.text, usage, details);
            continue;
        }
        details.push(detailOf(field));
    }
    return {
        raw,
        summary: summary?.text ?? null,
        status: status?.text ?? null,
        taskId: taskId?.text ?? null,
        usage,
        details,
    };
}

/** The fields `inside` is made of, in order; `null` if anything else stands between them. */
function fieldsIn(inside: string): Field[] | null {
    // A pattern of its own each time: a sticky one keeps where it got to.
    const field = new RegExp(FIELD.source, "y");
    const fields: Field[] = [];
    let end = 0;
    for (let match = field.exec(inside); match !== null; match = field.exec(inside)) {
        fields.push({ tag: match[1] ?? "", text: (match[2] ?? "").trim() });
        end = field.lastIndex;
    }
    return inside.slice(end).trim() === "" ? fields : null;
}

/** A field under the fold, by the name it is known by here, or else by its own tag. */
function detailOf(field: Field): NoticeDetail {
    const known = LABELS.get(field.tag);
    return { label: known?.label ?? field.tag, text: field.text, code: known?.code ?? false };
}

/**
 * Adds what a usage says to the figures known here, or to the details as said: written in
 * tags or in lines of `name: value`, each figure counted only if its name is known and its
 * value a whole number. Usage written in neither form is one detail, as said.
 */
function usageOf(text: string, usage: UsageFigure[], details: NoticeDetail[]) {
    if (text === "") {
        return;
    }
    const figures = fieldsIn(text) ?? linesIn(text);
    if (figures === null || figures.length === 0) {
        details.push({ label: "Usage", text, code: false });
        return;
    }
    for (const figure of figures) {
        const say = FIGURES.get(figure.tag);
        const count = /^\d+$/.test(figure.text) ? Number(figure.text) : null;
        if (say !== undefined && count !== null) {
            usage.push({ said: say(count) });
        } else {
            details.push({ label: figure.tag, text: figure.text, code: false });
        }
    }
}

/** A usage written as lines of `name: value`; `null` if any line that holds words is not. */
function linesIn(text: string): Field[] | null {
    const fields: Field[] = [];
    for (const line of text.split("\n")) {
        if (line.trim() === "") {
            continue;
        }
        const match = LINE.exec(line);
        if (match === null) {
            return null;
        }
        fields.push({ tag: match[1] ?? "", text: match[2] ?? "" });
    }
    return fields;
}
