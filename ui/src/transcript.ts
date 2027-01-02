import type {
    AgentEvent,
    AppCsp,
    PullChange,
    PullFix,
    Scheduled,
    ScreenSection,
    SiteAnswer,
    Tokens,
    ToolCalls,
    Watched,
} from "./api/types";
import type { Architect } from "./deciding";
import type { ListedElement } from "./elements";
import { type GitHubMentioned, splitMentioned } from "./githubMentions";
import { htmlOf, isShowHtmlTool, shownHtml, viewIdOf } from "./htmlview";
import { type SentContext, splitAppContexts } from "./mcpApps";
import type { Mentioned } from "./mentions";
import type { Regrouped } from "./parents";
import { QUESTION_TOOL, type Question, questionsOf } from "./questions";
import { type RateLimit, refusalNotice } from "./rateLimit";
import { splitReasoning } from "./reasoning";
import type { RoleChange } from "./roles";
import { formatTokens } from "./statusline";
import type { SwitchedFromItem, SwitchedItem, SwitchFailedItem } from "./switching";
import { type Words, wordsFor } from "./wording";

// Turns a session's raw events into what the transcript shows. Pure, so it can be tested.

export type Item =
    /**
     * What the user wrote, and the files, sessions, pull requests and issues they pointed the
     * agent at with it; `remote` for what they typed on claude.ai or in the Claude app, which
     * reached the session from there, and `outside` for what they typed outside Swarmed, in a
     * conversation the session took in since.
     */
    | {
          kind: "user";
          key: number;
          text: string;
          files: string[];
          /** The sessions listed under the message, which its tokens name. */
          sessions: Mentioned[];
          /** The pull requests and issues listed under the message, which its tokens name. */
          github: GitHubMentioned[];
          /** The elements picked in the task's browser listed under the message. */
          elements: ListedElement[];
          remote: boolean;
          /** Typed outside Swarmed, before the conversation was taken in; absent if not. */
          outside?: true;
          /** Whether Swarmed sent it by itself, as the usage limit that stopped the session reset. */
          atReset: boolean;
          /**
           * Sent by itself, with `atReset`, to carry on on another account the work a usage limit
           * stopped in another session, rather than at a reset. Absent if not.
           */
          switched?: true;
          /** Whether Swarmed sent it because the user chose Go on after the agent stopped with an error. */
          afterError?: true;
          /** The schedule that sent it, when it was due, and whether it went late; absent if typed. */
          scheduled?: Scheduled;
          /** What a watch saw that sent it, its title GitHub's: plain text only; absent if typed. */
          watched?: Watched;
          /**
           * What of a pull request's news Swarmed sent by itself, in counts; `text` is then
           * Swarmed's own line, and GitHub's text went to the agent alone. Absent if typed.
           */
          pullFix?: PullFix;
          /** What apps shown in the conversation left for the agent with it. */
          contexts?: SentContext[];
      }
    /** A message another of the user's sessions left for this one. */
    | { kind: "peer"; key: number; from: number; title: string; text: string }
    /**
     * Something the agent said. `streaming` while its end has not arrived yet. `thinking` is
     * the reasoning a model wrote ahead of it in tags of its own, taken out (`splitReasoning`).
     */
    | { kind: "text"; key: number; text: string; streaming: boolean; thinking?: string }
    | ThoughtItem
    | ToolItem
    /**
     * Tool calls that followed each other, folded into one line (`shownTools`), with what the
     * agent thought between them: `steps` holds both, in order.
     */
    | {
          kind: "tools";
          key: number;
          calls: [ToolItem, ...ToolItem[]];
          steps: (ToolItem | ThoughtItem)[];
      }
    /** A request nobody has decided yet. It leaves the transcript once it is. */
    | {
          kind: "permission";
          key: number;
          requestId: string;
          toolName: string;
          input: unknown;
          description: string | null;
          /** The architect it was put to; `null` for none. */
          architect: Architect | null;
      }
    /**
     * A request the user refused, or that an architect decided in their place (`by`, its
     * session), so that what it allowed can be looked back on. One the user allowed shows only
     * as the tool call it let through.
     */
    | {
          kind: "decided";
          key: number;
          toolName: string;
          input: unknown;
          allowed: boolean;
          by: number | null;
      }
    /**
     * A change to Swarmed's configuration the agent proposed; `accepted` once it is answered.
     * `secret` names the variable whose value the user types, for a repository's secret.
     */
    | {
          kind: "proposal";
          key: number;
          requestId: string;
          title: string;
          detail: string;
          secret: string | null;
          accepted: boolean | null;
      }
    | SiteItem
    /** One of the agent's own screens, such as `/usage`, which the user asked to see. */
    | {
          kind: "screen";
          key: number;
          command: string;
          title: string;
          note: string;
          sections: ScreenSection[];
      }
    /**
     * What a command such as `/model` asks the user. It stays where it was asked: `said` is
     * what came of it once it is answered, and `null` while it waits.
     */
    | {
          kind: "asked";
          key: number;
          requestId: string;
          command: string;
          questions: Question[];
          said: string | null;
      }
    /** A command the agent could only show on a screen in its own terminal. */
    | { kind: "terminal-only"; key: number; command: string }
    /**
     * Remote Control was turned on, with where the session is on claude.ai, or off, or it
     * failed. Reconnecting and waiting for the agent are shown in the header alone.
     */
    | {
          kind: "remote";
          key: number;
          state: "on" | "off" | "failed";
          url: string | null;
          detail: string | null;
      }
    /** The task's worktree moved to another branch: during the turn, or since the last one. */
    | { kind: "moved"; key: number; from: string | null; to: string | null; betweenTurns: boolean }
    /** Whom a session works for changed: this one, or one that works or worked for it. */
    | ({ kind: "regrouped"; key: number } & Regrouped)
    /** The session's role changed: its rules apply from here on. */
    | ({ kind: "role"; key: number } & RoleChange)
    /** Something changed on the task's pull request: checks, a review, a comment, a merge. */
    | { kind: "pull"; key: number; number: number; url: string; change: PullChange }
    | ViewItem
    /**
     * Where the agent updated a view it showed earlier under `id`: `of` is that view's key, or
     * `null` if this conversation has no view under that id. `title` is the view's heading.
     */
    | { kind: "view_updated"; key: number; id: string; title: string | null; of: number | null }
    | AppItem
    /**
     * The last image the agent's tools returned in a turn, again at the end of what it said
     * then, so that a run of folded calls still shows it. Keyed by the result it came in.
     */
    | { kind: "last-image"; key: number; path: string }
    /** What happened in the terminal, as the agent was told with the message before it. */
    | { kind: "terminal"; key: number; text: string }
    | { kind: "session"; key: number; model: string; login: string; mcp: string; skills: number }
    | {
          kind: "turn";
          key: number;
          isError: boolean;
          costUsd: number | null;
          /** How long the turn took, if it was measured. */
          durationMs: number | null;
          /** The tokens the session's own agent used in it, if the agent said. */
          tokens: Tokens | null;
      }
    /** Something went wrong; `exited` where the agent stopped with an error, which Go on carries on from. */
    | { kind: "notice"; key: number; tone: "error" | "warning"; text: string; exited?: true }
    /**
     * A usage limit refused the turn, which stopped there: what it says, and when every limit
     * that refused it resets, in seconds since 1970, if said.
     */
    | LimitItem
    /** Where the copy of an earlier conversation ends and the fork's own begins. */
    | { kind: "forked"; key: number; from: number }
    | SwitchedItem
    | SwitchedFromItem
    | SwitchFailedItem
    /**
     * Where what was said outside Swarmed ends, in a conversation the session took in, and the
     * session's own begins: `agent` held it, by its id; `from` is the folder it ran in where the
     * session carries on a copy of it, `null` where it was moved.
     */
    | { kind: "taken-in"; key: number; agent: string; from: string | null }
    | CompactedItem
    | RewoundItem;

