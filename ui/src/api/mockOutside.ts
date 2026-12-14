// The conversations started outside Swarmed, as the core lists them from the agents' own records
// (`outside.rs`), a page of `PAGE` Claude Code ones at a time, newest first, each with the folder
// it ran in and where it goes. storefront has:
//
// - three moved in from a task's worktree: a Claude Code one in `invoice-export` with a title, a
//   first message and a count; one in `shop-142` open in a terminal, whose first take-in is
//   refused, as the core refuses one, and which is closed there then, so that Take in again takes
//   it in; and a Codex one in `fix-login-redirect`, which lists only its title, as an ACP agent
//   does, so that whether it is open elsewhere is not known. OpenCode did not answer in time,
//   which is a problem line, never a failure.
// - three copies: one from its checkout, `~/code/storefront`, open in a terminal, which is no
//   reason to refuse a copy; one from a Claude Code worktree of it, both into a new task; and one
//   from a folder inside `invoice-export`'s worktree, into that task.
//
// Every conversation on this machine (no repository) adds, Claude Code's alone: one from a
// repository the sample lacks, whose take-in adds it; one from the home folder, which goes into a
// new chat; and older ones in fsum's and bonsai-lint's folders, enough for a second page, so that
// Show older can be seen. A chat is refused as a repository, as the core refuses one.
//
// Each page takes `ANSWERS_IN`, so that the skeleton shows; taking one in takes `TAKES_IN`, and
// makes a session that holds what was said there, then `taken_in`, with `from` for a copy, and
// leaves the list. A copy goes into a new task or chat named after its title, as the core names
// one, and holds no id of Claude Code's until its first start.

import { goesSaid, outsideTitle, takenInto } from "../outside";
import { taskNameForPrompt, uniqueTaskName } from "../tree";
import type { Api } from "./client";
import { secondsNow } from "./mockPutAway";
import type {
    AgentEvent,
    Changes,
    Older,
    OutsideSession,
    OutsideSessions,
    Project,
    Session,
    Task,
} from "./types";

/** How long the sample takes to read a page of conversations, in milliseconds. */
const ANSWERS_IN = 900;

/** How long the sample takes to read a conversation in, in milliseconds. */
const TAKES_IN = 600;

/** How many of Claude Code's conversations a page holds, as the core's does. */
const PAGE = 25;

/** The sample's home folder. */
const HOME = "/Users/you";

/** What the sample needs of the rest of the mock. */
export interface OutsideHost {
    projects(): Project[];
    /** A new session in task `taskId`, with nothing said yet. */
    newSession(taskId: number): Session;
    /** Keeps `events` as what session `id` holds. */
    record(id: number, events: AgentEvent[]): void;
    /** A new task `name` of `project`, set up. */
    newTask(project: Project, name: string): Task;
    /** A new chat `name`. */
    newChat(name: string): Task;
    /** Adds the repository at `path` under `name`. */
    addRepository(path: string, name: string): Project;
}

/** One sample conversation: as the list shows it, and what was said in it. */
interface SampleOutside extends OutsideSession {
    said: AgentEvent[];
    /** What the agent said it cost before, which `taken_in` carries. */
    costBefore: number | null;
}

/** One turn: what was typed outside Swarmed, and the reply. */
function turn(asked: string, replied: string): AgentEvent[] {
    return [
        { type: "user_message", text: asked, outside: true },
        { type: "text", text: replied },
        { type: "turn_done", is_error: false, result: null, cost_usd: null },
    ];
}

const CSV_ASKED =
    "The CSV export takes 40 seconds for a year of invoices. Find out why and make it faster.";

