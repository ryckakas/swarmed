import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { sampleProjects } from "../api/mock";
import type { Project } from "../api/types";
import { inSidebarOrder } from "../chats";
import { useStore } from "../store";
import { wordsFor } from "../wording";
import { FullWindowOffered } from "./Menu";
import { TaskList } from "./TaskList";

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };

/** The list as it is drawn for `projects`, as markup. */
function drawn(projects: Project[]): string {
    initial.projects = projects;
    return renderToStaticMarkup(createElement(TaskList));
}

/** The rows' titles and names, from the top down. */
function names(html: string): string[] {
    const found = html.matchAll(/class="phone-(?:name|row-title)">([^<]*)/g);
    return Array.from(found, (match) => match[1] ?? "");
}

/** The row of the session called `title`. */
function row(html: string, title: string): string {
    return html.split("<button").find((one) => one.includes(`phone-row-title">${title}`)) ?? "";
}

describe("TaskList", () => {
    beforeEach(() => {
        // Before any snooze of the sample ends.
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("lists places, their tasks and what works in them in the sidebar's order", () => {
        const projects = sampleProjects();
        const listed = names(drawn(projects));
        const storefront = projects.find((project) => project.name === "storefront");
        const tasks = storefront?.tasks.filter((task) => task.done_at === null) ?? [];
        const inOrder = tasks.flatMap((task) => [task.name, ...task.sessions.map((s) => s.title)]);
        const from = listed.indexOf("storefront");
        expect(listed.slice(from + 1, from + 1 + inOrder.length)).toEqual(inOrder);
        const places = inSidebarOrder(projects).filter((project) => !project.chats);
        const placed = listed.filter((name) => places.some((place) => place.name === name));
        expect(placed).toEqual(places.map((place) => place.name));
    });

    it("says in words what a session left running, so that none at work looks idle", () => {
        const projects = sampleProjects();
        const idle = projects
            .flatMap((project) => project.tasks)
            .flatMap((task) => task.sessions)
            .find((session) => session.status === "idle" && session.background.commands > 0);
        const html = row(drawn(projects), idle?.title ?? "none in the sample");
        expect(html).toMatch(/class="phone-status">[^<]*command[^<]*running/);
    });

    it("keeps a folded task's most urgent status and its count", () => {
        const projects = sampleProjects();
        const task = projects
            .flatMap((project) => project.tasks)
            .find((one) => one.sessions.some((session) => session.status === "waiting"));
        initial.foldedTasks = [task?.id ?? -1];
        const html = drawn(projects);
        expect(names(html)).not.toContain(task?.sessions[0]?.title);
        const heading = html.split("<h3").find((one) => one.includes(`>${task?.name}<`)) ?? "";
        expect(heading).toContain('aria-expanded="false"');
        expect(heading).toMatch(/role="img" aria-label="[^"]+"/);
        expect(heading).toContain(`phone-count">${task?.sessions.length}<`);
    });

    it("leads to New from the end of each open task's row, and from no finished one", () => {
        const projects = sampleProjects();
        initial.doneShown = projects.map(({ id }) => id);
        const { newSession } = wordsFor(undefined);
        const found = drawn(projects).matchAll(/aria-label="([^"]*)"/g);
        const adds = Array.from(found, ([, label = ""]) => label)
            .filter((label) => label.startsWith(newSession))
            .toSorted();
        const open = projects
            .flatMap(({ tasks }) => tasks)
            .filter((task) => task.done_at === null && !task.archived);
        expect(adds).toEqual(open.map(({ name }) => `${newSession} in ${name}`).toSorted());
    });

    it("folds a task's closed sessions away, unread, under a line that says how many", () => {
        const projects = sampleProjects();
        const task = projects.flatMap((project) => project.tasks)[0];
        if (task === undefined) {
            throw new Error("the sample has no task");
        }
        task.closed = 3;
        const html = drawn(projects);
        const line = html
            .split("<button")
            .find((one) => one.includes(wordsFor(undefined).closed(3)));
        expect(line).toContain('aria-expanded="false"');
        expect(html).not.toContain("phone-closed");
    });

    it("has a way back for a finished task beside its row, and for no other", () => {
        const projects = sampleProjects();
        const [place] = projects.filter((one) => !one.chats && one.tasks.length > 1);
        const done = place?.tasks[0];
        if (place === undefined || done === undefined) {
            throw new Error("the sample has no such place");
        }
        for (const task of projects.flatMap((project) => project.tasks)) {
            task.done_at = null;
        }
        done.done_at = 1_800_000_000;
        initial.doneShown = [place.id];
        const html = drawn(projects);
        expect(html.split("Bring back")).toHaveLength(2);
        const head = html
            .split('class="phone-task-head"')
            .find((one) => one.includes("Bring back"));
        expect(head).toContain(`phone-name">${done.name}<`);
        // Beside the fold, not in it: one button cannot hold another.
        expect(head).toMatch(/<\/h3>.*Bring back/);
    });

    it("leaves out the chats' home once its last chat is gone", () => {
        const projects = sampleProjects();
        const places = (html: string) => html.split('class="phone-place"').length - 1;
        const without = projects.map((one) => (one.chats ? { ...one, tasks: [] } : one));
        expect(places(drawn(without))).toBe(places(drawn(projects)) - 1);
    });

    it("offers no menu where there is no full window to go to", () => {
        const dots = 'aria-label="Menu"';
        expect(drawn([])).toContain(dots);
        const alone = createElement(FullWindowOffered, { value: false }, createElement(TaskList));
        expect(renderToStaticMarkup(alone)).not.toContain(dots);
    });

    it("says where a repository is added while there is none", () => {
        expect(drawn([])).toContain("Add one on the Mac");
    });
});