/**
 * A site a navigation of the agent's in the task's browser waits on, which only the user can
 * allow: its host, and its address with scheme, host and path alone; `local` when the host is on
 * the local network. It stays where it was asked, and `answer` says what came of it once it is
 * answered, by the user or without them; `null` while it is open.
 */
export interface SiteItem {
    kind: "site";
    key: number;
    requestId: string;
    host: string;
    url: string;
    tab: string;
    local: boolean;
    answer: SiteAnswer | null;
}

/**
 * Where the conversation was compacted: by the agent as its context filled up (`auto`), or as
 * asked; with the tokens it held before and after, where known. `after` is the first context
 * report after it (`compactedTo`), the whole context as `before` is; the agent's own figure, of
 * its messages alone, only where no report came.
 */
export interface CompactedItem {
    kind: "compacted";
    key: number;
    auto: boolean;
    before: number | null;
    after: number | null;
}

/**
 * Where the session was taken back to before one of its messages, with what that dropped
 * folded under it: still stored, no longer in the conversation.
 */
export interface RewoundItem {
    kind: "rewound";
    key: number;
    /** The message it was taken back to before, by its number in the session. */
    to: number;
    /** That message as sent, which names it on the line. */
    message: string;
    /** Whether the files went back too. */
    files: boolean;
    /** Whether those files were put back since. */
    putBack: boolean;
    /** Commits made since the message, which stayed on the branch, if that is known. */
    commitsSince: number | null;
    /** What it dropped, as the transcript showed it. */
    dropped: Item[];
}

/**
 * HTML the agent showed the user through Swarmed's tool. One shown under an `id` is updated in
 * place by what the agent shows under it later, so it keeps its key, its frame and what the user
 * did in it: new HTML replaces `html`, data alone is handed to the view's script.
 */
export interface ViewItem {
    kind: "view";
    key: number;
    html: string;
    /** The name the agent showed it under; `null` for a view that cannot be updated. */
    id: string | null;
    /** Its heading, if the agent gave one. */
    title: string | null;
    /** The data the agent last sent it; `null` for none. */
    data: unknown;
    /** The key of the event that last set `data`. */
    dataKey: number | null;
}

/**
 * The app an MCP server attached to a call, under that call: what it is kept in, what its
 * server declared, and what the call was given and returned, which the app is told.
 */
export interface AppItem {
    kind: "app";
    key: number;
    /** The call it belongs to. */
    toolUseId: string;
    server: string;
    tool: string;
    /** The file its HTML is kept in; `null` when it was not kept, which `note` says why. */
    document: string | null;
    note: string | null;
    csp: AppCsp;
    /** The devices and the like it asked for, which it is not given. */
    permissions: string[];
    /** The tools of its own server it may call. */
    callable: string[];
    /** What the call was given. */
    input: unknown;
    /** What came of it, as an app is handed it (MCP's `CallToolResult`). */
    result: unknown;
}

/** The line a turn a usage limit refused keeps where it stopped. */
export interface LimitItem {
    kind: "limit";
    key: number;
    text: string;
    resetsAt: number | null;
}

export interface ToolResult {
    content: string;
    isError: boolean;
    /** The images it returned that were kept, as files of the session's own, in order. */
    images: string[];
}

/** What the model thought, where the agent passed it on: shown folded. */
export interface ThoughtItem {
    kind: "thinking";
    key: number;
    text: string;
}

/** One tool call, as the transcript holds it. */
export type ToolItem = {
    kind: "tool";
    key: number;
    /** The agent's id for the call. */
    id: string;
    name: string;
    input: unknown;
    result: ToolResult | null;
    /** Whether the work it waited on was moved to the background, where it goes on. */
    moved: boolean;
};

/** The line that opens the list of attached files in a message, as the core writes it. */
const ATTACHED_FILES = "Attached files:";

/** A message with the files attached to it listed underneath, as the agent is sent it. */
export function withFiles(text: string, files: string[]): string {
    const list = [ATTACHED_FILES, ...files.map((file) => `- ${file}`)].join("\n");
    if (files.length === 0) {
        return text.trim();
    }
    return text.trim() === "" ? list : `${text.trim()}\n\n${list}`;
}

/** A message taken apart again: what the user wrote, and the files listed under it. */
export function splitFiles(message: string): { text: string; files: string[] } {
    const lines = message.split("\n");
    const at = lines.lastIndexOf(ATTACHED_FILES);
    const listed = at === -1 ? [] : lines.slice(at + 1);
    // Only a list that runs to the end of the message, and is nothing but files, is one.
    const isList = listed.length > 0 && listed.every((line) => line.startsWith("- "));
    if (!isList || (at > 0 && lines[at - 1] !== "")) {
        return { text: message, files: [] };
    }
    const text = lines.slice(0, Math.max(at - 1, 0)).join("\n");
    return { text, files: listed.map((line) => line.slice(2)) };
}

/**
 * A message the user sent, taken apart: what they wrote, the sessions listed under it, the pull
 * requests and issues after those, then the elements picked in the task's browser, and the
 * files listed last.
 */
export function splitSent(message: string): {
    text: string;
    files: string[];
    sessions: Mentioned[];
    github: GitHubMentioned[];
    elements: ListedElement[];
} {
    const { text, files } = splitFiles(message);
    return { ...splitMentioned(text), files };
}

/** The last part of a path: the name a file is known by. */
export function fileName(path: string): string {
    return path.replace(/\/+$/, "").split("/").pop() || path;
}

/** How the core marks a message one session left for another. */
const FROM_SESSION =
    /^Message from session (\d+) \("([^"]*)"\), another agent session of the same user:\n\n([\s\S]*)$/;

/** Whether a message was left by another session, rather than typed by the user. */
export function isFromSession(text: string): boolean {
    return FROM_SESSION.test(text);
}

/** How a message reached the session, besides being typed in the window. */
interface MessageFrom {
    remote: boolean;
    outside?: true;
    atReset: boolean;
    afterError?: true;
    scheduled?: Scheduled;
    watched?: Watched;
    pullFix?: PullFix;
}

