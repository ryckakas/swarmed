// Watches: a prompt started when something happens on GitHub (`watches.rs` in the core). Pure, so
// it can be tested; the list and the editor only act on it.
//
// A watch looks at one repository for failed workflow runs, new issues or new pull requests, and
// starts the user's prompt for each that appears after it was made: in a session, a new session
// of a task, or a new task, all within that repository. The Swarmed that keeps house asks the
// user's own `gh` every few minutes; the window only shows what the core says of it
// (`lookingForSaid`, `lookSaid`, `runSaid`) and builds what the editor sends (`watchOf`),
// refusing in the form what the core would refuse (`watchFormProblem`).
//
// The prompt may hold places to fill in, `{{issue.title}}` and the like, each kind its own
// (`PLACES`). The agent is told them filled in, GitHub's words marked as data; the conversation
// records the prompt as written, places and all. A message a watch sent carries `watched`
// (`AgentEvent`'s `user_message`): the transcript says so over it (`watchedSaid`), with its
// title as plain text only, never Markdown, since anyone on GitHub writes it. ↑ in the message
// box passes over it, and it wakes no snoozed session.

import type {
    NewWatch,
    Project,
    ScheduleTarget,
    SessionSetup,
    Watch,
    Watched,
    WatchedKind,
    WatchFor,
    WatchRun,
} from "./api/types";
import { repositoriesOf } from "./chats";
import { type Choice, sessionChoices, taskChoices, type Where, whenSaid } from "./schedules";
import { type Words, wordsFor } from "./wording";

/** How many runs an hour a watch may start unless the user says, as the core has it. */
export const PER_HOUR = 3;

/** The most runs an hour a watch may be let start, as the core allows. */
export const MOST_PER_HOUR = 20;

/** What a watch looks for: the kinds of `WatchFor`. */
export type WatchKind = WatchFor["kind"];

/** The places each kind of watch fills in, as the core has them (`filling.rs`). */
export const PLACES: Record<WatchKind, string[]> = {
    failed_runs: ["run.name", "run.workflow", "run.branch", "run.url"],
    issues: ["issue.number", "issue.title", "issue.body", "issue.author", "issue.url"],
    pulls: ["pull.number", "pull.title", "pull.body", "pull.author", "pull.branch", "pull.url"],
};

/** Each kind as the editor offers it. */
export const KIND_CHOICES: Choice[] = [
    ["failed_runs", "Failed workflow runs"],
    ["issues", "New issues"],
    ["pulls", "New pull requests"],
];

/** `place` as it is written in a prompt: `{{issue.title}}`. */
export function placeWritten(place: string): string {
    return `{{${place}}}`;
}

/** A name a watch was given, if it is more than blank. */
function given(name: string | null | undefined): string | null {
    const trimmed = name?.trim() ?? "";
    return trimmed === "" ? null : trimmed;
}

/** What a watch looks for, in words, as the core says it: "Failed runs of CI on main". */
export function lookingForSaid(looksFor: WatchFor): string {
    switch (looksFor.kind) {
        case "failed_runs": {
            const branch = given(looksFor.branch);
            const workflow = given(looksFor.workflow);
            const of = workflow === null ? "" : ` of ${workflow}`;
            const on = branch === null ? " on branches no task is on" : ` on ${branch}`;
            return `Failed runs${of}${on}`;
        }
        case "issues": {
            const label = given(looksFor.label);
            return label === null ? "New issues" : `${ISSUES_LABELLED} ${label}`;
        }
        case "pulls":
            return looksFor.not_mine === true
                ? "New pull requests, not yours"
                : "New pull requests";
    }
}

/** What a watch on issues with a label says before the label it looks for. */
export const ISSUES_LABELLED = "New issues labelled";

/** The label a watch on issues looks for, if it looks for one. */
export function labelLookedFor(looksFor: WatchFor): string | null {
    return looksFor.kind === "issues" ? given(looksFor.label) : null;
}

/**
 * A prompt cut where its places are, in order, to draw each place apart: read as the core reads
 * them (`placesIn`), from each `{{` to the first `}}` after it, each part as written.
 */
