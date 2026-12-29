import { describe, expect, it } from "vitest";
import type { Project } from "./api/types";
import { CHATS } from "./chats";
import { NEW_TAB } from "./phoneNew";
import { type Draft, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { unsentWaits, type WaitsState } from "./unsentWaits";

const typed = (text: string): Draft => ({ ...NO_DRAFT, text });
const image = { key: "k" } as unknown as Draft["images"][number];
const comment = { path: "a.ts", line: 3, side: "new" as const, code: "x", text: "Why?" };

/** A repository with sessions 4 and 5 in tasks 9 and 10, and a group with session 6 in task 20. */
const PROJECTS = [
    {
        name: "shop",
        tasks: [
            { id: 9, group_task: 20, sessions: [{ id: 4, task_id: 9, title: "" }] },
            { id: 10, sessions: [{ id: 5, task_id: 10, title: "" }] },
        ],
    },
    {
        name: "both",
        group: true,
        members: ["shop"],
        tasks: [{ id: 20, sessions: [{ id: 6, task_id: 20, title: "" }] }],
    },
    { name: CHATS, chats: true, tasks: [] },
] as unknown as Project[];

const state = (part: Partial<WaitsState>): WaitsState => ({
    ...useStore.getInitialState(),
    projects: PROJECTS,
    ...part,
});
const KEPT = { keeps: true, unkept: new Set<string>() };
const NOT_KEPT = { keeps: false, unkept: new Set<string>() };
const kinds = (part: Partial<WaitsState>, kept = KEPT) => {
    const { places, loses } = unsentWaits(state(part), kept);
    return [places.map(({ kind }) => kind), loses];
};

/** Text of each kind that is kept, of another session, task and place than those on screen below. */
const ALL = {
    drafts: { 4: typed("half") },
    reviews: { 9: [comment] },
    newTaskDrafts: { shop: typed("a task") },
    newSessionDrafts: { 9: typed("a session") },
};

describe("what a newer version waits for", () => {
    it("is all that is unsent where nothing is kept, as in a browser", () => {
        expect(kinds(ALL, NOT_KEPT)).toEqual([
            ["message", "comments", "new-session", "new-task"],
            "text",
        ]);
        expect(kinds({}, NOT_KEPT)).toEqual([[], "nothing"]);
    });

    it("is none of what the app keeps, while it is not on the screen", () => {
        expect(kinds(ALL)).toEqual([[], "nothing"]);
        expect(kinds({ ...ALL, selectedSessionId: 5 })).toEqual([[], "nothing"]);
        // Its words stand in New, which another tab or a conversation hides.
        const place = { phoneNew: { home: "shop" } };
        expect(kinds({ ...ALL, ...place, phoneTab: "tasks" })).toEqual([[], "nothing"]);
        expect(kinds({ ...ALL, ...place, phoneTab: NEW_TAB, selectedSessionId: 5 })).toEqual([
            [],
            "nothing",
        ]);
    });

    it("is what the open conversation shows, and the comments beside it, and loses none of it", () => {
        expect(kinds({ ...ALL, selectedSessionId: 4 })).toEqual([
            ["message", "comments"],
            "nothing",
        ]);
        // A group's session shows the changes of each repository.
        expect(kinds({ ...ALL, selectedSessionId: 6 })).toEqual([["comments"], "nothing"]);
    });

    it("is what New shows, at the place it stands at", () => {
        const at = (phoneNew: WaitsState["phoneNew"]) =>
            kinds({ ...ALL, phoneTab: NEW_TAB, phoneNew });
        expect(at({ home: "shop" })).toEqual([["new-task"], "nothing"]);
        expect(at({ home: "shop", task: 9 })).toEqual([["new-session"], "nothing"]);
        // One whose task is gone shows its repository; one that is gone too, the chats.
        expect(at({ home: "shop", task: 77 })).toEqual([["new-task"], "nothing"]);
        expect(at({ home: "gone" })).toEqual([[], "nothing"]);
        expect(at(null)).toEqual([[], "nothing"]);
    });

    it("is a text too long to be kept, wherever it is", () => {
        const unkept = { keeps: true, unkept: new Set(["1/message/4", "1/new-task/other"]) };
        expect(kinds(ALL, unkept)).toEqual([["message"], "text"]);
    });

    it("is a text with pictures, which are not kept, also while they are being made", () => {
        const pictured = { ...typed("look"), images: [image] };
        const making = { ...typed("look"), making: [{ id: 1 }] };
        expect(kinds({ drafts: { 4: pictured } })).toEqual([["message"], "photos"]);
        expect(kinds({ drafts: { 4: { ...pictured, text: "" } } })).toEqual([
            ["message"],
            "photos",
        ]);
        expect(kinds({ newTaskDrafts: { shop: making } })).toEqual([["new-task"], "photos"]);
    });

    it("is each kind that the app keeps none of, and it loses the worst of all", () => {
        const plan = { compactKeeps: { 5: "the plan" } };
        const pictured = { ...typed("look"), images: [image] };
        expect(kinds(plan)).toEqual([["compact"], "text"]);
        expect(kinds({ ...plan, drafts: { 4: pictured, 5: typed("half") } })).toEqual([
            ["message", "compact"],
            "text",
        ]);
        const shown = { drafts: { 4: pictured, 5: typed("half") }, selectedSessionId: 5 };
        expect(kinds(shown)).toEqual([["message", "message"], "photos"]);
    });
});