/** A message as the transcript shows it: the user's own, or one another session left. */
function messageItem(text: string, key: number, from: MessageFrom): Item {
    const left = FROM_SESSION.exec(text);
    if (!left) {
        const sent = splitSent(text);
        const { text: typed, contexts } = splitAppContexts(sent.text);
        const apps = contexts.length > 0 ? { contexts } : {};
        return { kind: "user", key, ...sent, text: typed, ...apps, ...from };
    }
    return { kind: "peer", key, from: Number(left[1]), title: left[2] ?? "", text: left[3] ?? "" };
}

/** The tool an agent in plan mode asks to use when its plan is ready. Allowing it approves the plan. */
export const PLAN_TOOL = "ExitPlanMode";

/** The plan an agent presents with [`PLAN_TOOL`], as Markdown; empty if it gave none or only blanks. */
export function planOf(input: unknown): string {
    const plan =
        typeof input === "object" && input !== null ? (input as { plan?: unknown }).plan : "";
    return typeof plan === "string" && plan.trim() !== "" ? plan : "";
}

/** How long a tool call's arguments may be when shown on one line. */
const SUMMARY_CHARS = 120;
// Agents name the same thing differently: a file is `file_path` to one and `path` to another.
const TELLING_ARGUMENTS = ["command", "file_path", "path", "pattern", "url", "query", "cwd"];

/** The one argument that says what a tool call does, or the arguments as compact JSON. */
export function summarize(input: unknown): string {
    const record = typeof input === "object" && input !== null ? input : {};
    const named = TELLING_ARGUMENTS.map((key) => (record as Record<string, unknown>)[key]).find(
        (value) => typeof value === "string",
    );
    const text = typeof named === "string" ? named : JSON.stringify(input);
    return text.length <= SUMMARY_CHARS ? text : `${text.slice(0, SUMMARY_CHARS - 1)}…`;
}

/** An approval needs the full action details, including arguments a tool row can shorten. */
export function permissionDetails(input: unknown): string | null {
    if (typeof input === "string") {
        return input.trim() ? input : null;
    }
    if (input === null || (typeof input === "object" && Object.keys(input).length === 0)) {
        return null;
    }
    return JSON.stringify(input, null, 2) ?? null;
}

/**
 * Events after which no earlier permission request can still be open. A history written before
 * answers were recorded has only these to go by.
 */
const CLOSES_REQUESTS = new Set<AgentEvent["type"]>(["user_message", "turn_done", "exited"]);

/** Something the agent said, with the reasoning a model wrote ahead of it taken out. */
function textItem(text: string, key: number, streaming: boolean): Item {
    const { thinking, reply } = splitReasoning(text, streaming);
    const item = { kind: "text" as const, key, text: reply, streaming };
    return thinking === null ? item : { ...item, thinking };
}

function single(event: AgentEvent, key: number, words: Words): Item | null {
    switch (event.type) {
        case "user_message":
            return messageItem(event.text, key, {
                remote: event.remote === true,
                ...(event.outside === true ? { outside: true as const } : {}),
                atReset: event.at_reset === true,
                ...(event.after_error === true ? { afterError: true as const } : {}),
                ...(event.scheduled === undefined ? {} : { scheduled: event.scheduled }),
                ...(event.watched === undefined ? {} : { watched: event.watched }),
                ...(event.pull_fix === undefined ? {} : { pullFix: event.pull_fix }),
            });
        case "text":
            return textItem(event.text, key, false);
        // A reply still being written reads like a finished one, and becomes one in place.
        case "text_delta":
            return textItem(event.text, key, true);
        case "thinking":
            return { kind: "thinking", key, text: event.text };
        case "terminal_shared":
            return { kind: "terminal", key, text: event.text };
        case "terminal_only":
            return { kind: "terminal-only", key, command: event.command };
        case "worktree_moved": {
            const { from, to, between_turns } = event;
            return { kind: "moved", key, from, to, betweenTurns: between_turns };
        }
        case "parent_changed": {
            const { child, parent, previous } = event;
            return { kind: "regrouped", key, child, parent, previous };
        }
        case "role_changed":
            return { kind: "role", key, role: event.role, previous: event.previous };
        case "pull_changed":
            return {
                kind: "pull",
                key,
                number: event.number,
                url: event.url,
                change: event.change,
            };
        case "forked":
            return { kind: "forked", key, from: event.from };
        case "account_switched":
            return { kind: "switched", key, to: event.to, account: event.account };
        case "switched_from":
            return { kind: "switched-from", key, from: event.from, account: event.account };
        case "switch_failed":
            return { kind: "switch-failed", key, to: event.to, account: event.account };
        case "taken_in":
            return { kind: "taken-in", key, agent: event.agent, from: event.from ?? null };
        case "screen": {
            const { command, title, note, sections } = event;
            return { kind: "screen", key, command, title, note, sections };
        }
        case "init":
            return sessionItem(event, key, words);
        case "turn_done":
            return {
                kind: "turn",
                key,
                isError: event.is_error,
                costUsd: event.cost_usd,
                durationMs: event.duration_ms ?? null,
                tokens: event.tokens ?? null,
            };
        case "exited":
            return exitNotice(event, key);
        default:
            return null;
    }
}

function sessionItem(
    event: Extract<AgentEvent, { type: "init" }>,
    key: number,
    words: Words,
): Item {
    const count = (status: string) =>
        event.mcp_servers.filter((server) => server.status === status).length;
    // Claude Code says which servers connected. Other agents are only known to have been given them.
    const passed = count("passed");
    const mcp =
        passed > 0
            ? `${passed} ${words.terms.mcpServers} passed to the ${words.terms.agent}`
            : `${count("connected")} of ${event.mcp_servers.length} ${words.terms.mcpServers} connected`;
    return {
        kind: "session",
        key,
        model: event.model,
        login: event.api_key_source === "none" ? "subscription" : event.api_key_source,
        mcp,
        skills: event.skills,
    };
}

type Exited = Extract<AgentEvent, { type: "exited" }>;

function exitNotice(event: Exited, key: number) {
    const how = exitSaid(event);
    if (how === null) {
        return null;
    }
    const detail = event.stderr.trim();
    const text = detail ? `${how}\n${detail}` : how;
    return { kind: "notice", key, tone: "error", text, exited: true } satisfies Item;
}

/**
 * How an agent stopped that stopped with an error, `null` for an ordinary end. The command line
 * says a signal in the same words (`ended_by` in `crates/cli/src/session.rs`).
 */
function exitSaid({ code, signal }: Exited): string | null {
    switch (signal) {
        case undefined:
            return code === null || code === 0 ? null : `The agent stopped with exit code ${code}.`;
        // SIGKILL.
        case 9:
            return `${FROM_OUTSIDE}\nThe system can do this when memory runs low, and so can another program.`;
        // SIGTERM.
        case 15:
            return FROM_OUTSIDE;
        // Any other can be the agent's own crash, which nothing outside brought about.
        default:
            return `The agent was ended by signal ${signal}, not by Swarmed.`;
    }
}