export function promptParts(prompt: string): { text: string; place: boolean }[] {
    const parts: { text: string; place: boolean }[] = [];
    let from = 0;
    for (;;) {
        const open = prompt.indexOf("{{", from);
        const close = open === -1 ? -1 : prompt.indexOf("}}", open + 2);
        if (close === -1) {
            const rest = prompt.slice(from);
            return rest === "" ? parts : [...parts, { text: rest, place: false }];
        }
        if (open > from) {
            parts.push({ text: prompt.slice(from, open), place: false });
        }
        parts.push({ text: prompt.slice(open, close + 2), place: true });
        from = close + 2;
    }
}

/** What a watch saw, by its number: "issue #12", "failed run 9876543". */
export function itemSaid(kind: WatchedKind, number: number): string {
    switch (kind) {
        case "run":
            return `failed run ${number}`;
        case "issue":
            return `issue #${number}`;
        case "pull":
            return `pull request #${number}`;
        case "other":
            return `item ${number}`;
    }
}

/**
 * What the transcript says over a message a watch sent, or the queue over one that waits (by
 * `lead`): what it saw, and its title as GitHub has it. The caller draws it as plain text only.
 */
export function watchedSaid(watched: Watched, lead = "Started by a watch"): string {
    const title = watched.title.trim();
    const item = itemSaid(watched.kind, watched.number);
    return title === "" ? `${lead}: ${item}` : `${lead}: ${item}, ${title}`;
}

/** How a watch's last look went, as seen from `now`: "Looked today 10:05: Nothing new". */
export function lookSaid(watch: Watch, now: Date): string {
    if (watch.looked_at === null && watch.look === null) {
        return "Not looked yet: its first look takes stock, and starts nothing";
    }
    const when = watch.looked_at === null ? "Looked" : `Looked ${whenSaid(watch.looked_at, now)}`;
    return watch.look === null ? when : `${when}: ${watch.look}`;
}

/**
 * One run a watch started, in words, with the title GitHub gives its item: "issue #12, Crash on
 * load, today 10:05: Started task issue-12".
 */
export function runSaid(run: WatchRun, now: Date): string {
    const { item, title } = startedParts(run, now);
    const named = [item === null ? null : itemSaid(run.kind, run.number), title];
    const said = [...named.filter((part) => part !== null), whenSaid(run.at, now)].join(", ");
    return `${said}: ${run.went}`;
}

/** An item a watch saw, by its number as its row shows it: "#12", "run 9876543". */
function itemNumber(kind: WatchedKind, number: number): string {
    switch (kind) {
        case "issue":
        case "pull":
            return `#${number}`;
        case "run":
            return `run ${number}`;
        case "other":
            return `item ${number}`;
    }
}

/**
 * What a watch's row shows of a run it started: the item by its number and its title as GitHub
 * has it (plain text only), each `null` where there is none, as for a note of what a look passed
 * over (number 0); and when, with how it went: "yesterday 18:01 · Started task issue-57".
 */
export function startedParts(
    run: WatchRun,
    now: Date,
): { item: string | null; title: string | null; said: string } {
    const title = run.title.trim();
    return {
        item: run.number === 0 ? null : itemNumber(run.kind, run.number),
        title: title === "" ? null : title,
        said: `${whenSaid(run.at, now)} · ${run.went}`,
    };
}

/**
 * The places written in `prompt`, each trimmed, read exactly as the core reads them
 * (`places_in` in `filling.rs`): from each `{{` to the first `}}` after it, whatever is between.
 */
export function placesIn(prompt: string): string[] {
    const found: string[] = [];
    let from = 0;
    for (;;) {
        const open = prompt.indexOf("{{", from);
        const close = open === -1 ? -1 : prompt.indexOf("}}", open + 2);
        if (close === -1) {
            return found;
        }
        found.push(prompt.slice(open + 2, close).trim());
        from = close + 2;
    }
}

/** The places in `prompt` a watch for `kind` cannot fill in, each once, as written. */
export function unknownPlaces(prompt: string, kind: WatchKind): string[] {
    const known = PLACES[kind];
    const found = placesIn(prompt);
    return [...new Set(found.filter((place) => !known.includes(place)))].map(placeWritten);
}

