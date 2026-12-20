import type { AgentEvent, TurnChanges } from "./api/types";
import { typedAgain } from "./githubMentions";
import { nothingWritten, tokensAgain } from "./pastes";
import { type Draft, isEmpty } from "./sending";
import { isFromSession, splitFiles } from "./transcript";

// Taking a session back to before one of its messages (#364): which messages it can go back
// to, and what goes back into the message box. Pure, so it can be tested.

/**
 * The places in `events` of the parts rewinds dropped: from the message each took the session
 * back to before, up to the rewind itself, as the core counts them (`rewind.rs`).
 */
export function droppedRanges(events: AgentEvent[]): [number, number][] {
    const messages = events.flatMap((event, at) => (event.type === "user_message" ? [at] : []));
    return events.flatMap((event, at): [number, number][] => {
        if (event.type !== "rewound") {
            return [];
        }
        const start = messages[event.to];
        return start !== undefined && start < at ? [[start, at]] : [];
    });
}

/** A message the session can be taken back to before. */
export interface RewindChoice {
    /** Its number, counting from 0 every message sent into the session. */
    number: number;
    /** The start of what the user wrote, as they typed it. */
    text: string;
}

/**
 * The messages the user sent that are still in the conversation, newest first: what `/rewind`
 * offers to go back to before. A message another session left is in the conversation too, but
 * is not the user's to edit.
 */
export function rewindChoices(events: AgentEvent[]): RewindChoice[] {
    const dropped = droppedRanges(events);
    const choices: RewindChoice[] = [];
    let number = 0;
    events.forEach((event, at) => {
        if (event.type !== "user_message") {
            return;
        }
        const counts = !dropped.some(([start, end]) => at >= start && at < end);
        if (counts && !isFromSession(event.text)) {
            choices.push({ number, text: messageWords(event.text) });
        }
        number += 1;
    });
    return choices.toReversed();
}

/** The text of message number `number` of a session, as it was sent; `null` if it has none. */
export function messageSent(events: AgentEvent[], number: number): string | null {
    const sent = events.filter((event) => event.type === "user_message")[number];
    return sent?.type === "user_message" ? sent.text : null;
}

/**
 * A sent message as the user typed it, for the message box: what it mentions as tokens, what
 * was pasted large or quoted as their tokens, and the files apart.
 */
export function draftOf(message: string): Draft {
    const { text, files } = splitFiles(message);
    return { text: tokensAgain(typedAgain(text)), files, images: [] };
}

/**
 * The message box once a message goes back into it: the message alone if the box was empty;
 * otherwise the message first and what was typed after it, so that nothing typed is lost.
 */
export function withEdited(now: Draft, message: Draft): Draft {
    if (isEmpty(now)) {
        return message;
    }
    const text = [message.text, now.text].filter((part) => part !== "").join("\n\n");
    const files = [...message.files, ...now.files.filter((file) => !message.files.includes(file))];
    return { text, files, images: now.images };
}

/** How long the start of a message may be where a rewind's line names it. */
const NAMED_CHARS = 60;

/**
 * A sent message named by its start, as the user typed it: its tokens, not what they stood for,
 * and nothing of what Swarmed listed under it. Nothing is noted for a token to send again.
 */
export function messageWords(message: string): string {
    const { text } = splitFiles(message);
    return messageNamed(tokensAgain(typedAgain(text), nothingWritten()));
}

/** A message named by its start: its first line, cut short if long. */
export function messageNamed(text: string): string {
    const line = (text.split("\n").find((one) => one.trim() !== "") ?? "").trim();
    return line.length <= NAMED_CHARS ? line : `${line.slice(0, NAMED_CHARS - 1)}…`;
}

/**
 * What a rewind's line says: where the session was taken back to, by the start of the message
 * (`named`), and whether its files went back too and were put back since.
 */
export function rewoundSaid(named: string, files: boolean, putBack: boolean): string {
    const what = files && !putBack ? "Taken back, files too," : "Taken back";
    const back = files && putBack ? " The files were put back since." : "";
    const before = named === "" ? "the message" : `“${named}”`;
    return `${what} to before ${before}.${back}`;
}

/** How a commit and a branch are called, in the style's words. */
export interface CommitTerms {
    commit: string;
    commits: string;
    branch: string;
    branches: string;
    repository: string;
}

const PLAIN_TERMS: CommitTerms = {
    commit: "commit",
    commits: "commits",
    branch: "branch",
    branches: "branches",
    repository: "repository",
};

/**
 * What a rewind's line says of commits made since, which stay on the branch, in the style's
 * words (`terms`): "1 seal made since stays on the strain". A group task's session (`group`)
 * took back every member's files, whose commits stay each on its own repository's branch: "2
 * commits made since stay on their branches".
 */