const FROM_OUTSIDE = "The agent was ended from outside, not by Swarmed.";

type Permission = Extract<Item, { kind: "permission" }>;

/** What a view shows: its HTML, its heading and the data last sent to it. */
type ViewShown = Pick<ViewItem, "html" | "title" | "data" | "dataKey">;

/**
 * A view shown under an id, with what it showed after each event that showed or updated it, by
 * the event's key, in order: a rewind takes it back to what it showed before.
 */
interface KeptView {
    item: ViewItem;
    states: { key: number; shown: ViewShown }[];
}

/** What is being built up while walking through a session's events. */
interface Draft {
    items: Item[];
    tools: Map<string, ToolItem>;
    /** The permission requests still waiting for a decision, by request id. */
    open: Map<string, Permission>;
    /** Requests that were decided or abandoned; they are left out of the result. */
    settled: Set<Item>;
    /** The proposed changes to the configuration, by request id. */
    proposals: Map<string, Extract<Item, { kind: "proposal" }>>;
    /** What commands asked the user, by request id. */
    asked: Map<string, Extract<Item, { kind: "asked" }>>;
    /** The sites asked about, by request id. */
    sites: Map<string, SiteItem>;
    /** The line that says a usage limit refused the turn under way, so that it is said once. */
    refused: LimitItem | null;
    /** Whether the session carries on another's work since its line said so, with no message since. */
    switchedIn: boolean;
    /** Where Remote Control was last shown to be on, so that it is said once until it ends. */
    remoteAt: string | null;
    /** The messages sent so far, by number: where each is, and what it said. */
    messages: { key: number; text: string }[];
    /** The rewinds so far, which a putting back of files marks. */
    rewinds: RewoundItem[];
    /** The last image a call returned in the turn under way, with the key of its result. */
    lastImage: { key: number; path: string } | null;
    /** The views shown under an id, which what the agent shows under it later updates. */
    views: Map<string, KeptView>;
    /** The style's words, for what the items say of their own. */
    words: Words;
    /** Whether a turn is under way: a message was sent and its turn has not ended. */
    turnOpen: boolean;
    /**
     * The latest compaction while its tokens after are still to be read from a context report:
     * how many turn ends may still come before one does (`addCompacted`), and the agent's own
     * figure, which stands if none does.
     */
    compactedLast: { item: CompactedItem; endsLeft: number; said: number | null } | null;
}

/**
 * The transcript items for a session's events, in order. Tool results join their calls. Of
 * Claude Code's usage reports, only a turn a limit refused is said: the rest are the usage
 * notice's, at the top of the window.
 *
 * An item's `key` is the place of its event in `events`, and only there: the history read again
 * can have it at another. What tells its row for longer is `rowNumbers`.
 */
export function toItems(events: AgentEvent[], words: Words = wordsFor("plain")): Item[] {
    const draft: Draft = {
        items: [],
        tools: new Map(),
        open: new Map(),
        settled: new Set(),
        proposals: new Map(),
        asked: new Map(),
        sites: new Map(),
        refused: null,
        switchedIn: false,
        remoteAt: null,
        messages: [],
        rewinds: [],
        lastImage: null,
        views: new Map(),
        words,
        turnOpen: false,
        compactedLast: null,
    };
    events.forEach((event, key) => {
        add(draft, event, key);
    });
    // A view the tool handed over stands for the call that showed it. The call itself is only
    // drawn as a view where no such handover was recorded, as in conversations from before. One
    // shown or updated under an id stands for every call of the tool under that id.
    const handed = new Set(events.flatMap((event) => (event.type === "view" ? [event.html] : [])));
    const named = new Set(events.flatMap((event) => (event.type === "view" ? viewIds(event) : [])));
    const shownTwice = (item: Item) =>
        item.kind === "tool" && (handedOver(handed, item) || namedView(named, item));
    const kept = (items: Item[]): Item[] =>
        items
            .filter((item) => !(draft.settled.has(item) || shownTwice(item)))
            .map((item) =>
                item.kind === "rewound" ? { ...item, dropped: kept(item.dropped) } : item,
            );
    return kept(draft.items);
}

/**
 * Folds what a rewind dropped under its line: the items of every event from the message it
 * took the session back to before, up to the rewind. A rewind's line inside such a part goes
 * with it, folded in turn.
 */
function addRewound(draft: Draft, event: Extract<AgentEvent, { type: "rewound" }>, key: number) {
    const message = draft.messages[event.to];
    const start = message?.key ?? key;
    const at = draft.items.findIndex((item) => item.key >= start);
    const dropped = at === -1 ? [] : draft.items.splice(at);
    rewindViews(draft, start);
    const item: RewoundItem = {
        kind: "rewound",
        key,
        to: event.to,
        message: message?.text ?? "",
        files: event.files === true,
        putBack: false,
        commitsSince: event.commits_since ?? null,
        dropped,
    };
    draft.rewinds.push(item);
    draft.items.push(item);
}

/**
 * Takes the views shown under an id back to before the event at `start`, as a rewind to there
 * takes the agent back. One shown since is forgotten: the agent no longer knows it showed it, so
 * what it shows under its id from here on is a view of its own. One updated since shows again
 * what it showed before, where it is, and the agent's next update goes to that.
 */
function rewindViews(draft: Draft, start: number) {
    for (const [id, kept] of draft.views) {
        kept.states = kept.states.filter((state) => state.key < start);
        const last = kept.states.at(-1);
        if (last === undefined) {
            draft.views.delete(id);
        } else {
            Object.assign(kept.item, last.shown);
        }
    }
}

/** Marks the latest rewind to before message `to` whose files went back as put back. */
function markPutBack(draft: Draft, to: number) {
    const rewind = draft.rewinds.findLast((item) => item.files && item.to === to);
    if (rewind) {
        rewind.putBack = true;
    }
}

/**
 * Whether a tool call showed HTML that a view stands for. A call that shows no HTML is never
 * one: every ordinary tool shows the empty string, which an empty view must not stand for.
 */
function handedOver(handed: Set<string>, tool: ToolItem): boolean {
    const html = shownHtml(tool.name, tool.input);
    return html !== "" && handed.has(html);
}

/** The id a view event was shown under, as a list of none or one. */
function viewIds(event: Extract<AgentEvent, { type: "view" }>): string[] {
    return event.id ? [event.id] : [];
}

/**
 * Whether a call of Swarmed's tool showed or updated a view under an id a view was recorded
 * under, which stands for it there, or its update line does. One that failed showed nothing,
 * and stays to say why.
 */
function namedView(named: Set<string>, tool: ToolItem): boolean {
    const id = isShowHtmlTool(tool.name) ? viewIdOf(tool.input) : null;
    return id !== null && named.has(id) && tool.result?.isError !== true;
}

/**
 * Whether a tool call shows whatever the setting says: one that put questions to the user,
 * presented a plan, or showed a view. The rest is the agent at work.
 */
