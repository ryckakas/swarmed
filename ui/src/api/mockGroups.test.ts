import { afterEach, describe, expect, it, vi } from "vitest";
import { CHATS, inSidebarOrder } from "../chats";
import { membersOf } from "../groups";
import { createMockApi } from "./mock";
import { GROUP_WORD, SAMPLE_GROUP, SAMPLE_GROUP_TASK } from "./mockGroups";
import type { Project, TaskStart } from "./types";

// The sample's groups (`mockGroups.ts`): the word that adds one, and what the core does with a
// group and its tasks, refusals included.

type MockApi = ReturnType<typeof createMockApi>;

const named = (projects: Project[], name: string) => projects.find((one) => one.name === name);

/** Types the word that adds the sample group into a session, and waits until it is there. */
async function addGroup(api: MockApi): Promise<Project[]> {
    await api.sessionSend(3, GROUP_WORD);
    await vi.advanceTimersByTimeAsync(5000);
    return api.overview();
}

const start = (overrides: Partial<TaskStart> = {}): TaskStart => ({
    branch: null,
    environment: "default",
    account: "default",
    setup: { agent: null, model: null, supervision: "auto", effort: null, fast: false },
    title: null,
    prompt: "Show the order total in both",
    files: [],
    sessions: [],
    github: [],
    images: [],
    issue: null,
    tracker_issue: null,
    pull: null,
    ...overrides,
});

