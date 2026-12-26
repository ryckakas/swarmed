import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { Project, Session } from "./api/types";
import { type Tidying, tidyingListed, tidyingWithout, titleTyped } from "./tidying";
import { findSession } from "./tree";

const projects = sampleProjects();
const task = projects.flatMap((one) => one.tasks).find((one) => one.sessions.length > 0);
const session = task?.sessions[0] as Session;

/** The sample with `change` made to the task of `session`. */
function changed(change: (one: Project["tasks"][number]) => Project["tasks"][number]): Project[] {
    return projects.map((project) => ({
        ...project,
        tasks: project.tasks.map((one) => (one.id === session.task_id ? change(one) : one)),
    }));
}

const without = (sessions: Session[], id: number) => sessions.filter((one) => one.id !== id);

describe("the sheet for a session", () => {
    const open: Tidying = { open: session.id };
    const closed: Tidying = { closed: session };

    it("goes with its session, or with the task of a closed one, and with no other", () => {
        for (const tidying of [open, closed]) {
            expect(tidyingWithout(tidying, [session.id], [])).toBeNull();
            expect(tidyingWithout(tidying, [-1], [-1])).toBe(tidying);
        }
        expect(tidyingWithout(closed, [], [session.task_id])).toBeNull();
        expect(tidyingWithout(null, [session.id], [])).toBeNull();
    });

    it("goes once the tree says its session was closed", () => {
        expect(tidyingListed(open, projects)).toBe(open);
        const gone = changed((one) => ({
            ...one,
            sessions: without(one.sessions, session.id),
        }));
        expect(findSession(gone, session.id)).toBeUndefined();
        expect(tidyingListed(open, gone)).toBeNull();
        expect(tidyingListed(null, gone)).toBeNull();
    });

    it("of a closed one goes once that is open again, or its task has none closed any more", () => {
        const still = changed((one) => ({
            ...one,
            closed: 1,
            sessions: without(one.sessions, session.id),
        }));
        expect(tidyingListed(closed, still)).toBe(closed);
        expect(tidyingListed(closed, projects)).toBeNull();
        const none = changed((one) => ({
            ...one,
            closed: 0,
            sessions: without(one.sessions, session.id),
        }));
        expect(tidyingListed(closed, none)).toBeNull();
        const removed = still.map((project) => ({
            ...project,
            tasks: project.tasks.filter((one) => one.id !== session.task_id),
        }));
        expect(tidyingListed(closed, removed)).toBeNull();
    });
});

describe("a title typed", () => {
    it("is given without the spaces round it, and is none of nothing but spaces", () => {
        expect(titleTyped("  Fix the login ")).toBe("Fix the login");
        expect(titleTyped("  ")).toBeNull();
        expect(titleTyped("")).toBeNull();
    });
});