function talksToUser(tool: ToolItem): boolean {
    const { name, input } = tool;
    return name === PLAN_TOOL || name === QUESTION_TOOL || shownHtml(name, input) !== "";
}

/**
 * The session line and the turns' end lines worth drawing, after `toItems` and before
 * `shownTools`, so that a turn of tool calls the setting hides still showed something. Claude
 * Code says what it loaded at the start of every turn: only the first is drawn, and the status
 * line says the model since. A turn's end line closes a turn that showed something; a turn
 * with nothing in it and no more spent, such as one the agent took by itself to read a report
 * that came to nothing, has none. With `turnEnds` off, only a turn that failed or was stopped
 * keeps its line, since that says what the rest does not.
 */
export function shownLines(items: Item[], turnEnds: boolean): Item[] {
    let started = false;
    let showedSince = false;
    let lastTurn: Extract<Item, { kind: "turn" }> | null = null;
    return items.filter((item) => {
        if (item.kind === "session") {
            const first = !started;
            started = true;
            return first;
        }
        if (item.kind !== "turn") {
            showedSince = true;
            return true;
        }
        const empty = !showedSince && lastTurn !== null && item.costUsd === lastTurn.costUsd;
        showedSince = false;
        lastTurn = item;
        return item.isError || (turnEnds && !empty);
    });
}

/**
 * The items with the agent's tool calls shown as the setting says: each on its own (`all`),
 * the ones that follow each other folded into one item (`folded`), or none (`hidden`). Calls
 * that talk to the user stay as they are, and so does everything else. The images calls
 * returned stay in view with a folded run; hidden, they go with the calls, the turn's last
 * one at the end of its reply too. What the agent thought after a call it made goes into
 * that call's run, where it does not break it: some agents think between every two calls.
 * Elsewhere a thought stands by itself, folded as it is.
 */
export function shownTools(items: Item[], mode: ToolCalls): Item[] {
    if (mode === "all") {
        return items;
    }
    const atWork = (item: Item): item is ToolItem => item.kind === "tool" && !talksToUser(item);
    if (mode === "hidden") {
        return items.filter((item) => !(atWork(item) || item.kind === "last-image"));
    }
    const shown: Item[] = [];
    for (const item of items) {
        const last = shown.at(-1);
        if (item.kind === "thinking" && last?.kind === "tools") {
            last.steps.push(item);
        } else if (!atWork(item)) {
            shown.push(item);
        } else if (last?.kind === "tools") {
            // Made in this loop, so it is this function's own to add to.
            last.calls.push(item);
            last.steps.push(item);
        } else {
            // Keyed by its first call, so it keeps its place in the list as calls join it.
            shown.push({ kind: "tools", key: item.key, calls: [item], steps: [item] });
        }
    }
    return shown;
}

/** What the line of folded tool calls says. */
export interface ToolRunSummary {
    count: number;
    /** The call made last, which the line names. */
    last: ToolItem;
    failed: number;
    /** Whether the last call has not ended yet. */
    running: boolean;
}

/** How a run of folded tool calls is summed up: how many, the last, how many failed. */
export function toolRunSummary(calls: [ToolItem, ...ToolItem[]]): ToolRunSummary {
    const last = calls.at(-1) ?? calls[0];
    return {
        count: calls.length,
        last,
        failed: calls.filter((call) => call.result?.isError === true).length,
        running: last.result === null,
    };
}

/** What of a tool call is drawn: its name, its arguments, how it ended and where it went on. */
export interface ToolShown {
    id: string;
    name: string;
    input: unknown;
    result: ToolResult | null;
    moved: boolean;
}

/** The tools whose call waits on work that can go to the background: a command, a sub-agent. */
const GOES_TO_BACKGROUND = ["Bash", "Agent", "Task"];

/**
 * Whether the work a call waits on could be sent to the background now: a command or a
 * sub-agent that runs in the foreground and has not ended. One the agent started in the
 * background is there already. Whether the agent can, and is at work, is the caller's to know.
 */
export function mayGoToBackground(call: ToolShown): boolean {
    const input = (call.input ?? {}) as Record<string, unknown>;
    return (
        call.result === null &&
        GOES_TO_BACKGROUND.includes(call.name) &&
        input.run_in_background !== true
    );
}

/**
 * Whether two tool calls are drawn alike. The transcript's items are built again for every
 * piece of a reply, with a new result object for each call, so the result is compared by what
 * it holds; the arguments are the event's own and stay the same object.
 */
export function sameToolCall(a: ToolShown, b: ToolShown): boolean {
    return (
        a.id === b.id &&
        a.name === b.name &&
        a.input === b.input &&
        a.moved === b.moved &&
        a.result?.content === b.result?.content &&
        a.result?.isError === b.result?.isError &&
        sameList(a.result?.images ?? [], b.result?.images ?? [])
    );
}

function sameList(a: readonly string[], b: readonly string[]): boolean {
    return a.length === b.length && a.every((item, at) => item === b[at]);
}

function add(draft: Draft, event: AgentEvent, key: number) {
    if (CLOSES_REQUESTS.has(event.type)) {
        for (const request of draft.open.values()) {
            draft.settled.add(request);
        }
        draft.open.clear();
        draft.refused = null;
    }
    switch (event.type) {
        case "switched_from":
            draft.switchedIn = true;
            return addSingle(draft, event, key);
        case "tool_use":
            return addTool(draft, event, key);
        case "tool_result":
            return attachResult(draft, event, key);
        case "permission_request":
            return addRequest(draft, event, key);
        case "permission_answered":
            return settle(draft, event, key);
        case "permission_withdrawn":
            return settle(draft, { request_id: event.request_id, allowed: true }, key);
        case "request_put":
            return putTo(draft.open.get(event.request_id), event);
        case "config_proposed":
            return addProposal(draft, event, key);
        case "config_answered":
            return answerProposal(draft.proposals.get(event.request_id), event.accepted);
        case "site_asked":
            return addSite(draft, event, key);
        case "site_answered":
            return answerSite(draft.sites.get(event.request_id), event.answer);
        case "command_asked":
            return addAsked(draft, event, key);
        case "command_answered":
            return answerAsked(draft, event, key);
        case "rate_limit":
            return addLimit(draft, event, key);
        case "remote_control":
            return addRemote(draft, event, key);
        case "background":
            return markMoved(draft.tools.get(event.tool_use_id ?? ""), event);
        case "rewound":
            return addRewound(draft, event, key);
        case "files_put_back":
            return markPutBack(draft, event.to);
        case "app":
            return addApp(draft, event, key);
        case "view":
            return addView(draft, event, key);
        case "user_message":
            draft.messages.push({ key, text: event.text });
            draft.lastImage = null;
            draft.turnOpen = true;
            return addMessage(draft, event, key);
        case "turn_done":
            return endTurn(draft, event, key);
        case "compacted":
            return addCompacted(draft, event, key);
        case "context_usage":
            return compactedTo(draft, event.used);
        default:
            return addSingle(draft, event, key);
    }
}

