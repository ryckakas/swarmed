import type {
    AgentEvent,
    FileChange,
    ModelList,
    Session,
    SessionStatus,
    SlashCommand,
    StatusItem,
    Task,
    Tokens,
} from "./api/types";
import { modelName } from "./models";
import { formatDuration, timeWorked } from "./turns";
import { capitalized, type Words } from "./wording";

// The built-in pieces of the status line under the message box. Pure, so it can be tested.

export const STATUS_ITEM_LABELS: Record<StatusItem, string> = {
    branch: "Branch",
    changes: "Changes",
    model: "Model",
    context: "Context window",
    cost: "Cost",
    agent: "Agent",
    worktree: "Worktree",
    duration: "Time worked",
    tokens: "Tokens",
};

/** The pieces the style has words of its own for. */
const STYLED_NAMES: Partial<Record<StatusItem, (words: Words) => string>> = {
    branch: (words) => capitalized(words.terms.branch),
    changes: (words) => words.changes,
    model: (words) => capitalized(words.terms.model),
    agent: (words) => capitalized(words.terms.agent),
    worktree: (words) => capitalized(words.terms.worktree),
    duration: (words) => words.timeWorked,
};

/** What a piece is called in the style's words, where the style has its own. */
export function statusItemName(item: StatusItem, words: Words): string {
    return STYLED_NAMES[item]?.(words) ?? STATUS_ITEM_LABELS[item];
}

/** Every built-in piece, in the order they are offered. */
export const STATUS_ITEMS = Object.keys(STATUS_ITEM_LABELS) as StatusItem[];

/** What the status line is drawn from. `changes` is `null` until they have been read. */
export interface StatusSource {
    session: Session;
    task: Task;
    events: AgentEvent[];
    changes: FileChange[] | null;
    /** How long the turn that is running has run so far, in milliseconds, if that is known. */
    running?: number | null;
    /** What the turn that is running has used so far, if the agent says. */
    runningTokens?: Tokens | null;
    /** What the agent's default effort last came to, for before this session's agent says. */
    usualEffort?: string | null;
    /**
     * The models the session's agent offers on its account, to name its model by
     * (`modelName`); without them, or for one they do not hold, the model is shown as it is.
     */
    models?: ModelList;
}

/** How a run of text in the status line is coloured: by what it says, not by its piece. */
export type StatusTone = "plain" | "added" | "removed" | "quiet";

export interface StatusPart {
    item: StatusItem;
    /** The piece as one string. */
    text: string;
    /** The same text in runs, where parts of it have a colour of their own. */
    runs: [text: string, tone: StatusTone][];
}

/** What the agent last said it actually runs with, if it has said. */
function applied(events: AgentEvent[]) {
    const latest = events.findLast((event) => event.type === "applied");
    return latest?.type === "applied" ? latest : null;
}

/** The effort the agent last said it runs with, if it has said. */
export function appliedEffort(events: AgentEvent[] | undefined): string | null {
    return applied(events ?? [])?.effort ?? null;
}

/**
 * The model the agent last said it runs on, else the one the session was set to, by the name
 * its agent gives it: a full id it reports is named through the alias that stands for it.
 */
function model({ session, events, models }: StatusSource): string | null {
    const init = events.findLast((event) => event.type === "init");
    const reported = applied(events)?.model ?? (init?.type === "init" ? init.model : null);
    const value = reported || session.model;
    return value && models ? modelName(models, value) : value;
}

/**
 * The model, then the effort it thinks with: `Opus 5.5 | high`. The effort is the one chosen for
 * the session, else the one the agent reports its default comes to, else what that default
 * came to the last time. An agent that says nothing of effort shows its model alone, and a
 * session whose model is not known yet its effort alone.
 */
function modelRuns(source: StatusSource): StatusPart["runs"] | null {
    const name = model(source);
    const effort = source.session.effort ?? applied(source.events)?.effort ?? source.usualEffort;
    if (!(name && effort)) {
        return plain(name || effort || null);
    }
    return [
        [name, "plain"],
        [" | ", "quiet"],
        [effort, "plain"],
    ];
}

export type ContextUsage = Extract<AgentEvent, { type: "context_usage" }>;

/** The part of a breakdown that came since the agent last gave it, while its turn runs. */
export const SINCE_BREAKDOWN = "Since the last breakdown";

/**
 * How full the context window is: as the agent last reported it, or, while a Claude Code turn
 * runs, as its latest request went out (`context_now`), counted since. The window's size, where
 * it compacts and the breakdown stay the report's; what came since is a part of its own, taken
 * from the free space, so the parts still fill the window. `null` before any report: a count
 * alone has no window to measure against.
 */
