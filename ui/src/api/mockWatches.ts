import { lookingForSaid, MOST_PER_HOUR, PLACES, unknownPlaces } from "../watches";
import type { Api } from "./client";
import { pausedForPlace, pauseOf, placeOf } from "./mockSchedules";
import type { AgentEvent, NewWatch, Project, ScheduleTarget, Watch, Watched } from "./types";

// The sample's watches, kept as the core keeps them (`watches.rs`). There is no GitHub here, so
// they never look: each keeps the look the sample gives it. What the core refuses is refused
// here too, with its words, and every change is told on session 0 as `config_changed` of kind
// `watch`. A watch resumed takes stock again, as the core's does. Why one is paused and how a
// run went are kept as words and as kinds, and where it goes as words and in parts.

/** What the watches need of the sample agent. */
export interface WatchHost {
    projects(): Project[];
    /** Whether session `id` is open in a task, closed, or not there at all. */
    sessionState(id: number): "open" | "closed" | "gone";
    /** Tells every window something that belongs to no session. */
    announce(event: AgentEvent): void;
}

const MINUTE = 60;
const DAY = 24 * 60 * MINUTE;

const TOOK_STOCK = "Took stock: what is there now starts nothing";

/** The sample task a watch started, and its session. */
export const SAMPLE_WATCHED_TASK = { id: 9, name: "issue-57", session: 15 };

/** What the sample watch saw, which started `SAMPLE_WATCHED_TASK`. */
export const SAMPLE_WATCHED: Watched = {
    watch: 1,
    kind: "issue",
    number: 57,
    url: "https://github.com/you/bonsai-lint/issues/57",
    title: "no-unused crashes on an empty file",
};

/** The prompt the sample watch starts, as the user wrote it. */
export const SAMPLE_WATCH_PROMPT =
    "Reproduce {{issue.title}} with a failing test, then fix it.\n\n{{issue.body}}";

const seconds = (ms: number) => Math.floor(ms / 1000);

const CLAUDE_AUTO = { agent: null, model: null, supervision: "auto", effort: null } as const;

/**
 * What the sample holds as the window opens: a watch on bonsai-lint's issues labelled `bug`,
 * which started one task (`issue-57`) yesterday and found nothing new since; and one on
 * storefront's failed runs on main, paused by the user.
 */
export function sampleWatches(projects: Project[], now: Date): Watch[] {
    const loaded = seconds(now.getTime());
    const bugs: NewWatch = {
        project_id: 2,
        looks_for: { kind: "issues", label: "bug" },
        prompt: SAMPLE_WATCH_PROMPT,
        target: { kind: "new_task", project_id: 2, start: CLAUDE_AUTO },
        per_hour: 3,
    };
    const failed: NewWatch = {
        project_id: 1,
        looks_for: { kind: "failed_runs", branch: "main", workflow: "CI" },
        prompt: "{{run.name}} failed on main: {{run.url}}. Find out why and tell me.",
        target: { kind: "new_session", task_id: 2, start: CLAUDE_AUTO },
        per_hour: 2,
    };
    return [
        {
            ...bugs,
            id: 1,
            project: "bonsai-lint",
            ...placeOf(bugs.target, projects),
            paused: null,
            paused_kind: null,
            looked_at: loaded - 3 * MINUTE,
            look: "Nothing new",
            started: [
                {
                    at: loaded - DAY,
                    kind: SAMPLE_WATCHED.kind,
                    number: SAMPLE_WATCHED.number,
                    title: SAMPLE_WATCHED.title,
                    url: SAMPLE_WATCHED.url,
                    went: `Started task ${SAMPLE_WATCHED_TASK.name}`,
                    went_kind: "started_task",
                    session_id: SAMPLE_WATCHED_TASK.session,
                    task_id: SAMPLE_WATCHED_TASK.id,
                },
            ],
            created_at: loaded - 7 * DAY,
        },
        {
            ...failed,
            id: 2,
            project: "storefront",
            ...placeOf(failed.target, projects),
            paused: pauseOf("by_you").why,
            paused_kind: "by_you",
            looked_at: loaded - 2 * DAY,
            look: "Nothing new",
            started: [],
            created_at: loaded - 20 * DAY,
        },
    ];
}

/** Whether `target` is within repository `projectId`, as the core checks a watch's place. */
function within(target: ScheduleTarget, projectId: number, projects: Project[]): boolean {
    const project = projects.find((one) => one.id === projectId);
    const tasks = project?.tasks.filter((task) => !task.archived) ?? [];
    switch (target.kind) {
        case "session":
            return tasks.some((task) => task.sessions.some((one) => one.id === target.session_id));
        case "new_session":
            return tasks.some((task) => task.id === target.task_id);
        case "new_task":
            return target.project_id === projectId;
    }
}