/**
 * A compaction's line. Its tokens after are the first context report's that follows, which
 * measures the whole context as `before` does; the agent's own figure counts its messages alone
 * and stands only where no report comes, so none is said while one is awaited. Claude Code's
 * report comes just after the turn's end, when a message sent meanwhile may have begun the next
 * turn already: it is waited for until that next turn ends, or the first to end where the
 * compaction came between turns.
 */
function addCompacted(
    draft: Draft,
    event: Extract<AgentEvent, { type: "compacted" }>,
    key: number,
) {
    const before = event.before ?? null;
    const item: CompactedItem = { kind: "compacted", key, auto: event.auto, before, after: null };
    draft.items.push(item);
    const said = event.after ?? null;
    draft.compactedLast = { item, endsLeft: draft.turnOpen ? 2 : 1, said };
}

/** The first context report after a compaction, which says what it came to. */
function compactedTo(draft: Draft, used: number) {
    if (draft.compactedLast !== null) {
        draft.compactedLast.item.after = used;
        draft.compactedLast = null;
    }
}

/**
 * A turn's end, past which a compaction's report is no longer waited for once enough end: the
 * agent's own figure then stands, if it said one.
 */
function turnEnded(draft: Draft) {
    draft.turnOpen = false;
    const waiting = draft.compactedLast;
    if (waiting === null) {
        return;
    }
    waiting.endsLeft -= 1;
    if (waiting.endsLeft === 0) {
        waiting.item.after = waiting.said;
        draft.compactedLast = null;
    }
}

/**
 * What a compaction's line says: who started it, the agent by itself or the user, and the
 * tokens before and after, as far as they are known: `Compacted by you: 120k → 18k`.
 */
export function compactedSaid(item: CompactedItem, words: Words): string {
    const by = `Compacted by ${item.auto ? `the ${words.terms.agent}` : "you"}`;
    const { before, after } = item;
    if (before !== null && after !== null) {
        return `${by}: ${formatTokens(before)} → ${formatTokens(after)}`;
    }
    if (before !== null) {
        return `${by}, from ${formatTokens(before)}`;
    }
    return after === null ? by : `${by}, to ${formatTokens(after)}`;
}

/**
 * An app under the call it belongs to, which tells it what the call was given. A result not
 * kept for it is told by the call's text.
 */
function addApp(draft: Draft, event: Extract<AgentEvent, { type: "app" }>, key: number) {
    const call = draft.tools.get(event.tool_use_id);
    const text = call?.result ? { content: [{ type: "text", text: call.result.content }] } : null;
    draft.items.push({
        kind: "app",
        key,
        toolUseId: event.tool_use_id,
        server: event.server,
        tool: event.tool,
        document: event.document,
        note: event.note,
        csp: event.csp,
        permissions: event.permissions,
        callable: event.callable,
        input: call?.input ?? {},
        result: event.result ?? text,
    });
}

/**
 * Remote Control's line: once when it is on, with the address, however often the agent starts
 * again and attaches to the same session there; and when it is turned off or fails.
 */
function addRemote(
    draft: Draft,
    event: Extract<AgentEvent, { type: "remote_control" }>,
    key: number,
) {
    const { state, url, detail } = event;
    if (state === "on" && url !== null && url !== draft.remoteAt) {
        draft.remoteAt = url;
        draft.items.push({ kind: "remote", key, state, url, detail: null });
    } else if (state === "off" || state === "failed") {
        draft.remoteAt = null;
        draft.items.push({ kind: "remote", key, state, url: null, detail });
    }
}

function addProposal(
    draft: Draft,
    event: Extract<AgentEvent, { type: "config_proposed" }>,
    key: number,
) {
    const { request_id: requestId, title, detail } = event;
    const secret = event.secret ?? null;
    const proposal: Item = {
        kind: "proposal",
        key,
        requestId,
        title,
        detail,
        secret,
        accepted: null,
    };
    draft.proposals.set(requestId, proposal);
    draft.items.push(proposal);
}

/** A proposal stays where it was made, and says how it was answered. */
function answerProposal(
    proposal: Extract<Item, { kind: "proposal" }> | undefined,
    accepted: boolean,
) {
    if (proposal) {
        proposal.accepted = accepted;
    }
}

/**
 * A site asked about, open until it is answered. A question asked twice under one id, as a
 * history read again could hold, is drawn once.
 */
function addSite(draft: Draft, event: Extract<AgentEvent, { type: "site_asked" }>, key: number) {
    const { request_id: requestId, host, url, tab, local } = event;
    if (draft.sites.has(requestId)) {
        return;
    }
    const item: SiteItem = { kind: "site", key, requestId, host, url, tab, local, answer: null };
    draft.sites.set(requestId, item);
    draft.items.push(item);
}

/**
 * A site stays where it was asked, and says what came of it. Only the first answer counts: the
 * core sends one, and a later one could only say again that it is settled.
 */
function answerSite(site: SiteItem | undefined, answer: SiteAnswer) {
    if (site && site.answer === null) {
        site.answer = answer;
    }
}

/** Whether a site asked about still waits for the user. */
export function siteOpen(item: SiteItem): boolean {
    return item.answer === null;
}

function addAsked(
    draft: Draft,
    event: Extract<AgentEvent, { type: "command_asked" }>,
    key: number,
) {
    const { request_id: requestId, command } = event;
    // Questions that cannot be shown leave nothing to choose from, so nothing is drawn.
    const questions = questionsOf(QUESTION_TOOL, { questions: event.questions });
    if (questions === null) {
        return;
    }
    const asked: Item = { kind: "asked", key, requestId, command, questions, said: null };
    draft.asked.set(requestId, asked);
    draft.items.push(asked);
}

/**
 * A question says what came of it where it was asked. An answer to none that was asked is a
 * setting named with its command, as in `/model opus`: it is a line of its own.
 */
function answerAsked(
    draft: Draft,
    event: Extract<AgentEvent, { type: "command_answered" }>,
    key: number,
) {
    const asked = draft.asked.get(event.request_id);
    if (asked) {
        asked.said = event.said;
        return;
    }
    const command = event.request_id.replace(/-[^-]*$/, "");
    const { request_id: requestId, said } = event;
    draft.items.push({ kind: "asked", key, requestId, command, questions: [], said });
}

/**
 * A turn a usage limit refused keeps one line where it stopped, which says why. Another limit
 * that refused the same turn says nothing more, but the turn can go on only once both reset.
 */
function addLimit(draft: Draft, event: RateLimit, key: number) {
    const text = refusalNotice(event, new Date());
    if (text === null) {
        return;
    }
    if (draft.refused !== null) {
        draft.refused.resetsAt = laterOf(draft.refused.resetsAt, event.resets_at);
        return;
    }
    draft.refused = { kind: "limit", key, text, resetsAt: event.resets_at };
    draft.items.push(draft.refused);
}

function laterOf(a: number | null, b: number | null): number | null {
    return a === null || b === null ? (a ?? b) : Math.max(a, b);
}