describe("the mock's groups", () => {
    afterEach(() => vi.useRealTimers());

    it("has none until the word adds shop, with its task's members under their repositories", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        expect((await api.overview()).some((project) => project.group)).toBe(false);
        const projects = await addGroup(api);
        const shop = named(projects, SAMPLE_GROUP);
        expect(shop?.group).toBe(true);
        expect(shop?.members).toEqual(["storefront", "fsum"]);
        const task = shop?.tasks.find((one) => one.name === SAMPLE_GROUP_TASK);
        expect(task?.worktree_path).toBe("/Users/you/swarmed/shop/checkout");
        expect(task?.sessions).toHaveLength(1);
        const members = membersOf(projects, task?.id ?? -1);
        expect(members.map(({ repository, task: one }) => [repository.name, one.branch])).toEqual([
            ["storefront", "you/checkout"],
            ["fsum", "you/checkout"],
        ]);
        expect(members.every(({ task: one }) => one.setup === "ok")).toBe(true);
        // Said again, it adds nothing more.
        expect((await addGroup(api)).filter((project) => project.group)).toHaveLength(1);
    });

    it("moves and pins a group among the repositories, as it does a repository", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        const drawn = async () => inSidebarOrder(await api.overview()).map((one) => one.name);
        expect(await drawn()).toEqual([CHATS, "storefront", "bonsai-lint", "fsum", SAMPLE_GROUP]);
        // One place up passes fsum, not the chats' home the sample keeps after the repositories.
        await api.projectMove(SAMPLE_GROUP, -1);
        expect(await drawn()).toEqual([CHATS, "storefront", "bonsai-lint", SAMPLE_GROUP, "fsum"]);
        await api.projectPin(SAMPLE_GROUP, true);
        expect(await drawn()).toEqual([CHATS, SAMPLE_GROUP, "storefront", "bonsai-lint", "fsum"]);
        await api.projectMove("fsum", -9);
        expect(await drawn()).toEqual([CHATS, SAMPLE_GROUP, "fsum", "storefront", "bonsai-lint"]);
        await api.projectPin(SAMPLE_GROUP, false);
        expect(await drawn()).toEqual([CHATS, SAMPLE_GROUP, "fsum", "storefront", "bonsai-lint"]);
        expect(named(await api.overview(), SAMPLE_GROUP)?.pinned).toBe(false);
    });

    it("adds a group of two repositories or more, refused as the core refuses one", async () => {
        const api = createMockApi();
        await expect(api.groupAdd("fsum", ["storefront", "bonsai-lint"])).rejects.toThrow(
            "already exists",
        );
        await expect(api.groupAdd("tools", ["fsum"])).rejects.toThrow("at least two");
        await expect(api.groupAdd("tools", ["fsum", "fsum"])).rejects.toThrow("named twice");
        await expect(api.groupAdd("tools", ["fsum", CHATS])).rejects.toThrow("not a repository");
        const added = await api.groupAdd("tools", ["bonsai-lint", "fsum"]);
        expect(added).toMatchObject({ group: true, members: ["bonsai-lint", "fsum"], tasks: [] });
        await expect(api.groupAdd("more", ["tools", "fsum"])).rejects.toThrow("not a repository");
    });

    it("starts a task in each member, and fails the group's setup with the member that failed", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.groupAdd("tools", ["storefront", "fsum"]);
        const { task } = await api.taskStart("tools", "total", start());
        await vi.advanceTimersByTimeAsync(10_000);
        let projects = await api.overview();
        const members = membersOf(projects, task.id);
        expect(members.map(({ task: one }) => one.worktree_path)).toEqual([
            "/Users/you/swarmed/tools/total/storefront",
            "/Users/you/swarmed/tools/total/fsum",
        ]);
        const made = named(projects, "tools")?.tasks.find((one) => one.id === task.id);
        expect(made?.setup).toBe("failed");
        expect(made?.setup_reason).toMatch(/^fsum: `setup` was killed/);
        // Run again, the member that failed is set up and the group's task with it.
        const again = api.taskSetup("tools", "total");
        await vi.advanceTimersByTimeAsync(10_000);
        await again;
        projects = await api.overview();
        expect(named(projects, "tools")?.tasks.find((one) => one.id === task.id)?.setup).toBe("ok");
        expect((await api.taskSetupLog("tools", "total")).text).toContain("fsum: ");
    });

    it("sends the group's waiting prompt once a member set up alone makes every one set up", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.groupAdd("tools", ["storefront", "fsum"]);
        const { task, session } = await api.taskStart("tools", "total", start());
        await vi.advanceTimersByTimeAsync(10_000);
        const groupTask = async () =>
            named(await api.overview(), "tools")?.tasks.find((one) => one.id === task.id);
        expect((await groupTask())?.setup).toBe("failed");
        const waits = async () =>
            (await groupTask())?.sessions.find((one) => one.id === session.id)?.waits_for_setup;
        expect(await waits()).toBe(true);
        // fsum's own task set up again, from its own panel: every member is set up now.
        const again = api.taskSetup("fsum", "total");
        await vi.advanceTimersByTimeAsync(10_000);
        await again;
        expect((await groupTask())?.setup).toBe("ok");
        expect((await groupTask())?.setup_reason).toBeNull();
        expect(await waits()).toBe(false);
    });

    it("refuses to put away or remove a group's task, or the group, while a pin keeps a member", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        await api.taskPin("storefront", SAMPLE_GROUP_TASK, true);
        const memberPinned = "task `checkout` of `storefront` is pinned: unpin it first";
        await expect(api.taskDone(SAMPLE_GROUP, SAMPLE_GROUP_TASK, false)).rejects.toThrow(
            memberPinned,
        );
        await expect(api.taskRemove(SAMPLE_GROUP, SAMPLE_GROUP_TASK, true)).rejects.toThrow(
            memberPinned,
        );
        await expect(api.projectRemove(SAMPLE_GROUP, true)).rejects.toThrow(memberPinned);
        await api.taskPin("storefront", SAMPLE_GROUP_TASK, false);
        // The group's task's own session, pinned, keeps it as well.
        const shop = named(await api.overview(), SAMPLE_GROUP);
        const own = shop?.tasks.find((one) => one.name === SAMPLE_GROUP_TASK)?.sessions[0];
        await api.sessionPin(own?.id ?? -1, true);
        await expect(api.taskDone(SAMPLE_GROUP, SAMPLE_GROUP_TASK, false)).rejects.toThrow(
            `session ${own?.id} ("${own?.title}") of task \`checkout\` is pinned`,
        );
        await api.sessionPin(own?.id ?? -1, false);
        // Nothing was touched by the refusals: all three are still there, and go now.
        await api.taskDone(SAMPLE_GROUP, SAMPLE_GROUP_TASK, false);
        const projects = await api.overview();
        const done = [SAMPLE_GROUP, "storefront", "fsum"].map(
            (name) =>
                named(projects, name)?.tasks.find((one) => one.name === SAMPLE_GROUP_TASK)
                    ?.done_at !== null,
        );
        expect(done).toEqual([true, true, true]);
    });

    it("takes the first name free in every member, and refuses what a group's task cannot take", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await api.groupAdd("tools", ["storefront", "fsum"]);
        // storefront has a task called so already.
        const { task } = await api.taskStart("tools", "shop-142", start());
        expect(task.name).toBe("shop-142-2");
        await expect(api.taskStart("tools", "x", start({ pull: 412 }))).rejects.toThrow(
            "a pull request",
        );
        await expect(api.taskStart("tools", "x", start({ branch: "main" }))).rejects.toThrow(
            "an existing branch",
        );
        await expect(
            api.taskStart("tools", "x", start({ environment: { named: "staging" } })),
        ).rejects.toThrow("a named environment");
        await expect(api.taskNew("tools", "x", null, "default", { named: "work" })).rejects.toThrow(
            "an account",
        );
        await vi.advanceTimersByTimeAsync(10_000);
    });

    it("removes a member only with its group's task, all of it once forced over uncommitted work", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        await expect(api.taskRemove("fsum", SAMPLE_GROUP_TASK, true)).rejects.toThrow(
            "part of the group's task `shop / checkout`",
        );
        await expect(api.taskRemove(SAMPLE_GROUP, SAMPLE_GROUP_TASK, false)).rejects.toThrow(
            "uncommitted changes",
        );
        await api.taskRemove(SAMPLE_GROUP, SAMPLE_GROUP_TASK, true);
        const projects = await api.overview();
        for (const name of [SAMPLE_GROUP, "storefront", "fsum"]) {
            expect(named(projects, name)?.tasks.map((one) => one.name)).not.toContain("checkout");
        }
    });

    it("keeps a repository a group names, and removes a group with its tasks alone", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        await expect(api.projectRemove("fsum", true)).rejects.toThrow("is in the group `shop`");
        await api.projectRemove(SAMPLE_GROUP, true);
        const projects = await api.overview();
        expect(named(projects, SAMPLE_GROUP)).toBeUndefined();
        expect(named(projects, "fsum")?.tasks.map((one) => one.name)).toEqual([]);
        expect(named(projects, "storefront")?.tasks.map((one) => one.name)).not.toContain(
            "checkout",
        );
    });

    it("puts a member away and brings it back only with its group's task", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        await expect(api.taskDone("storefront", SAMPLE_GROUP_TASK, false)).rejects.toThrow(
            "part of the group's task",
        );
        await api.taskDone(SAMPLE_GROUP, SAMPLE_GROUP_TASK, false);
        const away = (projects: Project[]) =>
            [SAMPLE_GROUP, "storefront", "fsum"].map(
                (name) =>
                    named(projects, name)?.tasks.find((one) => one.name === SAMPLE_GROUP_TASK)
                        ?.done_at !== null,
            );
        expect(away(await api.overview())).toEqual([true, true, true]);
        await expect(api.taskUndone("fsum", SAMPLE_GROUP_TASK)).rejects.toThrow("part of");
        await api.taskUndone(SAMPLE_GROUP, SAMPLE_GROUP_TASK);
        expect(away(await api.overview())).toEqual([false, false, false]);
    });
});