/** What the core refuses of a watch, in its words; `null` if nothing. */
export function watchRefusal(watch: NewWatch, host: WatchHost): string | null {
    if (watch.prompt.trim() === "") {
        return "the prompt is empty: write what to send";
    }
    const [unknown] = unknownPlaces(watch.prompt, watch.looks_for.kind);
    if (unknown !== undefined) {
        const known = PLACES[watch.looks_for.kind].map((place) => `{{${place}}}`).join(", ");
        return `\`${unknown}\` is not a place this watch can fill in: use ${known}`;
    }
    const { per_hour: perHour } = watch;
    if (!(Number.isInteger(perHour) && perHour >= 1 && perHour <= MOST_PER_HOUR)) {
        return `a watch starts 1 to ${MOST_PER_HOUR} runs an hour, not ${perHour}`;
    }
    const projects = host.projects();
    const repository = projects.find((one) => one.id === watch.project_id && !one.chats);
    if (repository === undefined) {
        return `repository ${watch.project_id} is not there any more: choose where it goes again`;
    }
    const { target } = watch;
    if (target.kind === "session" && host.sessionState(target.session_id) === "closed") {
        return `session ${target.session_id} is closed`;
    }
    if (!within(target, watch.project_id, projects)) {
        return "a watch sends only within the repository it looks at";
    }
    return null;
}

/** The watches. */
export class MockWatches {
    private watches: Watch[];
    private nextId = 100;
    private readonly host: WatchHost;

    constructor(host: WatchHost) {
        this.host = host;
        this.watches = sampleWatches(host.projects(), new Date());
    }

    list(): Watch[] {
        return structuredClone(this.watches);
    }

    add(made: NewWatch): Watch[] {
        this.refuse(made);
        const now = seconds(Date.now());
        this.watches.push({
            ...made,
            id: this.nextId++,
            project: this.projectName(made.project_id),
            ...placeOf(made.target, this.host.projects()),
            paused: null,
            paused_kind: null,
            looked_at: null,
            look: null,
            started: [],
            created_at: now,
        });
        return this.changed();
    }

    /**
     * Changes a watch. One that looks for something else now, or at another repository, takes
     * stock again; a pause Swarmed made for its place is taken off by an edit that sends it
     * elsewhere, as the core does.
     */
    edit(id: number, made: NewWatch): Watch[] {
        const watch = this.found(id);
        this.refuse(made);
        const restock =
            lookingForSaid(made.looks_for) !== lookingForSaid(watch.looks_for) ||
            made.project_id !== watch.project_id;
        const moved = JSON.stringify(made.target) !== JSON.stringify(watch.target);
        const unpause = moved && pausedForPlace(watch.paused_kind);
        Object.assign(watch, made, {
            project: this.projectName(made.project_id),
            ...placeOf(made.target, this.host.projects()),
            paused: unpause ? null : watch.paused,
            paused_kind: unpause ? null : watch.paused_kind,
        });
        if (restock) {
            watch.looked_at = null;
            watch.look = null;
        }
        return this.changed();
    }

    /** Pauses a watch, or lets a paused one look again: it takes stock first, as the core does. */
    pause(id: number, paused: boolean): Watch[] {
        const watch = this.found(id);
        if (paused) {
            const byYou = pauseOf("by_you");
            watch.paused = byYou.why;
            watch.paused_kind = byYou.kind;
        } else if (watch.paused !== null) {
            const target = watch.target;
            if (target.kind === "session" && this.host.sessionState(target.session_id) !== "open") {
                throw new Error(`session ${target.session_id} is closed`);
            }
            watch.paused = null;
            watch.paused_kind = null;
            watch.looked_at = seconds(Date.now());
            watch.look = TOOK_STOCK;
        } else {
            return this.list();
        }
        return this.changed();
    }

    remove(id: number): Watch[] {
        this.found(id);
        this.watches = this.watches.filter((one) => one.id !== id);
        return this.changed();
    }

    private projectName(id: number): string {
        return this.host.projects().find((one) => one.id === id)?.name ?? "";
    }

    private found(id: number): Watch {
        const watch = this.watches.find((one) => one.id === id);
        if (!watch) {
            throw new Error(`watch ${id} not found: list the watches to see which there are`);
        }
        return watch;
    }

    private refuse(made: NewWatch) {
        const why = watchRefusal(made, this.host);
        if (why !== null) {
            throw new Error(why);
        }
    }

    /** Tells every window the watches changed; the list, for whoever changed them. */
    private changed(): Watch[] {
        this.host.announce({ type: "config_changed", kind: "watch" });
        return this.list();
    }
}

/** The watch calls, on the sample's watches. */
export function watchesApi(
    watches: MockWatches,
): Pick<Api, "watches" | "watchAdd" | "watchEdit" | "watchPause" | "watchRemove"> {
    return {
        watches: async () => watches.list(),
        watchAdd: async (watch) => watches.add(watch),
        watchEdit: async (id, watch) => watches.edit(id, watch),
        watchPause: async (id, paused) => watches.pause(id, paused),
        watchRemove: async (id) => watches.remove(id),
    };
}