/**
 * A message, marked as the one a switch to another account sent where it is the first since the
 * line that says the session carries on another's work, whatever stands between: sent by itself,
 * but not at a reset.
 */
function addMessage(draft: Draft, event: AgentEvent, key: number) {
    const switchedIn = draft.switchedIn;
    draft.switchedIn = false;
    addSingle(draft, event, key);
    const item = draft.items.at(-1);
    if (switchedIn && item?.kind === "user" && item.atReset) {
        item.switched = true;
    }
}

function addSingle(draft: Draft, event: AgentEvent, key: number) {
    const item = single(event, key, draft.words);
    if (item) {
        draft.items.push(item);
    }
}

function addTool(draft: Draft, event: Extract<AgentEvent, { type: "tool_use" }>, key: number) {
    const { id, name, input } = event;
    const tool: Item = { kind: "tool", key, id, name, input, result: null, moved: false };
    draft.tools.set(id, tool);
    draft.items.push(tool);
}

/** Marks the call whose work a report says was moved to the background. */
function markMoved(tool: ToolItem | undefined, event: Extract<AgentEvent, { type: "background" }>) {
    if (tool && event.moved === true) {
        tool.moved = true;
    }
}

function attachResult(
    draft: Draft,
    event: Extract<AgentEvent, { type: "tool_result" }>,
    key: number,
) {
    const tool = draft.tools.get(event.tool_use_id);
    if (!tool) {
        return;
    }
    const images = event.images ?? [];
    tool.result = { content: event.content, isError: event.is_error, images };
    const path = images.at(-1);
    if (path !== undefined) {
        draft.lastImage = { key, path };
    }
}

/** A turn's end: its last image first, at the end of what the agent said, then its line. */
function endTurn(draft: Draft, event: Extract<AgentEvent, { type: "turn_done" }>, key: number) {
    if (draft.lastImage !== null) {
        draft.items.push({ kind: "last-image", ...draft.lastImage });
        draft.lastImage = null;
    }
    turnEnded(draft);
    addSingle(draft, event, key);
}

type ViewEvent = Extract<AgentEvent, { type: "view" }>;

/**
 * A view the agent showed. One under an id a view was shown under before updates that view in
 * place, and leaves a line here that says so. Any other is a view of its own, kept by its id if
 * it has one; one of nothing is not drawn, as there is nothing in it to see. Data for an id
 * this conversation has no view under goes nowhere, which its line says.
 */
function addView(draft: Draft, event: ViewEvent, key: number) {
    const id = event.id ?? null;
    const known = id === null ? undefined : draft.views.get(id);
    if (id !== null && known !== undefined) {
        updateView(draft, known, id, event, key);
        return;
    }
    const title = event.title ?? null;
    const data = event.data ?? null;
    if (event.html.trim() !== "") {
        const dataKey = data === null ? null : key;
        const shown: ViewShown = { html: event.html, title, data, dataKey };
        const view: ViewItem = { kind: "view", key, id, ...shown };
        if (id !== null) {
            draft.views.set(id, { item: view, states: [{ key, shown }] });
        }
        draft.items.push(view);
    } else if (id !== null && data !== null) {
        draft.items.push({ kind: "view_updated", key, id, title, of: null });
    }
}

/**
 * Updates the view shown under `id` where it is, so that it keeps its key and its frame, and
 * keeps what it shows now for a rewind to come back to: new HTML replaces its own and starts
 * from the data that came with it, if any; data alone is handed to it. The line where the
 * update came points at it.
 */
function updateView(draft: Draft, kept: KeptView, id: string, event: ViewEvent, key: number) {
    const view = kept.item;
    const data = event.data ?? null;
    if (event.html.trim() !== "") {
        view.html = event.html;
        view.data = data;
        view.dataKey = data === null ? null : key;
    } else if (data !== null) {
        view.data = data;
        view.dataKey = key;
    } else {
        return;
    }
    view.title = event.title ?? view.title;
    const { html, title, dataKey } = view;
    kept.states.push({ key, shown: { html, title, data: view.data, dataKey } });
    draft.items.push({ kind: "view_updated", key, id, title, of: view.key });
}

/**
 * What the line where the agent updated a view says, by the view's title or else its id; or
 * that the agent sent data to a view this conversation does not have.
 */
export function viewUpdatedSaid(
    item: Extract<Item, { kind: "view_updated" }>,
    words: Words,
): string {
    const name = item.title ?? item.id;
    if (item.of === null) {
        return `The ${words.terms.agent} sent data to a view this conversation does not have: ${name}`;
    }
    return `Updated the view: ${name}`;
}

/** The images a run of calls returned, in the order they came. */
export function imagesOf(calls: readonly ToolItem[]): string[] {
    return calls.flatMap((call) => call.result?.images ?? []);
}

function addRequest(
    draft: Draft,
    event: Extract<AgentEvent, { type: "permission_request" }>,
    key: number,
) {
    const request: Permission = {
        kind: "permission",
        key,
        requestId: event.request_id,
        toolName: event.tool_name,
        input: event.input,
        description: event.description,
        architect: null,
    };
    draft.open.set(event.request_id, request);
    draft.items.push(request);
}

/** Notes on an open request the architect it was put to, or that it came back from it. */
function putTo(
    request: Permission | undefined,
    event: Extract<AgentEvent, { type: "request_put" }>,
) {
    if (request) {
        request.architect = { id: event.to, gaveUp: event.failed ?? null };
    }
}

/**
 * Takes a decided request out of the transcript. A refusal leaves a line where it happened, and
 * so does whatever an architect decided.
 */
function settle(
    draft: Draft,
    decided: { request_id: string; allowed: boolean; by_session?: number },
    key: number,
) {
    const request = draft.open.get(decided.request_id);
    if (!request) {
        return;
    }
    draft.open.delete(decided.request_id);
    draft.settled.add(request);
    const { allowed, by_session: by = null } = decided;
    if (!allowed || by !== null) {
        const { toolName, input } = request;
        draft.items.push({ kind: "decided", key, toolName, input, allowed, by });
    }
}

/**
 * What a working agent is doing right now, in a word or two, from the events of the turn so far.
 * It fills the silence between sending a message and the first thing the agent shows.
 */
export function activity(events: AgentEvent[]): string {
    const start = events.findLastIndex((event) => event.type === "user_message");
    const turn = events.slice(start + 1);
    const last = turn.at(-1);
    if (last === undefined || last.type === "init") {
        return "Starting";
    }
    if (last.type === "text_delta") {
        return splitReasoning(last.text, true).reply === "" ? "Thinking" : "Writing";
    }
    const finished = new Set(
        turn.flatMap((event) => (event.type === "tool_result" ? [event.tool_use_id] : [])),
    );
    const running = turn.findLast((event) => event.type === "tool_use" && !finished.has(event.id));
    if (running?.type !== "tool_use") {
        return "Thinking";
    }
    if (sendsViewData(running.name, running.input)) {
        return "Updating a view";
    }
    if (shownHtml(running.name, running.input) !== "") {
        return "Showing a view";
    }
    return running.name === PLAN_TOOL ? "Presenting its plan" : `Running ${running.name}`;
}