/**
 * `text` with `place` written in where the selection from `start` to `end` was, and where the
 * caret goes after it.
 */
export function withPlace(
    text: string,
    place: string,
    start: number,
    end: number,
): { text: string; at: number } {
    const written = placeWritten(place);
    const from = Math.max(0, Math.min(start, text.length));
    const to = Math.max(from, Math.min(end, text.length));
    return { text: text.slice(0, from) + written + text.slice(to), at: from + written.length };
}

/** A watch as the editor holds it while it is written: every field, used or not. */
export interface WatchForm {
    projectId: number | null;
    kind: WatchKind;
    branch: string;
    workflow: string;
    label: string;
    notMine: boolean;
    prompt: string;
    where: Where;
    sessionId: number | null;
    taskId: number | null;
    start: SessionSetup;
    /** How many runs an hour, as typed. */
    perHour: string;
}

/** The repository's open tasks, in the tree's order: those a watch can go into. */
function openTasksOf(projects: Project[], projectId: number | null) {
    const project = projects.find((one) => one.id === projectId);
    return project === undefined ? [] : project.tasks.filter((task) => !task.archived);
}

/**
 * A form for a new watch: on the repository of the session on screen, or the first one, sent
 * into that session; with none of it on screen, into a new task each time.
 */
export function newWatchForm(
    projects: Project[],
    selected: number | null,
    start: SessionSetup,
): WatchForm {
    const repositories = repositoriesOf(projects);
    const home = repositories.find((project) =>
        project.tasks.some((task) => task.sessions.some((session) => session.id === selected)),
    );
    const projectId = home?.id ?? repositories[0]?.id ?? null;
    const task = openTasksOf(projects, projectId)[0];
    return {
        projectId,
        kind: "issues",
        branch: "",
        workflow: "",
        label: "",
        notMine: false,
        prompt: "",
        where: home ? "session" : "new_task",
        sessionId: home ? selected : null,
        taskId: task?.id ?? null,
        start,
        perHour: String(PER_HOUR),
    };
}

/** The form for changing `watch`, every field it does not use as `blank` has it. */
export function watchFormOf(watch: NewWatch, blank: WatchForm): WatchForm {
    const looks = watch.looks_for;
    const fields: Partial<WatchForm> = {
        kind: looks.kind,
        branch: looks.kind === "failed_runs" ? (looks.branch ?? "") : "",
        workflow: looks.kind === "failed_runs" ? (looks.workflow ?? "") : "",
        label: looks.kind === "issues" ? (looks.label ?? "") : "",
        notMine: looks.kind === "pulls" && looks.not_mine === true,
    };
    return {
        ...blank,
        ...fields,
        projectId: watch.project_id,
        prompt: watch.prompt,
        perHour: String(watch.per_hour),
        ...targetFields(watch.target),
    };
}

function targetFields(target: ScheduleTarget): Partial<WatchForm> {
    switch (target.kind) {
        case "session":
            return { where: "session", sessionId: target.session_id };
        case "new_session":
            return { where: "new_session", taskId: target.task_id, start: target.start };
        case "new_task":
            return { where: "new_task", start: target.start };
    }
}

/**
 * The form on repository `projectId`: a session or a task of another one is let go, since a
 * watch sends only within its own repository.
 */
export function withRepository(form: WatchForm, projectId: number, projects: Project[]): WatchForm {
    const tasks = openTasksOf(projects, projectId);
    const sessionHere = tasks.some((task) =>
        task.sessions.some((one) => one.id === form.sessionId),
    );
    const taskHere = tasks.some((task) => task.id === form.taskId);
    return {
        ...form,
        projectId,
        sessionId: sessionHere ? form.sessionId : null,
        taskId: taskHere ? form.taskId : (tasks[0]?.id ?? null),
    };
}

/** How many runs an hour the form says, if it is a whole number the core takes. */
function perHourOf(form: WatchForm): number | null {
    const typed = form.perHour.trim();
    const count = Number(typed);
    const fits = typed !== "" && Number.isInteger(count);
    return fits && count >= 1 && count <= MOST_PER_HOUR ? count : null;
}

