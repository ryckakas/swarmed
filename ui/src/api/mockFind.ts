import type { Found, Project, Session, Task } from "./types";

// Going to a repository, task or session by what it is called, as the core's `find.rs` does,
// over the sample tree and its closed sessions: the same rules, so that the palette is checked
// in `pnpm dev` against what the app will answer.

/**
 * Branches the worktrees of sample tasks were on, by the task's name, that are gone since: the
 * task panel no longer lists them, which lists only branches still there, but a find still
 * goes by them, as the core's does by every branch it saw.
 */
export const SAMPLE_BRANCHES: Record<string, string[]> = {
    "rule-engine": ["you/rule-engine-spike"],
};

/** How many places a find returns at most, as the core's. */
const MAX_FOUND = 50;

/** What a sample find looks through. */
export interface FindPlaces {
    projects: Project[];
    /** A task's closed sessions. */
    closed(taskId: number): Session[];
    /** The branches a task's worktree was seen on, other than its own. */
    seen(task: Task): string[];
}

/** Whether every word stands in `own` or `around`, and at least one in `own`. */
function hit(words: string[], own: string[], around: string[]): boolean {
    const inOwn = (word: string) => own.some((field) => field.includes(word));
    const inAround = (word: string) => around.some((field) => field.includes(word));
    return words.some(inOwn) && words.every((word) => inOwn(word) || inAround(word));
}

/** A task with what it is called, in lower case, and where it is. */
interface TaskPlace {
    project: Project;
    task: Task;
    /** Its own branch, then those its worktree was seen on; none for a chat. */
    branches: string[];
    own: string[];
    around: string[];
}

function placeOf(project: Project, task: Task, seen: string[]): TaskPlace {
    const branches = [...new Set([task.branch, ...seen].filter((branch) => branch !== ""))];
    const { pull, issue } = task;
    const own = [
        task.name,
        ...branches,
        ...(pull ? [`#${pull.number}`, pull.title] : []),
        ...(issue === null ? [] : [`#${issue}`]),
    ];
    return {
        project,
        task,
        branches,
        own: own.map((field) => field.toLowerCase()),
        around: [project.name.toLowerCase()],
    };
}

/** The first of a task's branches a word stands in, else its own; `null` for none. */
function branchNamed(branches: string[], words: string[]): string | null {
    const named = branches.find((branch) =>
        words.some((word) => branch.toLowerCase().includes(word)),
    );
    return named ?? branches[0] ?? null;
}

/** A session of a task, open or closed. */
interface Listed {
    session: Session;
    closed: boolean;
}

/** Task `place` found, or its session `session`, closed or not. */
function foundIn(place: TaskPlace, words: string[], session: Listed | null): Found {
    const { project, task } = place;
    return {
        kind: session ? "session" : "task",
        project: project.name,
        chats: project.chats,
        task: task.name,
        session_id: session?.session.id ?? null,
        title: session?.session.title ?? task.name,
        branch: branchNamed(place.branches, words),
        pull: task.pull?.number ?? null,
        pull_title: task.pull?.title ?? null,
        issue: task.issue,
        put_away: task.done_at !== null,
        closed: session?.closed ?? false,
    };
}

function projectFound(project: Project): Found {
    return {
        kind: "project",
        project: project.name,
        chats: project.chats,
        task: null,
        session_id: null,
        title: project.name,
        branch: null,
        pull: null,
        pull_title: null,
        issue: null,
        put_away: false,
        closed: false,
    };
}

/**
 * Where session `one` stands against `other` in the core's order, `pinned DESC, position, id`:
 * below zero for before. The mock keeps no position; it makes sessions in the order of their ids.
 */
function sessionOrder(one: Session, other: Session): number {
    return Number(other.pinned) - Number(one.pinned) || one.id - other.id;
}

/**
 * A task's sessions in the core's order: the open ones as the sidebar lists them, and each
 * closed one where it stands among them. A closed interactive helper is left out, as the core
 * leaves it: it cannot be reopened, so it cannot be gone to.
 */
function inSessionOrder(open: Session[], closed: Session[]): Listed[] {
    const rest = closed.filter((session) => !session.interactive).sort(sessionOrder);
    const listed: Listed[] = [];
    for (const session of open) {
        const after = rest.findIndex((one) => sessionOrder(one, session) > 0);
        const before = rest.splice(0, after === -1 ? rest.length : after);
        listed.push(...before.map((one) => ({ session: one, closed: true })));
        listed.push({ session, closed: false });
    }
    return [...listed, ...rest.map((session) => ({ session, closed: true }))];
}

/** Those of a task's sessions, open or closed, that `words` find by their title. */
function sessionsFound(place: TaskPlace, closed: Session[], words: string[]): Found[] {
    const around = [...place.own, ...place.around];
    return inSessionOrder(place.task.sessions, closed)
        .filter(({ session }) => hit(words, [session.title.toLowerCase()], around))
        .map((one) => foundIn(place, words, one));
}

/**
 * The sample's repositories, tasks and sessions that `text` names, as the core's find has them:
 * every word, in any case, in what a place is called or in the places it is in, and at least
 * one in what it is called; removed tasks, the home of the chats and closed interactive helpers
 * never found; open places first, then put-away tasks and closed sessions; at most fifty.
 */
export function sampleFind(text: string, places: FindPlaces): Found[] {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length === 0) {
        return [];
    }
    const tasks = places.projects.flatMap((project) =>
        project.tasks
            .filter((task) => !task.archived)
            .map((task) => placeOf(project, task, places.seen(task))),
    );
    const found = [
        ...places.projects
            .filter((project) => !project.chats)
            .filter((project) => hit(words, [project.name.toLowerCase()], []))
            .map(projectFound),
        ...tasks
            .filter((place) => hit(words, place.own, place.around))
            .map((place) => foundIn(place, words, null)),
        ...tasks.flatMap((place) => sessionsFound(place, places.closed(place.task.id), words)),
    ];
    const open = found.filter((one) => !(one.put_away || one.closed));
    const rest = found.filter((one) => one.put_away || one.closed);
    return [...open, ...rest].slice(0, MAX_FOUND);
}