/** Whether a call of Swarmed's tool only sends data to a view it showed before, under its id. */
function sendsViewData(name: string, input: unknown): boolean {
    return isShowHtmlTool(name) && viewIdOf(input) !== null && htmlOf(input).trim() === "";
}

/**
 * Which message of the session the event at `key` is, counting from 0 every message sent into
 * it: what a fork from that message is asked for by. The place of the event itself would not
 * do: this list also holds events that are only shown and never stored, such as the queue's,
 * so the core's list of the same session is shorter.
 */
export function messageNumber(events: AgentEvent[], key: number): number {
    return events.slice(0, key).filter((event) => event.type === "user_message").length;
}

/**
 * The latest move of the task's worktree in the conversation, by its key, or `null`. Only that
 * one can offer the way back: an earlier one's would switch away from wherever a later move,
 * or the user, has since put the worktree.
 */
export function latestMove(items: Item[]): number | null {
    return items.findLast((item) => item.kind === "moved")?.key ?? null;
}

/**
 * The latest rewind whose files went back and were not put back, by its key, or `null`: only
 * that one offers to put them back, as only its files are kept to. One folded under a later
 * rewind is found too.
 */
export function latestFilesRewind(items: Item[]): number | null {
    const withFiles = rewindsIn(items).filter((item) => item.files);
    const latest = withFiles.reduce<RewoundItem | null>(
        (found, item) => (found === null || item.key > found.key ? item : found),
        null,
    );
    return latest !== null && !latest.putBack ? latest.key : null;
}

/** Every rewind's line among `items`, those folded under another's included. */
function rewindsIn(items: Item[]): RewoundItem[] {
    return items.flatMap((item) =>
        item.kind === "rewound" ? [item, ...rewindsIn(item.dropped)] : [],
    );
}

/**
 * The key of the latest line of `kind` about each pull request among `items`, told apart by its
 * address: a group task's session holds its members' news, and one member's line never takes
 * the offer from another's.
 */
function latestOfEachPull(items: Item[], kind: PullChange["kind"]): number[] {
    const latest = new Map<string, number>();
    for (const item of items) {
        if (item.kind === "pull" && item.change.kind === kind) {
            latest.set(item.url, item.key);
        }
    }
    return [...latest.values()];
}

/**
 * The latest line that says checks of a pull request failed, by its key, for each pull request
 * the session has news of. Only those offer to send the failure to the agent: an earlier one's
 * checks may have run again since.
 */
export function latestFailures(items: Item[]): number[] {
    return latestOfEachPull(items, "checks_failed");
}

/**
 * The latest line that says a pull request conflicts with its base, by its key, for each pull
 * request the session has news of. Only those offer to put the conflict into the message box,
 * while it still conflicts.
 */
export function latestConflicts(items: Item[]): number[] {
    return latestOfEachPull(items, "conflicts");
}

/**
 * The latest line that says a pull request merged, by its key, or `null`, whichever pull request
 * it is of. Only that one offers to put the task away: a group task's session has news of each
 * member's, and the task is put away once, from the line of the last to merge.
 */
export function latestMerge(items: Item[]): number | null {
    const merged = (item: Item) => item.kind === "pull" && item.change.kind === "merged";
    return items.findLast(merged)?.key ?? null;
}

/**
 * The line of the latest turn a usage limit refused, by its key, if nothing was written to the
 * session since: only that one can offer to go on when the limit resets. A message since, the
 * user's or another session's, went on already, and so did a switch to another account, whose
 * new session does the work, unless it did not take since: going on here too would do it twice.
 */
export function latestLimit(items: Item[]): number | null {
    const key = latestUnwritten(items, (item) => item.kind === "limit");
    if (key === null) {
        return null;
    }
    const since = items.filter((item) => item.key > key);
    const wentOn = since.findLastIndex((item) => item.kind === "switched" && item.to !== null);
    const failed = since.findLastIndex((item) => item.kind === "switch-failed");
    return wentOn > failed ? null : key;
}

/** The key of the last item `wanted` picks, if nothing was written to the session after it. */
function latestUnwritten(items: Item[], wanted: (item: Item) => boolean): number | null {
    const at = items.findLastIndex(wanted);
    // A rewind since took the session back to before something written after it, or to
    // before the item's own turn.
    const writtenSince = items
        .slice(at + 1)
        .some((item) => item.kind === "user" || item.kind === "peer" || item.kind === "rewound");
    return at === -1 || writtenSince ? null : (items[at]?.key ?? null);
}

/**
 * The line where the agent last stopped with an error, by its key, if nothing was written to
 * the session since: only that one can offer to go on, and only while the session still stands
 * errored. A message since, the user's, another session's or the one Go on sent, went on
 * already, and a rewind took the session back.
 */
export function latestExit(items: Item[]): number | null {
    return latestUnwritten(items, (item) => item.kind === "notice" && item.exited === true);
}

/** What a refused turn's line offers about going on by itself when its limit resets. */
export type ContinueOffer =
    /** To go on at `at`, in seconds since 1970, if the user asks. */
    | { state: "offered"; at: number }
    /** It goes on at `at` by itself, which the user can cancel. */
    | { state: "set"; at: number }
    | null;

/**
 * What a refused turn's line offers, at `now` in seconds since 1970: on the latest such line
 * alone (`latest`), that the session goes on when it is set to (`continueAt`), or else to go on
 * when its limit resets, if that is still to come. Nothing on any other line.
 */
export function continueOffer(
    item: LimitItem,
    latest: boolean,
    continueAt: number | null,
    now: number,
): ContinueOffer {
    if (!latest) {
        return null;
    }
    if (continueAt !== null) {
        return { state: "set", at: continueAt };
    }
    const { resetsAt } = item;
    return resetsAt !== null && resetsAt > now ? { state: "offered", at: resetsAt } : null;
}

/**
 * What the transcript says of a move of the task's worktree to another branch: what follows
 * from it when the agent moved it, and that the agent was told when it moved between turns.
 */
export function movedSaid(
    from: string | null,
    to: string | null,
    betweenTurns: boolean,
    words: Words,
): string {
    const { agent, branch, commit, pullRequest, push, task, worktree } = words.terms;
    const on = (name: string | null) => name ?? `no ${branch}`;
    if (betweenTurns) {
        return `The ${worktree} was moved from ${on(from)} to ${on(to)} since the last turn, and the ${agent} was told with this message.`;
    }
    const moved = `The ${worktree} moved from ${on(from)} to ${on(to)} during this turn`;
    if (to === null) {
        return `${moved}, so there is nothing to ${push} until it is on a ${branch} again.`;
    }
    return `${moved}: the ${task}'s changes and ${pullRequest} are ${to}'s now, and ${commit} and ${push} go to it.`;
}