export function contextUsage(events: AgentEvent[]): ContextUsage | null {
    let now: number | null = null;
    for (let at = events.length - 1; at >= 0; at--) {
        const event = events[at];
        if (event?.type === "context_now") {
            now ??= event.used;
        } else if (event?.type === "context_usage") {
            return now === null ? event : countedSince(event, now);
        }
    }
    return null;
}

/** `report` with `used` in use: what came since as a part of its own, out of the free space. */
function countedSince(report: ContextUsage, used: number): ContextUsage {
    const since = used - report.used;
    if (since <= 0 || report.categories.length === 0) {
        return { ...report, used };
    }
    const parts = report.categories.map((part) =>
        part.kind === "free" ? { ...part, tokens: Math.max(0, part.tokens - since) } : part,
    );
    const came = { name: SINCE_BREAKDOWN, tokens: since, kind: "used" };
    return { ...report, used, categories: [...parts, came] };
}

/** A token count as people say it: 937, 29.6k, 1M. */
export function formatTokens(tokens: number): string {
    const short = (value: number, unit: string) =>
        `${value >= 100 ? Math.round(value) : Number(value.toFixed(1))}${unit}`;
    if (tokens >= 1_000_000) {
        return short(tokens / 1_000_000, "M");
    }
    return tokens >= 1000 ? short(tokens / 1000, "k") : String(tokens);
}

/** How much of the window is in use, as a whole percentage. */
export function contextPercent(usage: ContextUsage): number {
    return usage.max > 0 ? Math.round((usage.used / usage.max) * 100) : 0;
}

/** From this share on the window is close to full and the badge says so by its colour. */
export const CONTEXT_NEARLY_FULL = 80;

/** How a share of the context window is coloured: `full` from `CONTEXT_NEARLY_FULL` on. */
export type ContextTone = "calm" | "full";

/** Whether a share of the context window is close to full, which the meter and badge colour. */
export function contextTone(percent: number): ContextTone {
    return percent >= CONTEXT_NEARLY_FULL ? "full" : "calm";
}

function context({ events }: StatusSource): StatusPart["runs"] | null {
    const usage = contextUsage(events);
    if (usage === null) {
        return null;
    }
    const percent = contextPercent(usage);
    const tone: StatusTone = contextTone(percent) === "full" ? "removed" : "plain";
    return [
        [`${percent}%`, tone],
        [` of ${formatTokens(usage.max)}`, "plain"],
    ];
}

/**
 * The sizes a Claude Code session can compact at, offered in its context card: Auto (`null`),
 * the window Claude Code picks for the model and account, which can be the model's whole
 * window, then three fixed ones. Claude Code holds a size to the model's own window, so 1M on a
 * 200K model compacts as 200K does. Each label stays as it is: where the session compacts is
 * the card's "Compacts near" line (`compactsSaid`).
 */
export const COMPACT_WINDOWS: { tokens: number | null; label: string }[] = [
    { tokens: null, label: "Auto" },
    { tokens: 200_000, label: "200K" },
    { tokens: 400_000, label: "400K" },
    { tokens: 1_000_000, label: "1M" },
];

/**
 * Where the context is compacted, as the agent last said: near a count while it compacts by
 * itself, or that it does not. `null` where the agent says neither, as agents other than
 * Claude Code do.
 */
export function compactsSaid(usage: ContextUsage): string | null {
    if (usage.auto_compact === false) {
        return "Auto-compact is off";
    }
    return usage.compact_at === undefined
        ? null
        : `Compacts near ${formatTokens(usage.compact_at)}`;
}

/** The message that compacts a conversation, with what to keep where that has words. */
export function compactText(keep: string): string {
    const kept = keep.trim();
    return kept === "" ? "/compact" : `/compact ${kept}`;
}

/** Whether a message asks the agent to compact its conversation (`compactText`). */
export function asksToCompact(text: string): boolean {
    return /^\/compact(?:\s|$)/.test(text.trimStart());
}

/** Whether an agent's commands let a session be compacted: it lists `compact`, sent on as text. */
export function offersCompact(commands: SlashCommand[]): boolean {
    return commands.some((command) => command.name === "compact" && command.kind === "prompt");
}

/**
 * Whether the session's agent is compacting its conversation now: it works, and since the
 * last compaction or turn's end either the agent said it began compacting, and has not said
 * it is done, or the user asked for it (`/compact`). The agent's word on it is published only,
 * so a history read again has only the message to tell by.
 */
