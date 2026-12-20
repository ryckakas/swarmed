// The sites agents may open in the tasks' browsers: the lists as Settings groups them, and what
// a site's card says. Pure, so it can be tested.
//
// With the setting on (`browser_sites: "ask"`), an agent's top-level navigation to a site on no
// list waits in the task's browser, and the session that acted in that tab asks the user with a
// card (`SiteAsked.tsx`). The core holds the navigation and decides the session's status; the
// window only shows the question and sends the answer.

import type { BrowserSite, Project, SiteAnswer, SiteChoice } from "./api/types";
import { capitalized, type Words } from "./wording";

/** How long a navigation waits on the user before it fails, as Settings says it. */
export const SITE_WAIT_MINUTES = 5;

/** The setting's name, in the style's words: what Settings shows and "Find a setting" finds. */
export function askSitesLabel(words: Words): string {
    return `Ask before ${words.terms.agents} open a new site`;
}

/** The local network's choice, as Settings shows it and "Find a setting" finds it. */
export const LOCAL_NETWORK_LABEL = "Sites on your local network";

/** The lists' part of Settings, by the name it is shown and found under. */
export const SITE_LISTS_LABEL = "Allowed and refused sites";

/** One list of sites: everywhere's, a repository's own, or a task's. */
export interface SiteScope {
    /** What it is drawn by: `everywhere`, `project-<id>` or `task-<id>`. */
    key: string;
    /** Its name: Everywhere, the repository's or the task's. */
    title: string;
    /** Its sites, by host. */
    sites: BrowserSite[];
}

/** A group of the lists as Settings shows it: everywhere's, or a repository's with its tasks'. */
export interface SiteGroup extends SiteScope {
    /** The lists of the repository's tasks, in the sidebar's order; none for everywhere's. */
    tasks: SiteScope[];
}

/** Where a task is in the tree: its repository's id, its name and its place among the tasks. */
interface TaskPlace {
    projectId: number;
    name: string;
    at: number;
}

/** Every task in the tree by its id, with where it is. */
function taskPlaces(projects: Project[]): Map<number, TaskPlace> {
    const places = new Map<number, TaskPlace>();
    for (const project of projects) {
        project.tasks.forEach((task, at) => {
            places.set(task.id, { projectId: project.id, name: task.name, at });
        });
    }
    return places;
}

function byHost(a: BrowserSite, b: BrowserSite): number {
    return a.host.localeCompare(b.host) || a.id - b.id;
}

/**
 * The lists grouped as Settings shows them: everywhere's first, then each repository in the
 * sidebar's order, its own list and under it each of its tasks'. A task's list goes under its
 * repository as the site names it, else as the tree has the task. A repository or a task the tree
 * no longer has is named by its id, after the rest. Empty lists are left out; each is by host.
 */
export function siteGroups(sites: BrowserSite[], projects: Project[], words: Words): SiteGroup[] {
    const places = taskPlaces(projects);
    const sorted = [...sites].sort(byHost);
    const everywhere = sorted.filter((site) => site.project_id === null && site.task_id === null);
    const groups = new Map<number | null, SiteGroup>();
    const groupOf = (projectId: number | null): SiteGroup => {
        const known = groups.get(projectId);
        if (known) {
            return known;
        }
        const group = { key: `project-${projectId}`, title: "", sites: [], tasks: [] };
        groups.set(projectId, group);
        return group;
    };
    for (const site of sorted) {
        if (site.task_id !== null) {
            const place = places.get(site.task_id);
            const group = groupOf(site.project_id ?? place?.projectId ?? null);
            taskScope(group, site.task_id, place, words).sites.push(site);
        } else if (site.project_id !== null) {
            groupOf(site.project_id).sites.push(site);
        }
    }
    const listed = projects.flatMap((project) => {
        const group = groups.get(project.id);
        return group ? [{ ...group, title: project.name }] : [];
    });
    const known = new Set(projects.map((project) => project.id));
    const unknown = [...groups.entries()]
        .filter(([id]) => id === null || !known.has(id))
        .sort(([a], [b]) => (a ?? Number.MAX_SAFE_INTEGER) - (b ?? Number.MAX_SAFE_INTEGER))
        .map(([id, group]) => ({ ...group, title: unknownTitle(id, words) }));
    const first: SiteGroup[] =
        everywhere.length === 0
            ? []
            : [{ key: "everywhere", title: "Everywhere", sites: everywhere, tasks: [] }];
    return [...first, ...listed, ...unknown].map((group) => ({
        ...group,
        tasks: [...group.tasks].sort((a, b) => taskOrder(a, b, places)),
    }));
}

/** The list of task `taskId` in `group`, made there if it is not yet. */
function taskScope(
    group: SiteGroup,
    taskId: number,
    place: TaskPlace | undefined,
    words: Words,
): SiteScope {
    const key = `task-${taskId}`;
    const known = group.tasks.find((scope) => scope.key === key);
    if (known) {
        return known;
    }
    const title = place?.name ?? `${capitalized(words.terms.task)} ${taskId}`;
    const scope = { key, title, sites: [] };
    group.tasks.push(scope);
    return scope;
}

/** Tasks the tree has in its order, then those it no longer has, by id. */
function taskOrder(a: SiteScope, b: SiteScope, places: Map<number, TaskPlace>): number {
    const idOf = (scope: SiteScope) => Number(scope.key.slice("task-".length));
    const at = (scope: SiteScope) => places.get(idOf(scope))?.at ?? Number.MAX_SAFE_INTEGER;
    return at(a) - at(b) || idOf(a) - idOf(b);
}

/** A repository the tree no longer has, by its id; tasks with none known, together. */
function unknownTitle(id: number | null, words: Words): string {
    return id === null
        ? `Other ${words.terms.tasks}`
        : `${capitalized(words.terms.repository)} ${id}`;
}

/** What a site's card says once it is answered, in a line where it was asked. */
export function siteAnswerSaid(host: string, answer: SiteAnswer, words: Words): string {
    const { task, repository } = words.terms;
    switch (answer) {
        case "once":
            return `You allowed ${host} once.`;
        case "task":
            return `You allowed ${host} for this ${task}.`;
        case "repository":
            return `You allowed ${host} for this ${repository}.`;
        case "everywhere":
            return `You allowed ${host} everywhere.`;
        case "refused":
            return `You refused ${host}: the page did not open.`;
        case "not_answered":
            return `${host} was not answered in time: the page did not open.`;
        case "gone":
            return `${host} is no longer asked about: the navigation went before it was answered.`;
        case "nobody_to_ask":
            return `${host} did not open: the command line runs this session, so nobody could be asked.`;
        case "setting_off":
            return `${host} opened: asking before ${words.terms.agents} open a new site was turned off.`;
        default:
            return `${host} was answered.`;
    }
}

/** What each of a card's answers says on its button, and while it is sent. */
export function siteChoiceSaid(
    choice: SiteChoice,
    words: Words,
): { label: string; sending: string } {
    const { task, repository } = words.terms;
    switch (choice) {
        case "once":
            return { label: "Allow once", sending: "Allowing…" };
        case "task":
            return { label: `For this ${task}`, sending: "Allowing…" };
        case "repository":
            return { label: `For this ${repository}`, sending: "Allowing…" };
        case "everywhere":
            return { label: "Everywhere", sending: "Allowing…" };
        default:
            return { label: "Refuse", sending: "Refusing…" };
    }
}
