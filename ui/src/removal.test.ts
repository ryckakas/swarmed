import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { Project } from "./api/types";
import {
    anywayHelps,
    refusalSaid,
    removalKey,
    removalShown,
    removalWording,
    removedWhileSetUp,
} from "./removal";
import { wordsFor } from "./wording";

describe("a removal that was refused", () => {
    it("can go ahead anyway over unsaved work, which it discards", () => {
        const problem = "task `one` has uncommitted changes";
        expect(anywayHelps(problem)).toBe(true);
        expect(refusalSaid(problem)).toContain("Removing anyway discards that work.");
    });

    it("cannot over an agent another Swarmed runs, which only that one can stop", () => {
        const problem =
            "session 7 runs in another Swarmed: do this there, or once it is stopped there or that Swarmed has quit";
        expect(anywayHelps(problem)).toBe(false);
        expect(refusalSaid(problem)).toBe(`Not removed: ${problem}.`);
    });

    it("cannot over a pin, set elsewhere since the window last heard", () => {
        for (const problem of [
            "task `one` of `demo` is pinned: unpin it first",
            'session 7 ("Fix login") of task `one` is pinned: unpin it first',
        ]) {
            expect(anywayHelps(problem)).toBe(false);
            expect(refusalSaid(problem)).toBe(`Not removed: ${problem}.`);
        }
    });
});

describe("a task removed while it was set up", () => {
    it("is no failure of its setup", () => {
        expect(
            removedWhileSetUp("the setup of `one` was stopped because its task was removed"),
        ).toBe(true);
    });

    it("leaves a setup that failed, or was stopped otherwise, to be said", () => {
        expect(removedWhileSetUp("the `setup` hook failed with signal: 9 (SIGKILL)")).toBe(false);
        expect(removedWhileSetUp("the setup of `one` was stopped before it finished")).toBe(false);
    });
});

describe("what the removal dialog says", () => {
    const words = wordsFor("plain");
    const storefront = (): Project => {
        const [found] = sampleProjects();
        if (!found) {
            throw new Error("the sample has no repositories");
        }
        return found;
    };
    /** The repository with `task` archived, as the core leaves it partway through a removal. */
    const archived = (project: Project, task: string): Project => ({
        ...project,
        tasks: project.tasks.map((one) => (one.name === task ? { ...one, archived: true } : one)),
    });

    it("names a task's branch from the tree before the removal starts", () => {
        const target = { project: "storefront", task: "fix-login-redirect" };
        const said = removalShown(target, storefront(), words, {});
        expect(said).toEqual(removalWording(target, storefront(), words));
        expect(said.what).toContain("the branch you/fix-login-redirect");
    });

    it("keeps naming the branch while the removal archives the task", () => {
        const target = { project: "storefront", task: "fix-login-redirect" };
        const said = removalWording(target, storefront(), words);
        const partway = archived(storefront(), "fix-login-redirect");
        // What the tree alone would say now.
        expect(removalWording(target, partway, words).what).toContain("and so is its branch");
        const underWay = { [removalKey(target)]: said };
        expect(removalShown(target, partway, words, underWay)).toEqual(said);
    });

    it("keeps a repository's count of tasks while they go one by one", () => {
        const target = { project: "storefront", task: null };
        const said = removalWording(target, storefront(), words);
        const partway = archived(storefront(), "fix-login-redirect");
        expect(removalWording(target, partway, words).what).not.toBe(said.what);
        const underWay = { [removalKey(target)]: said };
        expect(removalShown(target, partway, words, underWay)).toEqual(said);
        // Another removal under way keeps nothing of this one.
        const other = { [removalKey({ project: "storefront", task: "invoice-export" })]: said };
        expect(removalShown(target, partway, words, other)).not.toEqual(said);
    });
});