/** What was said in the Claude Code conversation that can be taken in: two turns. */
const CSV_SAID: AgentEvent[] = [
    { type: "user_message", text: CSV_ASKED, outside: true },
    {
        type: "thinking",
        text: "A year is about 4,000 invoices. If each one's lines are read on their own, that is 4,000 queries.",
    },
    { type: "tool_use", id: "toolu_out_1", name: "Grep", input: { pattern: "lineItems(" } },
    {
        type: "tool_result",
        tool_use_id: "toolu_out_1",
        content: "src/export/csv.ts:18:    const lines = await lineItems(invoice.id);",
        is_error: false,
    },
    {
        type: "text",
        text: "Found it: `exportCsv` reads each invoice's lines with a query of its own, inside the loop (`src/export/csv.ts:18`). For a year that is about 4,000 queries. One query with a join would read them all at once.",
    },
    { type: "turn_done", is_error: false, result: null, cost_usd: null },
    {
        type: "user_message",
        text: "Do it with one query, and keep the column order.",
        outside: true,
    },
    {
        type: "tool_use",
        id: "toolu_out_2",
        name: "Edit",
        input: { file_path: "src/export/csv.ts" },
    },
    {
        type: "tool_result",
        tool_use_id: "toolu_out_2",
        content: "The file src/export/csv.ts has been updated.",
        is_error: false,
    },
    {
        type: "text",
        text: "Done: the lines are read in one query, grouped by invoice, and the columns stay in their order. A year now exports in under two seconds.",
    },
    { type: "turn_done", is_error: false, result: null, cost_usd: null },
];

const BADGE_ASKED =
    "Show the number of items on the cart icon in the header, and keep it in step when one is added from a product page.";

/** What was said in the Claude Code conversation that was open in a terminal: one turn. */
const BADGE_SAID = turn(
    BADGE_ASKED,
    "The header reads the cart once, on load. I'll have it follow the cart's store instead, so that adding from a product page updates the count.",
);

/** What was said in the Codex conversation, which its agent replays as it is taken in. */
const COOKIE_SAID = turn(
    "Is the session cookie's SameSite why Safari loops after login?",
    "Likely: the cookie is set with `SameSite=None` but without `Secure`, which Safari drops, so the session is never there after the redirect.",
);

const DECLINED_ASKED =
    "When a card is declined at checkout we only say 'Payment failed'. Say why, from the processor's code.";

/** What was said in the copy from storefront's checkout, still open in a terminal. */
const DECLINED_SAID: AgentEvent[] = [
    ...turn(
        DECLINED_ASKED,
        "The processor sends a decline code with every refusal (`insufficient_funds`, `expired_card` and so on). I'll map the common ones to a sentence each in `src/checkout/declined.ts`, and keep 'Payment failed' for the rest.",
    ),
    ...turn(
        "Good. Leave the wording for fraud vague.",
        "Done: `fraudulent` and `lost_card` say only that the card was not accepted. The map is uncommitted for now, in the checkout.",
    ),
];

/** What was said in the copy from a Claude Code worktree of storefront. */
const GRID_SAID = turn(
    "The product grid's CSS has three ways of spacing cards. Make it one.",
    "They come from a float layout, a flexbox one and a grid one stacked over the years. I'll keep the grid, with one gap token, and remove the other two.",
);

/** What was said in the copy from a folder inside `invoice-export`'s worktree. */
const COLUMNS_SAID = turn(
    "Write down what each CSV column holds, in docs/csv.md.",
    "Written: one line per column, in their order, with the format of dates and amounts.",
);

/** What was said in the copy from a repository the sample lacks. */
const SERVINGS_SAID = turn(
    "Let a recipe be scaled to any number of servings, rounding the amounts sensibly.",
    "The amounts are stored as text. I'll parse them into a number and a unit, scale the number, and round to halves for spoons and to 5 g for grams.",
);

/** What was said in the copy from the home folder, in no repository. */
const PHOTOS_SAID = turn(
    "Rename the holiday photos in ~/Pictures/2026-08 by the day they were taken.",
    "I read each photo's date from its EXIF data and named it `2026-08-14 1.jpg`, `2026-08-14 2.jpg` and so on: 214 photos, none left without a date.",
);

