// How full the sample agent's context is, and its compactions, for looking at the context meter,
// its card and the transcript's compaction lines in a plain browser (`pnpm dev`). Reports are
// shaped as the core reads Claude Code's: a session measures against the window it compacts
// in, and Claude Code compacts near its end. On Auto that window is the one Claude Code picks
// for the model and account, which can be the model's whole window; the sample takes 400K for
// it, one such pick, and a session given a size measures against that size.

import { asksToCompact, contextUsage } from "../statusline";
import type { Streamed } from "./mockStream";
import type { AgentEvent } from "./types";

/**
 * The window the sample's agent compacts in on Auto: one window Claude Code may pick for a 1M
 * model, not the one it always does, which depends on the model and the account.
 */
const AUTO_WINDOW = 400_000;

/** What Claude Code keeps free at the end of the window for compacting into. */
const BUFFER = 33_000;

/** What every report holds before any message: the system prompt, its tools and the skills. */
const FIXED = [
    { name: "System prompt", tokens: 3338, kind: "used" },
    { name: "System tools", tokens: 3317, kind: "used" },
    { name: "MCP tools (deferred)", tokens: 129_532, kind: "deferred" },
    { name: "Skills", tokens: 9904, kind: "used" },
] as const;

/** The fixed parts in use, which the messages come on top of. */
const FIXED_USED = FIXED.filter((part) => part.kind === "used").reduce(
    (sum, part) => sum + part.tokens,
    0,
);

/** What a turn of the sample's adds to its context. */
const PER_TURN = 7629;

/**
 * A context report with `used` tokens in use, for a session compacting at `window` (`null` for
 * Auto): measured against that window, compacting near its end, with the breakdown Claude Code
 * gives.
 */
export function sampleContext(used: number, window: number | null): AgentEvent {
    const max = window ?? AUTO_WINDOW;
    return {
        type: "context_usage",
        used,
        max,
        categories: [
            ...FIXED,
            { name: "Messages", tokens: Math.max(0, used - FIXED_USED), kind: "used" },
            { name: "Autocompact buffer", tokens: BUFFER, kind: "buffer" },
            { name: "Free space", tokens: Math.max(0, max - used - BUFFER), kind: "free" },
        ],
        compact_at: max - BUFFER,
        auto_compact: true,
    };
}

/** What the session's context holds now, as its last report said; a first turn's, before any. */
function usedNow(history: AgentEvent[]): number {
    return contextUsage(history)?.used ?? FIXED_USED + 6000;
}

/**
 * The report as the core asks for it when a run's first turn starts, for a session that has
 * none yet: what fills the window before any message, and the window. `null` once one came.
 */
export function sampleContextAtStart(
    history: AgentEvent[],
    window: number | null,
): AgentEvent | null {
    const reported = history.some((event) => event.type === "context_usage");
    return reported ? null : sampleContext(usedNow(history), window);
}

/**
 * Says how full the context is as each of the turn's own requests goes out, as the core does
 * while a turn runs: for the first count of each request's answer, the context before the turn
 * and what the turn's requests have read and written since. Nothing for any other event.
 */
export function contextCounter(history: AgentEvent[]): (event: AgentEvent) => AgentEvent | null {
    const before = usedNow(history);
    let answering = false;
    return (event) => {
        if (event.type !== "turn_tokens") {
            return null;
        }
        const starts = event.phase === "response" && !answering;
        answering = event.phase === "response";
        const used = before + event.tokens.input + event.tokens.output;
        return starts ? { type: "context_now", used } : null;
    };
}

/** The report after one more ordinary turn: a little fuller than the last. */
export function sampleContextAfterTurn(history: AgentEvent[], window: number | null): AgentEvent {
    return sampleContext(usedNow(history) + PER_TURN, window);
}

/**
 * What a compaction leaves of `before`, the whole context: the summary and what it kept, about
 * a seventh, which is what the report after it says.
 */
function compactedTo(before: number): number {
    return Math.max(FIXED_USED + 4000, Math.round(before * 0.15));
}

/**
 * A compaction, as Claude Code tells it: `before` is the whole context, `after` the messages
 * alone, so its line takes the tokens after from the report that follows (`toItems`).
 */
function compacted(auto: boolean, before: number): AgentEvent {
    return { type: "compacted", auto, before, after: compactedTo(before) - FIXED_USED };
}

/** A turn's end, as the sample's turns end. */
function turnDone(result: string | null): AgentEvent {
    return { type: "turn_done", is_error: false, result, cost_usd: 0.0123, duration_ms: 2400 };
}

