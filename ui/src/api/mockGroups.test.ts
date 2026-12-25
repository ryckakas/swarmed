import { afterEach, describe, expect, it, vi } from "vitest";
import { CHATS, inSidebarOrder } from "../chats";
import { filesByRepository, membersOf } from "../groups";
import { createMockApi } from "./mock";
import {
    GROUP_WORD,
    linkedBody,
    MEMBER_CHECK_FAILS_AFTER,
    SAMPLE_GROUP,
    SAMPLE_GROUP_TASK,
    SIBLINGS_SAID,
    withSiblings,
} from "./mockGroups";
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

    it("has storefront's member pushed with a pull request open, fsum's with work and none", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        const storefront = await api.taskUnpublished("storefront", SAMPLE_GROUP_TASK);
        expect(storefront).toMatchObject({ changed: 0, unpushed: 0, pushed_before: true });
        const fsum = await api.taskUnpublished("fsum", SAMPLE_GROUP_TASK);
        expect(fsum).toMatchObject({ changed: 2, unpushed: 0, pushed_before: false });
        expect(fsum.branch).toBe("you/checkout");
        const pull = await api.taskPull("storefront", SAMPLE_GROUP_TASK);
        expect(pull?.number).toBe(421);
        expect(pull?.checks.map((check) => check.outcome)).toEqual(["passed", "running"]);
        expect(await api.taskPull("fsum", SAMPLE_GROUP_TASK)).toBeNull();
        // Each member's changes are its own repository's.
        const changed = await api.taskChanges("fsum", SAMPLE_GROUP_TASK);
        expect(changed.map((change) => change.path)).toEqual(["src/receipt.rs", "src/lib.rs"]);
        const diff = await api.taskDiff("fsum", SAMPLE_GROUP_TASK, "src/lib.rs");
        expect(diff.text).toContain("+pub mod receipt;");
        // A repository's own task is as it was.
        expect((await api.taskPull("storefront", "fix-login-redirect"))?.number).toBe(412);
    });

    it("commits, pushes and opens fsum's pull request, its draft linking storefront's", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        await api.taskCommit("fsum", SAMPLE_GROUP_TASK, "feat: take a receipt's checksum", false);
        expect(await api.taskUnpublished("fsum", SAMPLE_GROUP_TASK)).toMatchObject({
            changed: 0,
            unpushed: 1,
        });
        await api.taskPush("fsum", SAMPLE_GROUP_TASK, false);
        expect(await api.taskUnpublished("fsum", SAMPLE_GROUP_TASK)).toMatchObject({
            unpushed: 0,
            pushed_before: true,
        });
        const draft = await api.taskPullDraft("fsum", SAMPLE_GROUP_TASK);
        const storefront = "https://github.com/example/storefront/pull/421";
        expect(draft.body.endsWith(`${SIBLINGS_SAID}\n- ${storefront}`)).toBe(true);
        const opened = await api.taskPullCreate("fsum", SAMPLE_GROUP_TASK, draft, false);
        expect(opened.url).toBe("https://github.com/example/fsum/pull/18");
        expect((await api.taskPull("fsum", SAMPLE_GROUP_TASK))?.number).toBe(18);
        // Its tree says so too, as the core keeps what it read.
        const member = named(await api.overview(), "fsum")?.tasks.find(
            (one) => one.name === SAMPLE_GROUP_TASK,
        );
        expect(member?.pull?.number).toBe(18);
    });

    it("links a member's new pull request from each open sibling's, once", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        await expect(api.taskPullLinkSiblings("fsum", SAMPLE_GROUP_TASK)).rejects.toThrow(
            "has no pull request to link",
        );
        const draft = await api.taskPullDraft("fsum", SAMPLE_GROUP_TASK);
        await api.taskPullCreate("fsum", SAMPLE_GROUP_TASK, draft, false);
        const storefront = {
            repository: "storefront",
            number: 421,
            url: "https://github.com/example/storefront/pull/421",
            why: null,
        };
        expect(await api.taskPullLinkSiblings("fsum", SAMPLE_GROUP_TASK)).toEqual([
            { ...storefront, outcome: "linked" },
        ]);
        expect(await api.taskPullLinkSiblings("fsum", SAMPLE_GROUP_TASK)).toEqual([
            { ...storefront, outcome: "already" },
        ]);
        // fsum's draft linked storefront's already.
        expect(await api.taskPullLinkSiblings("storefront", SAMPLE_GROUP_TASK)).toEqual([
            {
                repository: "fsum",
                number: 18,
                url: "https://github.com/example/fsum/pull/18",
                outcome: "already",
                why: null,
            },
        ]);
    });

    it("refuses to link the pull request of a task in no group", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        await addGroup(api);
        await expect(api.taskPullLinkSiblings("storefront", "fix-login-redirect")).rejects.toThrow(
            "is in no group",
        );
        await expect(api.taskPullLinkSiblings(SAMPLE_GROUP, SAMPLE_GROUP_TASK)).rejects.toThrow(
            "is in no group",
        );
    });

    it("fails storefront's running check later, said in the group task's session", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const projects = await addGroup(api);
        const session = named(projects, SAMPLE_GROUP)?.tasks[0]?.sessions[0];
        if (!session) {
            throw new Error("the group task has a session");
        }
        await vi.advanceTimersByTimeAsync(MEMBER_CHECK_FAILS_AFTER);
        const pull = await api.taskPull("storefront", SAMPLE_GROUP_TASK);
        expect(pull?.checks.find((check) => check.name === "Unit tests")?.outcome).toBe("failed");
        const said = (await api.sessionEvents(session.id)).events.filter(
            (event) => event.type === "pull_changed",
        );
        expect(said).toEqual([
            {
                type: "pull_changed",
                number: 421,
                url: "https://github.com/example/storefront/pull/421",
                change: { kind: "checks_failed", checks: ["Unit tests"] },
            },
        ]);
        // Meant for the group task's session, it names the member's worktree; for its own, this one.
        const forGroup = await api.taskPullFailure("storefront", SAMPLE_GROUP_TASK, session.id);
        expect(forGroup).toContain("Unit tests");
        expect(forGroup).toContain(
            "fix the cause in the `storefront` repository's worktree, `storefront/`, and tell me",
        );
        const forOwn = await api.taskPullFailure("storefront", SAMPLE_GROUP_TASK, null);
        expect(forOwn).toContain("fix the cause in this worktree, and tell me");
        // And so does the push, where one is asked for.
        await api.setSettings({ ...(await api.settings()), push_pull_request_fixes: true });
        expect(await api.taskPullFailure("storefront", SAMPLE_GROUP_TASK, session.id)).toContain(
            "Commit what you changed in the `storefront` repository's worktree, `storefront/`, and push it",
        );
    });
});