/** storefront's conversations as the window opens: changed a while before it did. */
function storefront(now: number): SampleOutside[] {
    const worktree = `${HOME}/swarmed/storefront`;
    return [
        {
            agent: "claude",
            id: "5f0c2a8e-csv-speed",
            title: "Speed up the CSV export",
            first_message: CSV_ASKED,
            changed_at: now - 25 * 60,
            messages: 8,
            open_elsewhere: false,
            folder: `${worktree}/invoice-export`,
            goes: { kind: "task", project: "storefront", task: "invoice-export" },
            said: CSV_SAID,
            costBefore: 0.84,
        },
        {
            agent: "claude",
            id: "9b7d41c3-cart-badge",
            title: null,
            first_message: BADGE_ASKED,
            changed_at: now - 2 * 60,
            messages: 3,
            open_elsewhere: true,
            folder: `${worktree}/shop-142`,
            goes: { kind: "task", project: "storefront", task: "shop-142" },
            said: BADGE_SAID,
            costBefore: 0.12,
        },
        {
            agent: "codex",
            id: "019a6f2e-samesite",
            title: "Check the session cookie's SameSite",
            first_message: null,
            changed_at: now - 3 * 3600,
            messages: null,
            open_elsewhere: null,
            folder: `${worktree}/fix-login-redirect`,
            goes: { kind: "task", project: "storefront", task: "fix-login-redirect" },
            said: COOKIE_SAID,
            costBefore: null,
        },
        {
            agent: "claude",
            id: "c41e8f02-declined-cards",
            title: "Say why a card was declined at checkout",
            first_message: DECLINED_ASKED,
            changed_at: now - 9 * 60,
            messages: 6,
            open_elsewhere: true,
            folder: `${HOME}/code/storefront`,
            goes: { kind: "new_task", project: "storefront" },
            said: DECLINED_SAID,
            costBefore: 0.31,
        },
        {
            agent: "claude",
            id: "2d7a9c15-tidy-css",
            title: "Make the product grid's spacing one",
            first_message: null,
            changed_at: now - 70 * 60,
            messages: 4,
            open_elsewhere: false,
            folder: `${HOME}/code/storefront/.claude/worktrees/tidy-css`,
            goes: { kind: "new_task", project: "storefront" },
            said: GRID_SAID,
            costBefore: 0.22,
        },
        {
            agent: "claude",
            id: "7e31b0d4-csv-columns",
            title: "Write down the CSV columns",
            first_message: null,
            changed_at: now - 50 * 60,
            messages: 2,
            open_elsewhere: false,
            folder: `${worktree}/invoice-export/docs`,
            goes: { kind: "in_task", project: "storefront", task: "invoice-export" },
            said: COLUMNS_SAID,
            costBefore: 0.05,
        },
    ];
}

/** What the older sample conversations of fsum and bonsai-lint ask, one each, in turn. */
const OLDER_ASKED = [
    "Add a --json flag that prints the totals as JSON",
    "Why does the checksum differ on Windows line endings?",
    "Make the rule for deep nesting count closures too",
    "Speed up reading large files with a buffered reader",
    "Write a test for an empty folder",
    "Explain the config file's precedence in the README",
    "Let a rule be turned off for one file",
    "Print which files were skipped and why",
];

/** How many older sample conversations there are: with the rest, more than a page. */
const OLDER_COUNT = 24;

/** Older conversations in fsum's and bonsai-lint's checkouts, a day apart and more. */
function older(now: number): SampleOutside[] {
    return Array.from({ length: OLDER_COUNT }, (_, at) => {
        const project = at % 2 === 0 ? "fsum" : "bonsai-lint";
        const asked = OLDER_ASKED[at % OLDER_ASKED.length] ?? "Tidy up";
        return {
            agent: "claude",
            id: `0ld${String(at).padStart(3, "0")}-${project}`,
            title: null,
            first_message: asked,
            changed_at: now - (at + 1) * 26 * 3600,
            messages: 2 + (at % 5) * 2,
            open_elsewhere: false,
            folder: `${HOME}/code/${project}`,
            goes: { kind: "new_task", project },
            said: turn(asked, "Done, and the tests pass."),
            costBefore: null,
        };
    });
}