/** How many steps of the mock agent a compaction takes: about two seconds. */
const COMPACTING_STEPS = 6;

/** What Claude Code answers a `/compact` with nothing before it to sum up. */
const NOTHING_TO_COMPACT = "Error: No messages to compact";

/**
 * What the sample agent does with `/compact`, as Claude Code does, the message already sent:
 * with nothing to sum up (no turn before this one), it says so and ends the turn, compacting
 * nothing; else it says it is compacting for about two seconds, then that it compacted, with
 * the tokens before and its messages' after, and the turn's end, then a report much lower.
 */
export function mockCompact(history: AgentEvent[], window: number | null): Streamed[] {
    const said = history.filter((event) => event.type === "user_message");
    if (said.length <= 1 || !said.slice(0, -1).some((event) => !asksToCompact(event.text))) {
        return [
            { at: 1, event: { type: "text", text: NOTHING_TO_COMPACT }, kept: true },
            { at: 1.5, event: turnDone(NOTHING_TO_COMPACT), kept: true, status: "idle" },
        ];
    }
    const before = usedNow(history);
    const end = COMPACTING_STEPS + 1;
    return [
        { at: 1, event: { type: "compacting", running: true }, kept: false },
        { at: end, event: compacted(false, before), kept: true },
        { at: end, event: { type: "compacting", running: false }, kept: false },
        { at: end + 0.5, event: turnDone(null), kept: true, status: "idle" },
        // After the turn's end, as Claude Code's report comes: it changes no status.
        {
            at: end + 1,
            event: sampleContext(compactedTo(before), window),
            kept: true,
            status: null,
        },
    ];
}

/**
 * The turn of `fill`: the agent reads much, fills its context to where it compacts, compacts
 * by itself midway, saying the tokens before and its messages' after, and goes on to finish the
 * turn, whose report says what the context came to.
 */
export function mockFill(window: number | null): Streamed[] {
    const max = window ?? AUTO_WINDOW;
    const before = max - BUFFER + 1412;
    const read = (id: string, path: string, at: number): Streamed[] => [
        {
            at,
            event: { type: "tool_use", id, name: "Read", input: { file_path: path } },
            kept: true,
        },
        {
            at: at + 0.5,
            event: { type: "tool_result", tool_use_id: id, content: "…", is_error: false },
            kept: true,
        },
    ];
    const end = 4 + COMPACTING_STEPS;
    return [
        { at: 1, event: { type: "text", text: "Reading every module first." }, kept: true },
        ...read("fill-1", "src/engine/rules.ts", 1.5),
        ...read("fill-2", "src/engine/parse.ts", 2.5),
        { at: 3.5, event: { type: "compacting", running: true }, kept: false },
        { at: end, event: compacted(true, before), kept: true },
        { at: end, event: { type: "compacting", running: false }, kept: false },
        {
            at: end + 1,
            event: { type: "text", text: "Carried on from the summary: every module is read." },
            kept: true,
        },
        { at: end + 2, event: turnDone(null), kept: true, status: "idle" },
        // After the turn's end, as Claude Code's report comes: it changes no status.
        {
            at: end + 2.5,
            event: sampleContext(compactedTo(before) + PER_TURN, window),
            kept: true,
            status: null,
        },
    ];
}

/**
 * A session near its compaction (88% of the sample's 400K on Auto), whose context the agent
 * compacted by itself once already, as a long one's is: the line of that compaction earlier in
 * its history, its tokens after from the report at that turn's end.
 */
export function nearlyFullEvents(init: AgentEvent): AgentEvent[] {
    const read = (id: string, path: string): AgentEvent[] => [
        { type: "tool_use", id, name: "Read", input: { file_path: path } },
        { type: "tool_result", tool_use_id: id, content: "…", is_error: false },
    ];
    return [
        { type: "user_message", text: "Build the rule parser from the plan." },
        init,
        ...read("p1", "crates/engine/src/parse/mod.rs"),
        ...read("p2", "crates/engine/src/parse/rule_file.rs"),
        { type: "compacted", auto: true, before: 368_412, after: 41_230 - FIXED_USED },
        {
            type: "text",
            text: "The parser reads a rule file into a tree, each part with its place.",
        },
        turnDone(null),
        sampleContext(41_230, null),
        { type: "user_message", text: "Now report every error with its line and column." },
        init,
        ...read("p3", "crates/engine/src/parse/span.rs"),
        ...read("p4", "crates/engine/tests/parse.rs"),
        { type: "text", text: "Every error now says its line and column, and the tests pass." },
        turnDone(null),
        sampleContext(352_000, null),
    ];
}
