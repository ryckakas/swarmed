// The reasoning a model writes into its reply rather than passing it on apart: an open model's
// `<think>` block, or one a user's own rules ask for, such as `<contemplator>`. Pure, so it can
// be tested.

/** The tags reasoning written into a reply is wrapped in, ahead of the reply. */
const REASONING_TAGS = ["think", "thinking", "thought", "reasoning", "contemplator"];
/** The tags a reply that follows such reasoning may be wrapped in, as a whole. */
const ANSWER_TAGS = ["final_answer", "answer"];

const OPENS_REASONING = new RegExp(`^\\s*<(${REASONING_TAGS.join("|")})>`, "i");
const OPENS_ANSWER = new RegExp(`^\\s*<(${ANSWER_TAGS.join("|")})>`, "i");

/** A reply with the reasoning written into it taken out. */
export interface Reasoned {
    /** The reasoning, trimmed; `null` for a reply that holds none. */
    thinking: string | null;
    /** The reply itself, out of any tag it was wrapped in. */
    reply: string;
}

/**
 * `text` split into the reasoning a model wrote at its very start, in one of the tags above,
 * and the reply after it, taken out of a `<final_answer>` it may be wrapped in. Tags anywhere
 * else are the reply's own and stay. While it is still being written (`streaming`), a block
 * not closed yet is all reasoning so far, and a tag only partly written is left out, so that
 * no tag shows even for a moment.
 */
export function splitReasoning(text: string, streaming = false): Reasoned {
    const opening = OPENS_REASONING.exec(text);
    if (opening === null) {
        return { thinking: null, reply: unwrapped(text, streaming) };
    }
    const tag = opening[1] ?? "";
    const rest = text.slice(opening[0].length);
    // Found in the text itself: a lowercased copy can be longer (`İ`), its places not the text's.
    const closing = new RegExp(`</${tag}>`, "i").exec(rest);
    if (closing === null) {
        const thinking = streaming ? withoutPartialTag(rest, [`/${tag}`]) : rest;
        return { thinking: thinking.trim(), reply: "" };
    }
    const reply = rest.slice(closing.index + closing[0].length);
    return { thinking: rest.slice(0, closing.index).trim(), reply: unwrapped(reply, streaming) };
}

/** `reply` out of the answer tag it is wrapped in, if it starts with one. */
function unwrapped(reply: string, streaming: boolean): string {
    if (streaming && startsTag(reply, [...REASONING_TAGS, ...ANSWER_TAGS])) {
        return "";
    }
    const opening = OPENS_ANSWER.exec(reply);
    if (opening === null) {
        return reply;
    }
    const tag = opening[1] ?? "";
    const rest = reply.slice(opening[0].length);
    // Its closing tag wherever it stands: a model may add a word after the answer.
    const closed = rest.replace(new RegExp(`</${tag}>`, "i"), "");
    return (streaming ? withoutPartialTag(closed, [`/${tag}`]) : closed).trim();
}

/** Whether all of `text` but blank space is the start of one of the opening `tags`. */
function startsTag(text: string, tags: string[]): boolean {
    const start = text.trimStart().toLowerCase();
    return start.startsWith("<") && tags.some((tag) => `<${tag}>`.startsWith(start));
}

/** `text` without the start of one of `tags` that it may end in, still being written. */
function withoutPartialTag(text: string, tags: string[]): string {
    const at = text.lastIndexOf("<");
    if (at === -1) {
        return text;
    }
    const tail = text.slice(at).toLowerCase();
    return tags.some((tag) => `<${tag}>`.toLowerCase().startsWith(tail)) ? text.slice(0, at) : text;
}

/** The first line of a thought that is not blank, to stand for it while it is folded. */
export function thoughtLine(text: string): string {
    const line = text.split("\n").find((one) => one.trim() !== "") ?? "";
    // A thought often opens with a heading in bold; its stars would only be noise here.
    return line.trim().replace(/^\*\*(.+)\*\*$/, "$1");
}