/** Conversations elsewhere on this machine: in a repository the sample lacks, and at home. */
function elsewhere(now: number): SampleOutside[] {
    return [
        {
            agent: "claude",
            id: "a8f4e6b1-servings",
            title: "Scale a recipe to any number of servings",
            first_message: null,
            changed_at: now - 2 * 3600,
            messages: 5,
            open_elsewhere: false,
            folder: `${HOME}/code/recipe-box`,
            goes: { kind: "new_repository", repository: `${HOME}/code/recipe-box` },
            said: SERVINGS_SAID,
            costBefore: 0.18,
        },
        {
            agent: "claude",
            id: "e5c90d27-photo-names",
            title: "Rename the holiday photos by the day they were taken",
            first_message: null,
            changed_at: now - 4 * 3600,
            messages: 3,
            open_elsewhere: false,
            folder: HOME,
            goes: { kind: "chat" },
            said: PHOTOS_SAID,
            costBefore: 0.07,
        },
    ];
}

/** What each sample repository's agents could not be asked, on its first page. */
const PROBLEMS: Partial<Record<string, string[]>> = {
    storefront: ["OpenCode did not answer in time"],
};

function wait(ms: number): Promise<void> {
    return new Promise((done) => setTimeout(done, ms));
}

/** What the list shows of a sample conversation. */
function listed({ said: _said, costBefore: _cost, ...shown }: SampleOutside): OutsideSession {
    return shown;
}

/** The one changed last first, then by id, as the core orders them. */
function newestFirst(a: SampleOutside, b: SampleOutside): number {
    return (b.changed_at ?? 0) - (a.changed_at ?? 0) || b.id.localeCompare(a.id);
}

/** Whether `one` comes after `before` in that order: on a later page. */
function olderThan(one: SampleOutside, before: Older): boolean {
    const at = one.changed_at ?? 0;
    return at < before.changed_at || (at === before.changed_at && one.id < before.id);
}

/** Whether `one` goes into repository `project`; every one does for the whole machine (`null`). */
function inScope(one: SampleOutside, project: string | null): boolean {
    return project === null || takenInto(one.goes).project === project;
}

/** A page of Claude Code's conversations of `all`, from `before`, and where the next goes on. */
function claudePage(all: SampleOutside[], project: string | null, before: Older | null) {
    const claude = all.filter((one) => one.agent === "claude" && inScope(one, project));
    const after = claude
        .sort(newestFirst)
        .filter((one) => before === null || olderThan(one, before));
    const page = after.slice(0, PAGE);
    const last = page.at(-1);
    const older: Older | null =
        after.length > PAGE && last ? { changed_at: last.changed_at ?? 0, id: last.id } : null;
    return { page, older };
}

/** Refuses a take-in that names a repository or task that `one` does not go into, as the core does. */
function refuseElsewhere(one: SampleOutside, project: string | null, task: string | null) {
    const to = takenInto(one.goes);
    const asked =
        (project !== null && project !== to.project && `the repository ${project}`) ||
        (task !== null && task !== to.task && `the task ${task}`);
    if (asked) {
        throw new Error(
            `Claude Code's conversation ${one.id} goes ${goesSaid(one.goes)}, not into ${asked}`,
        );
    }
}

/** The event a session's taken-in conversation ends with. */
function takenIn(one: SampleOutside, changes: Changes): AgentEvent {
    const copy = one.goes.kind !== "task";
    const intoNewTask = one.goes.kind === "new_task" || one.goes.kind === "new_repository";
    return {
        type: "taken_in",
        agent: one.agent,
        conversation: one.id,
        ...(one.costBefore === null ? {} : { cost_before: one.costBefore }),
        ...(copy ? { from: one.folder } : {}),
        ...(intoNewTask && changes === "left_out" ? { left_changes: true } : {}),
    };
}

/** Sample repository `name`, refused where there is none, or it is the chats, as the core does. */
function sampleRepository(host: OutsideHost, name: string): Project {
    const project = host.projects().find((candidate) => candidate.name === name);
    if (!project) {
        throw new Error(`There is no repository named ${name}`);
    }
    if (project.chats) {
        throw new Error("Chats have no repository");
    }
    return project;
}

