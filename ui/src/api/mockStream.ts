// A long reply written piece by piece, for checking that a transcript at its bottom follows it to
// its end (`stream`): prose, a list, code blocks and a table, with tool calls and a thought
// between its parts, each part longer than a pane is tall. And a turn that ends with a command
// left in the background, followed by one the agent starts by itself when it ends (`wake`), for
// checking that the view follows a turn's end and what arrives after it.

import type { AgentEvent, BackgroundState, SessionStatus } from "./types";

/** One event of the reply, and when it comes, in the mock agent's steps. */
export interface Streamed {
    at: number;
    event: AgentEvent;
    /** Whether it is kept, as a whole reply is; a piece of one is only shown. */
    kept: boolean;
    /**
     * The status a kept event sets: working when it is not said, idle at a turn's end, and
     * `null`, leaving it as it is, for what arrives between turns.
     */
    status?: SessionStatus | null;
}

const FIRST = `I read how the transcript keeps its place. Here is what happens, step by step.

1. Every piece of a reply makes the list of rows taller.
2. The list is watched for its size, and each time it changes the view is put where it belongs.
3. At the bottom, that is the bottom again; scrolled up, it is the row the user was reading.

The part that decides it:

\`\`\`ts
export function placeFor(spot: ScrollSpot, look: Look): { spot: ScrollSpot; top: Placement } {
    const { first, scrolled, last } = look;
    const moved = !first && scrolled.top !== last;
    const at = moved ? spotOf(scrolled, look.rowAtTop(), scrolled.top < last) : spot;
    if (at.following) {
        return { spot: at, top: "bottom" };
    }
    const rowTop = look.rowTop(at.key);
    if (rowTop === null) {
        return first ? { spot: FOLLOWING, top: "bottom" } : { spot: at, top: null };
    }
    const target = rowTop + at.offset;
    return { spot: at, top: Math.abs(target - scrolled.top) >= 1 ? target : null };
}
\`\`\`

A move of the view the hook did not make is taken as the user's. That is right for a scroll, and wrong for a move the browser makes by itself, which can happen while rows above the view are measured, or when the box under the transcript grows.

Next I will look at the hook, and at how the rows are laid out.`;

const SECOND = `Here is what each kind of move comes to while a reply is written at the bottom.

| Move | Made by | Up or down | Following after it |
| --- | --- | --- | --- |
| The hook puts the view at the bottom | the hook | down | yes |
| The user scrolls up | the user | up | no |
| Rows above the view are measured | the browser | either | must stay yes |
| The box under the transcript grows | the layout | none | must stay yes |
| A fraction of a pixel is rounded away | the browser | either | must stay yes |

The rows are drawn only near the view:

\`\`\`css
.item {
    /* Rows far from view are not laid out or painted, which keeps long transcripts quick. */
    content-visibility: auto;
    contain-intrinsic-size: auto 3em;
}
\`\`\`

So a row that comes into view for the first time has a height of its own, and the list changes size without anything being added to it. At the bottom that changes nothing the user sees: the view goes to the bottom again. Scrolled up, the view keeps to its row.

And the rest of the reply, long enough to go past the bottom of any pane:

- Sending a message from the box goes back to the latest message.
- A queued message that goes in later by itself leaves the view where it is.
- The latest-message button follows again, as scrolling to the bottom by hand does.
- A view the user scrolled up stays there while the reply is written.

\`\`\`ts
const toLatest = () => {
    setAtEnd(true);
    const element = scroller.current;
    const last = element ? put(element, element.scrollHeight) : kept.current.last;
    kept.current = { spot: FOLLOWING, last };
};
\`\`\`

That is all of it. The reply ends here, and the view should be at its last line.`;

/** How many characters each piece of a reply holds, as a model's are a few words long. */
const PIECE = 14;

/** `text` written a piece at a time from step `from` to step `to`, then kept whole. */
function written(text: string, from: number, to: number): Streamed[] {
    const pieces = text.match(new RegExp(`[\\s\\S]{1,${PIECE}}`, "g")) ?? [];
    const step = (to - from) / pieces.length;
    const shown = pieces.map((piece, index): Streamed => {
        const event: AgentEvent = { type: "text_delta", text: piece };
        return { at: from + step * (index + 1), event, kept: false };
    });
    return [...shown, { at: to + 0.2, event: { type: "text", text }, kept: true }];
}