describe("the sample group task's session's turns", () => {
    afterEach(() => vi.useRealTimers());

    /** The sample group's task, its session and its members, once the word added them. */
    async function groupSession(api: MockApi) {
        const projects = await addGroup(api);
        const task = named(projects, SAMPLE_GROUP)?.tasks.find(
            (one) => one.name === SAMPLE_GROUP_TASK,
        );
        const session = task?.sessions[0];
        if (!(task && session)) {
            throw new Error("the group task has a session");
        }
        return { session, members: membersOf(projects, task.id) };
    }

    it("lists two turns: one in storefront and fsum, one in fsum alone", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const { session, members } = await groupSession(api);
        const said = (await api.sessionEvents(session.id)).events.filter(
            (event) => event.type === "user_message",
        );
        expect(said).toHaveLength(2);
        const turns = await api.sessionTurns(session.id);
        expect(turns.map((turn) => [turn.message, turn.ended])).toEqual([
            [0, true],
            [1, true],
        ]);
        const byRepository = async (message: number) =>
            filesByRepository(
                (await api.sessionTurnChanges(session.id, message)).files,
                members,
            ).map(({ repository, files }) => [repository, files.map((one) => one.shown)]);
        // The core sorts them by path; listed by repository, storefront comes first.
        expect(await byRepository(0)).toEqual([
            ["storefront", ["src/checkout/pay.ts"]],
            ["fsum", ["src/lib.rs", "src/receipt.rs"]],
        ]);
        expect(await byRepository(1)).toEqual([["fsum", ["README.md", "src/receipt.rs"]]]);
    });

    it("reads a turn's diffs and versions by their paths in the group task's folder", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const { session } = await groupSession(api);
        const diff = await api.sessionTurnDiff(session.id, 1, "fsum/src/receipt.rs");
        expect(diff.text).toContain("+/// The checksum of a receipt's lines, one after another.");
        const paid = await api.sessionTurnDiff(session.id, 0, "storefront/src/checkout/pay.ts");
        expect(paid.text).toContain('+import { receipt } from "fsum";');
        const readme = await api.sessionTurnVersion(session.id, 1, "fsum/README.md", "new");
        expect(readme.kind === "text" && readme.text).toContain("fsum::receipt(lines)");
        const before = await api.sessionTurnVersion(session.id, 1, "fsum/README.md", "old");
        expect(before.kind === "text" && before.text).not.toContain("fsum::receipt(lines)");
    });

    it("takes both members' files back, each one's commit counted, then puts them back", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const { session, members } = await groupSession(api);
        const check = await api.sessionRewindCheck(session.id, 0);
        expect(check).toMatchObject({ refused: null, files_refused: null, commits_since: 2 });
        const going = filesByRepository(check.files, members).map(({ repository, files }) => [
            repository,
            files.map(({ file, shown }) => `${shown} ${file.kind}`),
        ]);
        expect(going).toEqual([
            ["storefront", ["src/checkout/pay.ts deleted"]],
            ["fsum", ["README.md modified", "src/lib.rs modified", "src/receipt.rs deleted"]],
        ]);
        const done = await api.sessionRewind(session.id, 0, true);
        expect(done).toMatchObject({ to: 0, files: true, commits_since: 2 });
        await api.sessionFilesPutBack(session.id);
        const told = (await api.sessionEvents(session.id)).events.flatMap((event) =>
            event.type === "rewound" || event.type === "files_put_back" ? [event.type] : [],
        );
        expect(told).toEqual(["rewound", "files_put_back"]);
        await expect(api.sessionFilesPutBack(session.id)).rejects.toThrow("no files");
    });

    it("refuses the files while a member's own session works in its worktree", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const { session } = await groupSession(api);
        const own = await api.sessionNew("fsum", SAMPLE_GROUP_TASK, {
            agent: null,
            model: null,
            supervision: "auto",
            effort: null,
        });
        await api.sessionSend(own.id, "slow");
        const check = await api.sessionRewindCheck(session.id, 1);
        expect(check.refused).toBeNull();
        expect(check.files_refused).toContain("is at work in this worktree");
        expect(check.files).toEqual([]);
    });

    it("names its turns as the authors of the lines its members' diffs add", async () => {
        vi.useFakeTimers();
        const api = createMockApi();
        const { session } = await groupSession(api);
        const read = (project: string, path: string) => {
            const authors = api.taskLineAuthors(project, SAMPLE_GROUP_TASK, path);
            return vi.advanceTimersByTimeAsync(1000).then(() => authors);
        };
        const receipt = await read("fsum", "src/receipt.rs");
        expect(receipt.turns.map((turn) => [turn.session, turn.message, turn.title])).toEqual([
            [session.id, 0, session.title],
            [session.id, 1, session.title],
        ]);
        const by = (line: number) =>
            receipt.runs.find((run) => run.from <= line && line <= run.to)?.by;
        expect(by(1)).toEqual({ kind: "turns", turns: [{ session: session.id, message: 0 }] });
        expect(by(5)).toEqual({ kind: "turns", turns: [{ session: session.id, message: 1 }] });
        const paid = await read("storefront", "src/checkout/pay.ts");
        expect(paid.runs).toHaveLength(1);
        // Storefront's total was changed before any turn kept: nothing is marked.
        expect(await read("storefront", "src/checkout/total.ts")).toEqual({ turns: [], runs: [] });
    });
});

describe("a description's links to its siblings", () => {
    const api = "https://github.com/example/api/pull/12";
    const web = "https://github.com/example/web/pull/7";

    it("adds the block at the end, then a line to it, and nothing for a link it holds", () => {
        const one = linkedBody("Fix it.\n", api);
        expect(one).toBe(`Fix it.\n\n${SIBLINGS_SAID}\n- ${api}`);
        const two = one && linkedBody(one, web);
        expect(two).toBe(`Fix it.\n\n${SIBLINGS_SAID}\n- ${api}\n- ${web}`);
        expect(two && linkedBody(two, api)).toBeNull();
        expect(linkedBody("", api)).toBe(`${SIBLINGS_SAID}\n- ${api}`);
    });

    it("links each sibling once in a draft, none when there is none", () => {
        expect(withSiblings("Fix it.", [api, web, api])).toBe(
            `Fix it.\n\n${SIBLINGS_SAID}\n- ${api}\n- ${web}`,
        );
        expect(withSiblings("Fix it.", [])).toBe("Fix it.");
    });
});