export function compacting(events: AgentEvent[], status: SessionStatus): boolean {
    if (status !== "working") {
        return false;
    }
    for (let at = events.length - 1; at >= 0; at--) {
        const event = events[at];
        if (event === undefined || event.type === "compacted" || event.type === "turn_done") {
            return false;
        }
        if (event.type === "compacting") {
            return event.running;
        }
        if (event.type === "user_message") {
            return asksToCompact(event.text);
        }
    }
    return false;
}

/**
 * The parts of the window worth a line each: what is in use, largest first, then what is set
 * aside, then what is free. Parts that are listed but not loaded come last.
 */
export function contextBreakdown(usage: ContextUsage): ContextUsage["categories"] {
    const order = ["used", "buffer", "free", "deferred"];
    const rank = (kind: string) => (order.includes(kind) ? order.indexOf(kind) : 0);
    return usage.categories
        .filter((category) => category.tokens > 0)
        .toSorted((a, b) => rank(a.kind) - rank(b.kind) || b.tokens - a.tokens);
}

/** What the session has cost since its agent last started, as the agent last reported it. */
function cost({ events }: StatusSource): string | null {
    const done = events.findLast((event) => event.type === "turn_done" && event.cost_usd !== null);
    const amount = done?.type === "turn_done" ? done.cost_usd : null;
    return amount === null ? null : `$${amount.toFixed(2)}`;
}

/** The task's changes in runs: the file count, then what was added and what was removed. */
function changeRuns({ changes }: StatusSource): StatusPart["runs"] | null {
    if (changes === null) {
        return null;
    }
    const sum = (pick: (change: FileChange) => number | null) =>
        changes.reduce((total, change) => total + (pick(change) ?? 0), 0);
    const files = changes.length === 1 ? "1 file" : `${changes.length} files`;
    return [
        [`${files} `, "plain"],
        [`+${sum((c) => c.added)}`, "added"],
        [" ", "plain"],
        [`−${sum((c) => c.removed)}`, "removed"],
    ];
}

/** How long the agent has worked in this session: its turns added up, the running one too. */
function worked({ events, running }: StatusSource): string | null {
    const total = timeWorked(events) + (running ?? 0);
    return total > 0 ? formatDuration(total) : null;
}

/**
 * The tokens the session's agent has used: the turns that said, added up, and the one under
 * way. `null` when nothing said any.
 */
export function tokensUsed(events: AgentEvent[], running: Tokens | null): Tokens | null {
    let used = running;
    for (const event of events) {
        if (event.type === "turn_done" && event.tokens !== undefined) {
            used = {
                input: (used?.input ?? 0) + event.tokens.input,
                output: (used?.output ?? 0) + event.tokens.output,
            };
        }
    }
    return used;
}

function tokens({ events, runningTokens }: StatusSource): string | null {
    const used = tokensUsed(events, runningTokens ?? null);
    return used === null ? null : `${formatTokens(used.input + used.output)} tokens`;
}

const plain = (text: string | null): StatusPart["runs"] | null =>
    text === null || text === "" ? null : [[text, "plain"]];

const RUNS: Record<StatusItem, (source: StatusSource) => StatusPart["runs"] | null> = {
    branch: ({ task }) => plain(task.branch),
    changes: changeRuns,
    model: modelRuns,
    context,
    cost: (source) => plain(cost(source)),
    agent: ({ session }) => plain(session.agent),
    worktree: ({ task }) => plain(task.worktree_path),
    duration: (source) => plain(worked(source)),
    tokens: (source) => plain(tokens(source)),
};

/** The chosen pieces that have something to show, in the order chosen. */
export function statusParts(items: StatusItem[], source: StatusSource): StatusPart[] {
    return items.flatMap((item) => {
        const runs = RUNS[item]?.(source) ?? null;
        const text = runs?.map(([run]) => run).join("") ?? "";
        return runs === null ? [] : [{ item, text, runs }];
    });
}

/** `items` with `item` moved one place earlier (`by` -1) or later (`by` 1), if there is room. */
export function movedItem(items: StatusItem[], item: StatusItem, by: -1 | 1): StatusItem[] {
    const from = items.indexOf(item);
    const to = from + by;
    if (from === -1 || to < 0 || to >= items.length) {
        return items;
    }
    const moved = [...items];
    [moved[from], moved[to]] = [moved[to] as StatusItem, moved[from] as StatusItem];
    return moved;
}

/** `items` with `item` switched on, at the end, or off. */
export function withItem(items: StatusItem[], item: StatusItem, on: boolean): StatusItem[] {
    const rest = items.filter((existing) => existing !== item);
    return on ? [...rest, item] : rest;
}
