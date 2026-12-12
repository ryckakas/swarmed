// A side question about a sample session (`/btw`), answered as the core answers one (`side.rs`):
// from what was said there, by the session's agent on the model the settings choose for it,
// with nothing of it kept in the session, and kept as a fork only when asked.

import type { Api } from "./client";
import type { AgentEvent, Project, Session, Settings, SideTurn } from "./types";

/** What a side question about a sample session needs of the rest of the mock. */
export interface SideHost {
    projects(): Project[];
    settings(): Settings;
    history(id: number): AgentEvent[];
    /** A fork of session `id` with all that was said there, and then `after`, as Keep makes it. */
    fork(id: number, after: AgentEvent[]): Session;
}

/** How long the sample's side answer takes, so that the pane shows it being asked. */
export const SIDE_ANSWERED = 1500;

/** How much of the session's last message the sample answer quotes. */
const QUOTED = 280;

/** The sample session `id`, wherever it is. */
function sessionOf(host: SideHost, id: number): Session {
    for (const project of host.projects()) {
        for (const task of project.tasks) {
            const session = task.sessions.find((one) => one.id === id);
            if (session) {
                return session;
            }
        }
    }
    throw new Error(`session ${id} not found`);
}

/** Why nothing is asked on the side of `session`, if nothing is: a helper's terminal is yours. */
function helperRefusal(session: Session): string | null {
    return session.interactive
        ? `session ${session.id} is an interactive helper: what its terminal shows is yours alone`
        : null;
}

/** Why a side question cannot be asked about `session`, if it cannot. */
function refusal(session: Session, question: string): string | null {
    return question.trim() === "" ? "a side question needs words" : helperRefusal(session);
}

/** The last thing said in what `events` hold, by the agent or to it; `null` for nothing yet. */
function lastSaid(events: AgentEvent[]): string | null {
    for (const event of events.toReversed()) {
        if (event.type === "text" || event.type === "user_message") {
            return event.text;
        }
    }
    return null;
}

/** `text` as a Markdown quote, cut short at `QUOTED` characters. */
function quoted(text: string): string {
    const cut = text.length > QUOTED ? `${text.slice(0, QUOTED).trimEnd()}…` : text;
    return cut
        .split("\n")
        .map((line) => `> ${line}`)
        .join("\n");
}

/** What the scripted agent answers about `session`: what was asked, and what was said last. */
function sampleAnswer(host: SideHost, session: Session, earlier: number, question: string) {
    const last = lastSaid(host.history(session.id));
    const said = last === null ? "Nothing has been said there yet." : quoted(last);
    const underWay =
        session.status === "working" || session.status === "waiting"
            ? "\n\nIts last turn is still under way: this is what it said so far."
            : "";
    const before =
        earlier === 0 ? "" : ` and ${earlier} side question${earlier === 1 ? "" : "s"} before it`;
    return `You asked: **${question.trim()}**\n\nThe last thing said in “${session.title}”${before}:\n\n${said}${underWay}`;
}

/** The side turns as what a fork of them holds after the conversation: asked, then answered. */
function asSaid(side: SideTurn[]): AgentEvent[] {
    return side.flatMap((turn): AgentEvent[] => [
        { type: "user_message", text: turn.question },
        { type: "text", text: turn.answer },
    ]);
}

/** What stops each side question being answered now, by its session, as the core's stop does. */
type Stops = Map<number, () => void>;

/** Waits as long as the sample takes to answer, unless the question is stopped first. */
function answerTime(stops: Stops, id: number): Promise<void> {
    return new Promise((done, fail) => {
        const timer = setTimeout(() => {
            stops.delete(id);
            done();
        }, SIDE_ANSWERED);
        stops.set(id, () => {
            clearTimeout(timer);
            stops.delete(id);
            fail(new Error("the side question was stopped"));
        });
    });
}

/** Side questions about the sample sessions, as the core answers, stops and keeps them. */
export function sideApi(
    host: SideHost,
): Pick<Api, "sessionSideQuestion" | "sessionSideKeep" | "sessionSideStop"> {
    const stops: Stops = new Map();
    return {
        sessionSideQuestion: async (id, earlier, question) => {
            const session = sessionOf(host, id);
            const refused = refusal(session, question);
            if (refused !== null) {
                throw new Error(refused);
            }
            await answerTime(stops, id);
            if (question.includes("fail")) {
                throw new Error(
                    "the side question had no answer: the agent ended without one. Ask again, or on another model in Settings → Agents",
                );
            }
            const model = host.settings().side_models?.[session.agent] ?? session.model;
            const answer = sampleAnswer(host, session, earlier.length, question);
            return { answer, agent: session.agent, model };
        },
        sessionSideKeep: async (id, side) => {
            const refused =
                side.length === 0
                    ? "nothing was asked on the side to keep"
                    : helperRefusal(sessionOf(host, id));
            if (refused !== null) {
                throw new Error(refused);
            }
            return host.fork(id, asSaid(side));
        },
        // Nothing being answered, nothing is stopped.
        sessionSideStop: async (id) => stops.get(id)?.(),
    };
}