/** A tool call and its result, named after `call`, from step `at`. */
function called(
    call: string,
    at: number,
    [name, input]: [string, unknown],
    content: string,
): Streamed[] {
    const use: AgentEvent = { type: "tool_use", id: call, name, input };
    const result: AgentEvent = { type: "tool_result", tool_use_id: call, content, is_error: false };
    return [
        { at, event: use, kept: true },
        { at: at + 1, event: result, kept: true },
    ];
}

/** The whole reply, its calls named after `call`, ending its turn with `done`. */
export function mockLongReply(call: string, done: AgentEvent): Streamed[] {
    const read = "export function useScrollSpot(\n    scroller,\n    sessionId,\n    place,\n) {…}";
    const listed = Array.from({ length: 14 }, (_, line) => `ui/src/file-${line}.ts`).join("\n");
    const thought: AgentEvent = {
        type: "thinking",
        text: "The rows are drawn only near the view.",
    };
    return [
        ...written(FIRST, 1, 16),
        ...called(`${call}-1`, 17, ["Read", { file_path: "ui/src/useScrollSpot.ts" }], read),
        ...called(`${call}-2`, 18.5, ["Bash", { command: "ls ui/src" }], listed),
        { at: 20, event: thought, kept: true },
        ...written(SECOND, 21, 38),
        { at: 39, event: done, kept: true, status: "idle" },
    ];
}

const BEFORE_SLEEP = `I will start a command in the background and end this turn. When it ends, I will answer by myself, without a message from you.`;

const AFTER_SLEEP = `The command in the background has ended, so I am answering in a turn of my own.

Nothing was sent from the box for this turn: the command ending started it, as a pull request's review or another session's message can.

- At the bottom, the view should have shown the end of the last turn.
- It should follow this reply too, to its last line.
- Scrolled up, it should have stayed where it was through both.

That is all. The turn ends here, and its end line should be in view.`;

/** How many steps the command in the background takes: about five seconds at the mock's pace. */
const SLEPT = 14;

/**
 * A short reply that leaves `sleep 5` running in the background and ends its turn with `done`,
 * then, once the command ended, a turn the agent starts by itself: a thought, a reply written a
 * piece at a time and its end. The command and its call are named after `call`.
 */
export function mockWake(call: string, done: AgentEvent): Streamed[] {
    const task = `bg-${call}`;
    const output = `/private/tmp/claude-501/tasks/${task}.output`;
    const description = "Wait five seconds";
    const input = { command: "sleep 5", description, run_in_background: true };
    const report = (state: BackgroundState, summary: string | null): AgentEvent => ({
        type: "background",
        task_id: task,
        description,
        kind: "local_bash",
        state,
        summary,
        tool_use_id: call,
        output_file: output,
    });
    const content = `Command running in background with ID: ${task}. Output is being written to: ${output}`;
    const result: AgentEvent = { type: "tool_result", tool_use_id: call, content, is_error: false };
    const said: AgentEvent = { type: "text", text: "It runs on in the background." };
    const thought: AgentEvent = { type: "thinking", text: "The command ended: time to answer." };
    const ended = 7 + SLEPT;
    return [
        ...written(BEFORE_SLEEP, 1, 3),
        { at: 4, event: { type: "tool_use", id: call, name: "Bash", input }, kept: true },
        { at: 4.5, event: report("running", null), kept: true },
        { at: 5, event: result, kept: true },
        { at: 6, event: said, kept: true },
        { at: 7, event: done, kept: true, status: "idle" },
        {
            at: ended,
            event: report("completed", `Background command "${description}" completed`),
            kept: true,
            status: null,
        },
        { at: ended + 1, event: thought, kept: true },
        ...written(AFTER_SLEEP, ended + 2, ended + 12),
        { at: ended + 13, event: done, kept: true, status: "idle" },
    ];
}