/** The task `one` is taken into: its own, or one made for it, named after its title. */
function taskFor(host: OutsideHost, one: SampleOutside): Task | undefined {
    const { goes } = one;
    if (goes.kind === "task" || goes.kind === "in_task") {
        const home = sampleRepository(host, goes.project);
        return home.tasks.find((candidate) => candidate.name === goes.task);
    }
    const wanted = taskNameForPrompt(outsideTitle(one));
    const named = (tasks: Task[]) =>
        uniqueTaskName(
            wanted,
            tasks.map((task) => task.name),
        );
    if (goes.kind === "chat") {
        return host.newChat(named(host.projects().find((project) => project.chats)?.tasks ?? []));
    }
    const home =
        goes.kind === "new_task"
            ? sampleRepository(host, goes.project)
            : host.addRepository(goes.repository, repositoryName(host, goes.repository));
    return host.newTask(home, named(home.tasks));
}

/**
 * A page of the conversations of `left` that go into `project`, or of every one of Claude
 * Code's for `null`, from `before`. An ACP agent is asked of a repository's tasks' worktrees, on
 * its first page alone, as its problems are said.
 */
function pageOf(left: SampleOutside[], project: string | null, before: Older | null) {
    const { page, older } = claudePage(left, project, before);
    const first = project !== null && before === null;
    const others = first
        ? left.filter((one) => one.agent !== "claude" && inScope(one, project))
        : [];
    return {
        sessions: [...page, ...others].sort(newestFirst).map(listed),
        problems: first ? (PROBLEMS[project] ?? []) : [],
        older,
    };
}

/** Refuses moving `one` in while it is open in a terminal, once: it is closed there then. */
function refuseOpen(one: SampleOutside) {
    if (one.goes.kind === "task" && one.open_elsewhere === true) {
        // The user closes it in the terminal on reading why, so the next one goes.
        one.open_elsewhere = false;
        throw new Error(
            "This conversation is open in a terminal: close it there, then take it in.",
        );
    }
}

/** A session made of `one` where it goes, holding what was said, then `taken_in`. */
function madeOf(host: OutsideHost, one: SampleOutside, changes: Changes): Session {
    const home = taskFor(host, one);
    if (!home) {
        throw new Error(`There is no task to take conversation ${one.id} into`);
    }
    const made: Session = {
        ...host.newSession(home.id),
        agent: one.agent,
        title: outsideTitle(one),
        // A copy holds no id of the agent's until its first start forks the conversation.
        agent_session_id: one.goes.kind === "task" ? one.id : null,
    };
    host.record(made.id, [...one.said, takenIn(one, changes)]);
    home.sessions.push(made);
    return made;
}

export function outsideApi(host: OutsideHost): Pick<Api, "outsideSessions" | "sessionTakeIn"> {
    // What is left to take in: every sample as the window opened, less what was taken.
    const now = secondsNow();
    let left: SampleOutside[] = [...storefront(now), ...elsewhere(now), ...older(now)];
    return {
        outsideSessions: async (project, before): Promise<OutsideSessions> => {
            if (project !== null) {
                sampleRepository(host, project);
            }
            await wait(ANSWERS_IN);
            return pageOf(left, project, before);
        },
        sessionTakeIn: async (project, agent, id, task, changes) => {
            if (project !== null) {
                sampleRepository(host, project);
            }
            const found = left.find((one) => one.agent === agent && one.id === id);
            if (!found) {
                throw new Error(`There is no conversation ${id} of ${agent} to take in`);
            }
            refuseElsewhere(found, project, task);
            refuseOpen(found);
            await wait(TAKES_IN);
            const made = madeOf(host, found, changes);
            left = left.filter((one) => one !== found);
            return made;
        },
    };
}

/** The name a repository at `path` is added under: its folder's, then `-2` and so on while taken. */
function repositoryName(host: OutsideHost, path: string): string {
    const named = path.split("/").pop() || "repository";
    return uniqueTaskName(
        named,
        host.projects().map((project) => project.name),
    );
}
