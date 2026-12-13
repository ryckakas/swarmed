// The sample repositories' conversations started outside Swarmed, as the core lists them from
// the agents' own records (`outside.rs`): storefront has a Claude Code one in `invoice-export`
// that can be taken in, with a title, a first message and a count; one in `shop-142` open in a
// terminal, whose first take-in is refused, as the core refuses one, and which is closed there
// then, so that Take in again takes it in; and a Codex one in `fix-login-redirect`, which lists only its
// title, as an ACP agent does, so that whether it is open elsewhere is not known. OpenCode did
// not answer in time, which is a problem line, never a failure. The other repositories have
// none, and a chat is refused, as the core refuses one. Each list takes `ANSWERS_IN`, so that
// the skeleton shows; taking one in takes `TAKES_IN`, and makes a session in its task that
// holds what was said there, then `taken_in`, and leaves the list.

import { outsideTitle } from "../outside";
import type { Api } from "./client";
import { secondsNow } from "./mockPutAway";
import type { AgentEvent, OutsideSession, OutsideSessions, Project, Session } from "./types";

/** How long the sample takes to ask the agents for their conversations, in milliseconds. */
const ANSWERS_IN = 900;

/** How long the sample takes to read a conversation in, in milliseconds. */
const TAKES_IN = 600;

/** What the sample needs of the rest of the mock. */
export interface OutsideHost {
    projects(): Project[];
    /** A new session in task `taskId`, with nothing said yet. */
    newSession(taskId: number): Session;
    /** Keeps `events` as what session `id` holds. */
    record(id: number, events: AgentEvent[]): void;
}

/** One sample conversation: as the list shows it, and what was said in it. */
interface SampleOutside extends OutsideSession {
    said: AgentEvent[];
    /** What the agent said it cost before, which `taken_in` carries. */
    costBefore: number | null;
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
const BADGE_SAID: AgentEvent[] = [
    { type: "user_message", text: BADGE_ASKED, outside: true },
    {
        type: "text",
        text: "The header reads the cart once, on load. I'll have it follow the cart's store instead, so that adding from a product page updates the count.",
    },
    { type: "turn_done", is_error: false, result: null, cost_usd: null },
];

/** What was said in the Codex conversation, which its agent replays as it is taken in. */
const COOKIE_SAID: AgentEvent[] = [
    {
        type: "user_message",
        text: "Is the session cookie's SameSite why Safari loops after login?",
        outside: true,
    },
    {
        type: "text",
        text: "Likely: the cookie is set with `SameSite=None` but without `Secure`, which Safari drops, so the session is never there after the redirect.",
    },
    { type: "turn_done", is_error: false, result: null, cost_usd: null },
];

/** storefront's conversations as the window opens: changed a while before it did. */
function storefront(now: number): SampleOutside[] {
    return [
        {
            agent: "claude",
            id: "5f0c2a8e-csv-speed",
            task: "invoice-export",
            title: "Speed up the CSV export",
            first_message: CSV_ASKED,
            changed_at: now - 25 * 60,
            messages: 8,
            open_elsewhere: false,
            said: CSV_SAID,
            costBefore: 0.84,
        },
        {
            agent: "claude",
            id: "9b7d41c3-cart-badge",
            task: "shop-142",
            title: null,
            first_message: BADGE_ASKED,
            changed_at: now - 2 * 60,
            messages: 3,
            open_elsewhere: true,
            said: BADGE_SAID,
            costBefore: 0.12,
        },
        {
            agent: "codex",
            id: "019a6f2e-samesite",
            task: "fix-login-redirect",
            title: "Check the session cookie's SameSite",
            first_message: null,
            changed_at: now - 3 * 3600,
            messages: null,
            open_elsewhere: null,
            said: COOKIE_SAID,
            costBefore: null,
        },
    ];
}

/** What each sample repository's agents could not be asked. */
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

export function outsideApi(host: OutsideHost): Pick<Api, "outsideSessions" | "sessionTakeIn"> {
    // What is left to take in, by repository: the list as the window opened, less what was taken.
    const left = new Map<string, SampleOutside[]>([["storefront", storefront(secondsNow())]]);
    const repository = (name: string) => {
        const project = host.projects().find((candidate) => candidate.name === name);
        if (!project) {
            throw new Error(`There is no repository named ${name}`);
        }
        if (project.chats) {
            throw new Error("Chats have no repository");
        }
        return project;
    };
    return {
        outsideSessions: async (project): Promise<OutsideSessions> => {
            repository(project);
            await wait(ANSWERS_IN);
            return {
                sessions: (left.get(project) ?? []).map(listed),
                problems: PROBLEMS[project] ?? [],
            };
        },
        sessionTakeIn: async (project, agent, id, task) => {
            const home = repository(project).tasks.find((one) => one.name === task);
            const all = left.get(project) ?? [];
            const found = all.find((one) => one.agent === agent && one.id === id);
            if (!(home && found)) {
                throw new Error(`There is no conversation ${id} of ${agent} in ${task}`);
            }
            if (found.open_elsewhere === true) {
                // The user closes it in the terminal on reading why, so the next one goes.
                found.open_elsewhere = false;
                throw new Error(
                    "This conversation is open in a terminal: close it there, then take it in.",
                );
            }
            await wait(TAKES_IN);
            const made: Session = {
                ...host.newSession(home.id),
                agent,
                title: outsideTitle(found),
                agent_session_id: id,
            };
            const taken: AgentEvent = {
                type: "taken_in",
                agent,
                conversation: id,
                ...(found.costBefore === null ? {} : { cost_before: found.costBefore }),
            };
            host.record(made.id, [...found.said, taken]);
            home.sessions.push(made);
            left.set(
                project,
                all.filter((one) => one !== found),
            );
            return made;
        },
    };
}
