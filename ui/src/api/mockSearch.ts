import type { AgentEvent, Project, SearchHit, Session } from "./types";

// Finding a sample conversation again by what was said in it, by the rules of the core's
// `search.rs`: the words as they are typed, in any case, in what the user and the agents said,
// closed sessions included, one hit for each session with the newest place. Sample events have no
// time, so the sessions stand in the order in which they were last active.

/** How many sessions a search returns at most, and how much stands around a match, as the core's. */
const MAX_SESSIONS = 40;
const AROUND = 60;

/** What a sample search looks through. */
export interface SaidPlaces {
    projects: Project[];
    /** A task's closed sessions. */
    closed(taskId: number): Session[];
    /** What happened in a session. */
    events(sessionId: number): AgentEvent[];
}

interface Said {
    text: string;
    byUser: boolean;
}

/**
 * What was said in `session`, oldest first. A session is called by its first message, which most
 * sample conversations lack: there its title stands for that.
 */
function saidIn(session: Session, events: AgentEvent[]): Said[] {
    const said = events.flatMap((event): Said[] =>
        event.type === "user_message" || event.type === "text"
            ? [{ text: event.text, byUser: event.type === "user_message" }]
            : [],
    );
    return said.length > 0 ? said : [{ text: session.title, byUser: true }];
}

/** `text` around the first place `wanted` stands in it, on one line; `null` where it does not. */
function snippetOf(text: string, wanted: string): string | null {
    const at = text.toLowerCase().indexOf(wanted);
    if (at === -1) {
        return null;
    }
    const from = Math.max(0, at - AROUND);
    const to = Math.min(text.length, at + wanted.length + AROUND);
    const line = text.slice(from, to).split(/\s+/).filter(Boolean).join(" ");
    return `${from > 0 ? "…" : ""}${line}${to < text.length ? "…" : ""}`;
}

/** The sample sessions in which `query` was said. */
export function sampleSearch(query: string, places: SaidPlaces): SearchHit[] {
    const wanted = query.trim().toLowerCase();
    if (wanted === "") {
        return [];
    }
    const listed = places.projects.flatMap((project) =>
        project.tasks.flatMap((task) => [
            ...task.sessions.map((session) => ({ project, task, session, closed: false })),
            ...places.closed(task.id).map((session) => ({ project, task, session, closed: true })),
        ]),
    );
    return listed
        .toSorted((one, other) => other.session.active_at - one.session.active_at)
        .flatMap(({ project, task, session, closed }): SearchHit[] => {
            const found = saidIn(session, places.events(session.id)).flatMap(({ text, byUser }) => {
                const snippet = snippetOf(text, wanted);
                return snippet === null ? [] : [{ snippet, byUser }];
            });
            const newest = found.at(-1);
            return newest === undefined
                ? []
                : [
                      {
                          session_id: session.id,
                          title: session.title,
                          project: project.name,
                          task: task.name,
                          closed,
                          snippet: newest.snippet,
                          by_user: newest.byUser,
                          matches: found.length,
                      },
                  ];
        })
        .slice(0, MAX_SESSIONS);
}
