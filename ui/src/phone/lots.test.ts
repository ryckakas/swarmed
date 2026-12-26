import { describe, expect, it } from "vitest";
import { sampleProjects } from "../api/mock";
import type { Project, Task } from "../api/types";
import type { ReviewComment } from "../review";
import type { Source } from "../useChanges";
import { countOf, type Lot, lotsOf, openedFrom, showingComment, unsentSaid } from "./lots";

const said = (path: string, line = 1): ReviewComment => ({
    path,
    line,
    side: "new",
    code: "const a = 1;",
    text: "Why?",
});

/** The sample with a group `shop` in place of the chats, and two tasks as its task's members. */
function grouped(): { projects: Project[]; home: { project: Project; task: Task } } {
    const projects = sampleProjects();
    const [web, api] = ["storefront", "bonsai-lint"].map(
        (name) => projects.find((one) => one.name === name)?.tasks[0],
    );
    const shop = projects.find((one) => one.chats);
    const task = shop?.tasks[0];
    if (!(web && api && shop && task)) {
        throw new Error("the sample has no such tasks");
    }
    web.group_task = task.id;
    api.group_task = task.id;
    Object.assign(shop, { name: "shop", chats: false, group: true });
    // The other way round than they are listed in.
    shop.members = ["bonsai-lint", "storefront"];
    return { projects, home: { project: shop, task } };
}

/** The lots of the group's task with these comments on each of its members and on its turns. */
function lotsWith(api: number, web: number, turns: number): Lot[] {
    const { projects, home } = grouped();
    const id = (name: string) => projects.find((one) => one.name === name)?.tasks[0]?.id ?? -1;
    const many = (count: number) => Array.from({ length: count }, (_, at) => said("a.ts", at + 1));
    return lotsOf(projects, home, {
        [id("bonsai-lint")]: many(api),
        [id("storefront")]: many(web),
        [home.task.id]: many(turns),
        // Another task's are nobody's here.
        9999: many(5),
    });
}

const WHOLE: Source = { kind: "task", project: "storefront", task: "fix-login-redirect" };
const TURN: Source = { kind: "turn", session: 1, message: 4 };
const LATEST: Source = { kind: "turn", session: 1, message: 9 };

describe("the comments not sent yet", () => {
    it("are one lot in a repository's task, and none without a comment", () => {
        const projects = sampleProjects();
        const project = projects.find((one) => one.name === "storefront");
        const task = project?.tasks[0];
        if (!(project && task)) {
            throw new Error("the sample has no such task");
        }
        const reviews = { [task.id]: [said("a.ts"), said("b.ts")] };
        const lots = lotsOf(projects, { project, task }, reviews);
        expect(lots.map(({ on, repository }) => [on, repository])).toEqual([["task", null]]);
        expect(countOf(lots)).toBe(2);
        expect(unsentSaid(lots, task.id)).toBe("2 comments");
        expect(lotsOf(projects, { project, task }, {})).toEqual([]);
        expect(unsentSaid([], task.id)).toBeNull();
    });

    it("are one for each repository of a group's task, in its order, and one for its turns", () => {
        const lots = lotsWith(2, 1, 3);
        expect(lots.map(({ on, repository }) => [on, repository])).toEqual([
            ["repository", "bonsai-lint"],
            ["repository", "storefront"],
            ["turns", null],
        ]);
        expect(countOf(lots)).toBe(6);
    });

    it("name those that are not sent from here: nothing is forgotten without a word", () => {
        const at = (lots: Lot[], place: number) => unsentSaid(lots, lots[place]?.taskId ?? -1);
        expect(at(lotsWith(3, 2, 0), 0)).toBe("3 comments, 2 more in storefront");
        expect(at(lotsWith(1, 2, 1), 0)).toBe("1 comment, 3 more in storefront and on turns");
        // Nothing to send here, and yet there is.
        expect(unsentSaid(lotsWith(0, 1, 0), -1)).toBe("1 comment in storefront");
        expect(unsentSaid(lotsWith(1, 1, 1), -1)).toBe("3 comments elsewhere");
    });

    it("open from the changes shown, a repository's from its own, a turn's from a turn", () => {
        const [api, , turns] = lotsWith(1, 1, 1);
        const own: Lot = { taskId: 1, on: "task", repository: null, whole: WHOLE, comments: [] };
        if (!(api && turns)) {
            throw new Error("a lot is missing");
        }
        expect(openedFrom(own, TURN, null)).toBe(TURN);
        expect(openedFrom(own, null, null)).toBe(WHOLE);
        expect(openedFrom(api, TURN, LATEST)).toBe(api.whole);
        expect(openedFrom(turns, TURN, LATEST)).toBe(TURN);
        expect(openedFrom(turns, WHOLE, LATEST)).toBe(LATEST);
        // Not known yet: it cannot be gone to, rather than to the wrong place.
        expect(openedFrom(turns, WHOLE, null)).toBeNull();
    });

    it("are gone to at their line, and in a group's task in their repository", () => {
        const [api, , turns] = lotsWith(1, 1, 1);
        if (!(api && turns)) {
            throw new Error("a lot is missing");
        }
        const comment = said("src/a.ts", 42);
        const at = { line: 42, side: "new", code: "const a = 1;" };
        expect(showingComment(api, api.whole, comment)).toEqual({
            tab: "changes",
            repository: "bonsai-lint",
            file: { taskId: api.taskId, source: api.whole, path: "src/a.ts", at },
        });
        // Which repository was looked at last stays, as a turn is of all of them.
        expect(showingComment(turns, TURN, comment)).not.toHaveProperty("repository");
    });
});