/** What is wrong with where the form sends, as `watchFormProblem` says it; `null` if nothing. */
function whereProblem(form: WatchForm, words: Words): string | null {
    switch (form.where) {
        case "session":
            return form.sessionId === null ? `Choose the ${words.session} to send it to.` : null;
        case "new_session":
            return form.taskId === null ? `Choose the ${words.terms.task} to start it in.` : null;
        case "new_task":
            return null;
    }
}

/**
 * What stops the form from being saved, as the core would refuse it: no repository, no prompt,
 * a place its kind lacks, a limit outside 1 to 20 runs an hour, or nowhere to go. `null` when
 * it can be saved.
 */
export function watchFormProblem(form: WatchForm, words: Words = wordsFor("plain")): string | null {
    const { repository, prompt } = words.terms;
    if (form.projectId === null) {
        return `Choose the ${repository} to watch.`;
    }
    if (form.prompt.trim() === "") {
        return `Write the ${prompt} to start.`;
    }
    const [unknown] = unknownPlaces(form.prompt, form.kind);
    if (unknown !== undefined) {
        const known = PLACES[form.kind].map(placeWritten).join(", ");
        return `${unknown} is not a place this watch fills in: use ${known}.`;
    }
    if (perHourOf(form) === null) {
        return `A watch starts 1 to ${MOST_PER_HOUR} runs an hour, in whole runs.`;
    }
    return whereProblem(form, words);
}

/** What the form looks for; its fields are as `watchFormProblem` lets through. */
function looksForOf(form: WatchForm): WatchFor {
    switch (form.kind) {
        case "failed_runs":
            return {
                kind: "failed_runs",
                branch: given(form.branch),
                workflow: given(form.workflow),
            };
        case "issues":
            return { kind: "issues", label: given(form.label) };
        case "pulls":
            return { kind: "pulls", not_mine: form.notMine };
    }
}

/** Where the form sends, within its repository. */
function targetOf(form: WatchForm): ScheduleTarget {
    switch (form.where) {
        case "session":
            return { kind: "session", session_id: form.sessionId ?? 0 };
        case "new_session":
            return { kind: "new_session", task_id: form.taskId ?? 0, start: form.start };
        case "new_task":
            return { kind: "new_task", project_id: form.projectId ?? 0, start: form.start };
    }
}

/** The watch the form says, to save: check it with `watchFormProblem` first. */
export function watchOf(form: WatchForm): NewWatch {
    return {
        project_id: form.projectId ?? 0,
        looks_for: looksForOf(form),
        prompt: form.prompt.trim(),
        target: targetOf(form),
        per_hour: perHourOf(form) ?? PER_HOUR,
    };
}

/** The repository's open sessions a watch can send into, as the editor's menu lists them. */
export function repositorySessionChoices(
    projects: Project[],
    projectId: number | null,
    untitled: string,
    kept: Choice | null = null,
): Choice[] {
    const home = projects.filter((project) => project.id === projectId);
    return sessionChoices(home, untitled, kept);
}

/** The repository's open tasks a watch can start a session in. */
export function repositoryTaskChoices(
    projects: Project[],
    projectId: number | null,
    kept: Choice | null = null,
): Choice[] {
    const home = projects.filter((project) => project.id === projectId);
    return taskChoices(home, kept);
}

/**
 * The choice that keeps a watch's own session or task in the editor's menu, named as the core
 * names it, for when it is no longer among the open ones; `null` for a new watch.
 */
export function keptWatchChoice(watch: Watch | null, where: Where): Choice | null {
    if (watch === null || watch.target.kind !== where || where === "new_task") {
        return null;
    }
    const id = watch.target.kind === "session" ? watch.target.session_id : null;
    const task = watch.target.kind === "new_session" ? watch.target.task_id : null;
    return [String(id ?? task ?? ""), watch.where];
}

/** What the watch editor is asked to open on: a watch to change, or a new one. */
export interface WatchAsk {
    /** The watch to change; `null` for a new one. */
    editing: Watch | null;
}