export function commitsSaid(
    commits: number | null | undefined,
    terms: CommitTerms = PLAIN_TERMS,
    group = false,
): string | null {
    if (!commits) {
        return null;
    }
    const one = commits === 1;
    const made = one
        ? `1 ${terms.commit} made since stays`
        : `${commits} ${terms.commits} made since stay`;
    const where = group
        ? one
            ? `its ${terms.repository}'s ${terms.branch}`
            : `their ${terms.branches}`
        : null;
    return `${made} on ${where ?? `the ${terms.branch}`}: only the files went back.`;
}

/**
 * What the rewind dialog says of commits before any is counted: they stay on the branch, or for
 * a group task's session (`group`) each on its own repository's.
 */
export function commitsStaySaid(terms: CommitTerms, group: boolean): string {
    return group
        ? `Any ${terms.commit} stays on its ${terms.repository}'s ${terms.branch}: only the files go back.`
        : `Any ${terms.commit} stays on the ${terms.branch}: only the files go back.`;
}

/** How a repository and a worktree are called, in the style's words. */
export interface WorktreeTerms {
    repository: string;
    repositories: string;
    worktree: string;
    worktrees: string;
}

/** Where a rewind takes files back, as the rewind dialog names it. */
export interface WorktreesSaid {
    /** What goes back to how it was: "the worktree", "each repository's worktree". */
    goesBack: string;
    /** What nothing outside of comes back: "the worktree", "the repositories' worktrees". */
    outside: string;
}

/**
 * Where a rewind takes files back, in the style's words (`terms`): the worktree, or for a group
 * task's session (`group`) every member's, each repository's own.
 */
export function worktreesSaid(terms: WorktreeTerms, group: boolean): WorktreesSaid {
    if (!group) {
        const one = `the ${terms.worktree}`;
        return { goesBack: one, outside: one };
    }
    return {
        goesBack: `each ${terms.repository}'s ${terms.worktree}`,
        outside: `the ${terms.repositories}' ${terms.worktrees}`,
    };
}

/** A turn that taking the session back would drop, as "What goes" lists it. */
export interface TurnGoing {
    /** The number of the message that began it, counting from 0 every message sent. */
    message: number;
    /** How many tools the agent called in it. */
    tools: number;
    /** Whether it is still under way. */
    running: boolean;
}

/**
 * The turns taking the session back to before message `message` drops: that message's and each
 * one's after it that still counts, with how many tools the agent called in it. The last is under
 * way while the session works or waits (`busy`).
 */
export function turnsGoing(events: AgentEvent[], message: number, busy: boolean): TurnGoing[] {
    const dropped = droppedRanges(events);
    const turns: TurnGoing[] = [];
    let number = -1;
    events.forEach((event, at) => {
        if (event.type === "user_message") {
            number += 1;
            const counts = !dropped.some(([start, end]) => at >= start && at < end);
            if (counts && number >= message) {
                turns.push({ message: number, tools: 0, running: false });
            }
            return;
        }
        const current = turns.at(-1);
        if (event.type === "tool_use" && current?.message === number) {
            current.tools += 1;
        }
    });
    const last = turns.at(-1);
    return busy && last ? [...turns.slice(0, -1), { ...last, running: true }] : turns;
}

/** How many tools were called, in words: "4 tool calls". */
export function toolsSaid(tools: number): string {
    if (tools === 0) {
        return "No tool calls";
    }
    return tools === 1 ? "1 tool call" : `${tools} tool calls`;
}

/** Lines added and removed in all. */
export interface Lines {
    added: number;
    removed: number;
}

/** The lines a turn added and removed, its binary and very large files aside. */
export function linesChanged(changes: TurnChanges): Lines {
    return changes.files.reduce(
        (sum, file) => ({
            added: sum.added + (file.added ?? 0),
            removed: sum.removed + (file.removed ?? 0),
        }),
        { added: 0, removed: 0 },
    );
}

/**
 * The whole of message number `number` as the user typed it, its files apart; empty if none.
 * Only shown, never put back in the box: its pastes are read into a store of its own, so that
 * drawing it again leaves the box's pastes and their numbers alone.
 */
export function messageTyped(events: AgentEvent[], number: number): string {
    const sent = messageSent(events, number);
    if (sent === null) {
        return "";
    }
    const { text } = splitFiles(sent);
    return tokensAgain(typedAgain(text), nothingWritten());
}

/** What taking the files back too would do, over the files it names: "With the files: 4 files go back." */
export function filesSaid(count: number): string {
    if (count === 0) {
        return "No file differs from how it was before this message.";
    }
    return `With the files: ${count === 1 ? "1 file goes" : `${count} files go`} back.`;
}

/** A number of turns in the style's words for one and several: "1 molt", "3 molts". */
export function turnsCounted(count: number, turn: string, turns: string): string {
    return `${count} ${count === 1 ? turn : turns.toLowerCase()}`;
}

/** Whether the agent goes on in its own conversation after a rewind, in a sentence. */
export function resumesSaid(resumes: boolean, agent: string): string {
    return resumes
        ? `The ${agent} resumes its own conversation just before it.`
        : `The ${agent} starts a new conversation and is told what was said up to it.`;
}
