// Groups of the sample repositories, as the core keeps them (`groups.rs`): a group is a project
// with no repository of its own, a task made in it a folder with a member task in each of its
// repositories, on one branch, each worktree in that folder. The README's sample has none: the
// word `group`, typed in any session's box, adds `shop` of storefront and fsum with one task,
// `checkout`, whose fsum member holds uncommitted work, so removing it is refused until forced,
// and has no pull request; storefront's has its branch pushed and a pull request open, #421,
// with a check running that fails `MEMBER_CHECK_FAILS_AFTER` later, said in the group task's
// session. Each member commits, pushes and opens its pull request in its own repository
// (`MemberPublishing`); a draft links its siblings' pull requests, and opening one links it from
// theirs, as the core does (`groups/pulls.rs`). A member task cannot be removed, put away or
// brought back alone, as the core refuses it. The group task's session has two turns
// (`GROUP_TURNS`): one changed files in storefront and fsum, one in fsum alone, each file named by
// its path in the group task's folder (`fsum/src/lib.rs`), as the core names them; its rewind
// takes back both members' files (`mockRewind.ts`), and who wrote fsum's and storefront's lines
// names its turns (`sampleGroupTurns`).

import { type MemberTask, membersOf } from "../groups";
import type { Api } from "./client";
import type { MoreTurns, SampleTurn } from "./mockTurns";
import type {
    AccountChoice,
    AgentEvent,
    AuthorRun,
    EnvironmentChoice,
    FileChange,
    FileDiff,
    LineAuthors,
    Project,
    Published,
    Pull,
    PullChange,
    PullDraft,
    Session,
    SiblingLink,
    Task,
    TaskStart,
    Unpublished,
} from "./types";

/** The word that adds the sample group. */
export const GROUP_WORD = "group";

/** The sample group, its repositories and its task. */
export const SAMPLE_GROUP = "shop";
export const SAMPLE_GROUP_MEMBERS = ["storefront", "fsum"];
export const SAMPLE_GROUP_TASK = "checkout";

/** The member of the sample group task that holds uncommitted work. */
const UNCOMMITTED_MEMBER = "fsum";

/** The member of the sample group task with its branch pushed and a pull request open. */
const PULL_MEMBER = "storefront";

/** What the sample's groups need of the rest of the mock. */
export interface GroupHost {
    projects(): Project[];
    /**
     * A new task of `project` called `name`, as the core writes one down: a free slot and its
     * address, on `branch`, in `worktree`, its setup still to run.
     */
    task(project: Project, name: string, branch: string, worktree: string): Task;
    /** The branch a new task called `name` is made on, by the user's prefix. */
    branch(name: string): string;
    /** A new session in task `taskId`, which nothing has been said to. */
    newSession(taskId: number): Session;
    /** Keeps what session `id` has said so far, as its conversation; left out, nothing is. */
    record?(id: number, events: AgentEvent[]): void;
}

/** Where the core keeps a group's tasks: under the worktrees, as the chats' home. */
function groupFolder(name: string): string {
    return `/Users/you/swarmed/${name}`;
}

/** The repository called `name`, or why it cannot be in a group, as the core says it. */
function memberRepository(projects: Project[], name: string): Project {
    const found = projects.find((project) => project.name === name);
    if (!found) {
        throw new Error(`project \`${name}\` not found`);
    }
    if (found.chats || found.group) {
        throw new Error(`\`${name}\` is not a repository, and only a repository can be in a group`);
    }
    return found;
}

/** Adds group `name` of `members`, refused as the core refuses it. */
export function sampleGroupAdd(projects: Project[], name: string, members: string[]): Project {
    if (projects.some((project) => project.name === name)) {
        throw new Error(`project \`${name}\` already exists`);
    }
    const twice = members.find((one, at) => members.indexOf(one) !== at);
    if (twice !== undefined) {
        throw new Error(`\`${twice}\` is named twice: a group names each repository once`);
    }
    for (const member of members) {
        memberRepository(projects, member);
    }
    if (members.length < 2) {
        throw new Error("a group names at least two repositories");
    }
    const group: Project = {
        id: Math.max(0, ...projects.map((project) => project.id)) + 1,
        name,
        repo_path: groupFolder(name),
        chats: false,
        group: true,
        members: [...members],
        tasks: [],
        has_note: false,
        cloud: [],
        pinned: false,
        muted: false,
    };
    projects.push(group);
    return group;
}

/** A group task and its member tasks, as they were made. */
export interface GroupTaskMade {
    task: Task;
    members: { project: string; task: Task }[];
}

/**
 * Makes task `name` in `group`, or the first name after it free in the group and in every
 * member: the folder, and a member task in each of its repositories on one branch, side by side
 * in it. Each is set up as its repository is; nothing is run here.
 */
export function sampleGroupTaskMade(host: GroupHost, group: Project, name: string): GroupTaskMade {
    const projects = host.projects();
    const taken = (candidate: string) =>
        [group.name, ...group.members].some((one) =>
            projects
                .find((project) => project.name === one)
                ?.tasks.some((task) => task.name === candidate),
        );
    // The first name free in the group and in every member, as the core claims one in all.
    let free = name;
    for (let next = 2; taken(free); next += 1) {
        free = `${name}-${next}`;
    }
    return madeIn(host, group, free);
}

/** Makes task `name`, free everywhere, in `group` and each of its repositories. */
function madeIn(host: GroupHost, group: Project, name: string): GroupTaskMade {
    const projects = host.projects();
    const branch = host.branch(name);
    const folder = `${group.repo_path}/${name}`;
    const task: Task = {
        ...host.task(group, name, branch, folder),
        url: null,
        urls: [],
        stack: null,
        browser: false,
    };
    group.tasks.push(task);
    const members = group.members.map((member) => {
        const repository = memberRepository(projects, member);
        const made: Task = {
            ...host.task(repository, name, branch, `${folder}/${member}`),
            group_task: task.id,
        };
        repository.tasks.push(made);
        return { project: member, task: made };
    });
    return { task, members };
}

/**
 * Adds the sample group `shop`, with its task `checkout` set up and a session in it, as the
 * word `group` does; nothing if there is one already.
 */
export function addSampleGroup(host: GroupHost) {
    const projects = host.projects();
    if (projects.some((project) => project.name === SAMPLE_GROUP)) {
        return;
    }
    const group = sampleGroupAdd(projects, SAMPLE_GROUP, SAMPLE_GROUP_MEMBERS);
    const { task, members } = sampleGroupTaskMade(host, group, SAMPLE_GROUP_TASK);
    for (const one of [task, ...members.map((member) => member.task)]) {
        one.setup = "ok";
        one.setting_up = null;
    }
    const pulled = members.find((member) => member.project === PULL_MEMBER);
    if (pulled) {
        pulled.task.pull = memberPull();
    }
    const first = host.newSession(task.id);
    first.title = GROUP_SESSION_TITLE;
    first.agent_session_id = `mock-${first.id}`;
    task.sessions.push(first);
    host.record?.(first.id, groupConversation());
}

/** What the core says of a task that is part of a group's task, by name. */
function memberRefused(projects: Project[], project: string, name: string): Error | null {
    const repository = projects.find((one) => one.name === project);
    const task = repository?.tasks.find((one) => one.name === name && !one.archived);
    if (!task || task.group_task === null) {
        return null;
    }
    const group = projects.find(
        (one) => one.group && one.tasks.some((t) => t.id === task.group_task),
    );
    const home = group?.tasks.find((one) => one.id === task.group_task);
    const said = group && home ? `${group.name} / ${home.name}` : String(task.group_task);
    return new Error(
        `task \`${name}\` is part of the group's task \`${said}\`: do this to that task`,
    );
}

/** The group's task called `name` of `project`, if `project` is a group. */
function groupTask(projects: Project[], project: string, name: string): Task | null {
    const group = projects.find((one) => one.name === project && one.group);
    return group?.tasks.find((one) => one.name === name && !one.archived) ?? null;
}

/** The repository and name of each member of group task `task`. */
function membersNamed(projects: Project[], task: Task): [string, string][] {
    return membersOf(projects, task.id).map(({ repository, task: member }) => [
        repository.name,
        member.name,
    ]);
}

/**
 * The core's refusal while a pin keeps group task `task` of group `project` (`task_unpinned` in
 * `pinned.rs`): its own pin or that of one of its open sessions, then each member's, by the
 * member's repository. A task put away keeps its pin, which keeps nothing there.
 */
function pinRefused(projects: Project[], project: string, task: Task): Error | null {
    const members = membersOf(projects, task.id);
    const all = [
        { repository: project, task },
        ...members.map((one) => ({ ...one, repository: one.repository.name })),
    ];
    for (const { repository, task: one } of all) {
        if (one.pinned && one.done_at === null) {
            return new Error(`task \`${one.name}\` of \`${repository}\` is pinned: unpin it first`);
        }
        const session = one.sessions.find((listed) => listed.pinned);
        if (session) {
            const title = session.title ? ` ("${session.title}")` : "";
            return new Error(
                `session ${session.id}${title} of task \`${one.name}\` is pinned: unpin it first`,
            );
        }
    }
    return null;
}

/** Throws the core's refusal while a pin keeps group task `task` of `project`, before anything. */
function unpinnedOrThrow(projects: Project[], project: string, task: Task) {
    const refused = pinRefused(projects, project, task);
    if (refused) {
        throw refused;
    }
}

/**
 * Removes group task `task` of group `project` with every member, once each one's work is
 * checked: all refused if one holds uncommitted work, unless forced, and whatever is forced
 * while a pin keeps one of them. Resolves to what the removals passed over.
 */
async function groupTaskRemoved(
    projects: Project[],
    taskRemove: Api["taskRemove"],
    removing: { project: string; task: Task; force: boolean },
): Promise<string[]> {
    const { project, task, force } = removing;
    unpinnedOrThrow(projects, project, task);
    const members = membersNamed(projects, task);
    const dirty = members.find(([repository]) => repository === UNCOMMITTED_MEMBER);
    if (!force && task.name === SAMPLE_GROUP_TASK && dirty) {
        throw new Error(`task \`${dirty[1]}\` in ${dirty[0]} has uncommitted changes`);
    }
    const passed: string[] = [];
    for (const [repository, name] of members) {
        passed.push(...(await taskRemove(repository, name, true)));
    }
    passed.push(...(await taskRemove(project, task.name, true)));
    return passed;
}

/**
 * Takes a group's tasks out with their members before the group itself goes; refuses a
 * repository a group names, until the group is removed.
 */
async function groupEmptied(
    projects: Project[],
    taskRemove: Api["taskRemove"],
    name: string,
    force: boolean,
) {
    const naming = projects.find((one) => one.group && one.members.includes(name));
    if (naming) {
        throw new Error(`\`${name}\` is in the group \`${naming.name}\`: remove the group first`);
    }
    const group = projects.find((one) => one.name === name && one.group);
    const tasks = group?.tasks.filter((one) => !one.archived) ?? [];
    for (const task of tasks) {
        unpinnedOrThrow(projects, name, task);
    }
    for (const task of tasks) {
        await groupTaskRemoved(projects, taskRemove, { project: name, task, force });
    }
}

/**
 * Removal as the core does it with groups: a member task is refused, a group task goes with
 * every member once each one's work is checked (all refused if one holds uncommitted work,
 * unless forced, and while a pin keeps the group's task or one of them, forced or not), a group
 * goes with its tasks and leaves its repositories, and a repository a group names is refused
 * until the group is removed.
 */
export function groupsRemoval(
    projects: () => Project[],
    inner: Pick<Api, "projectRemove" | "taskRemove">,
): Pick<Api, "projectRemove" | "taskRemove"> {
    return {
        projectRemove: async (name, force) => {
            await groupEmptied(projects(), inner.taskRemove, name, force);
            return inner.projectRemove(name, force);
        },
        taskRemove: async (project, name, force) => {
            const refused = memberRefused(projects(), project, name);
            if (refused) {
                throw refused;
            }
            const task = groupTask(projects(), project, name);
            return task
                ? groupTaskRemoved(projects(), inner.taskRemove, { project, task, force })
                : inner.taskRemove(project, name, force);
        },
    };
}

/**
 * Putting away and bringing back as the core does it with groups: a member task is refused, and
 * a group task takes every member with it, put away only while no pin keeps it or one of them.
 */
export function groupsPutAway(
    projects: () => Project[],
    inner: Pick<Api, "taskDone" | "taskUndone">,
): Pick<Api, "taskDone" | "taskUndone"> {
    const withMembers = async (
        project: string,
        name: string,
        act: (project: string, name: string) => Promise<string[] | undefined>,
    ) => {
        const refused = memberRefused(projects(), project, name);
        if (refused) {
            throw refused;
        }
        const task = groupTask(projects(), project, name);
        const members = task ? membersNamed(projects(), task) : [];
        const said: string[] = [];
        for (const [repository, member] of members) {
            said.push(...((await act(repository, member)) ?? []));
        }
        said.push(...((await act(project, name)) ?? []));
        return said;
    };
    return {
        taskDone: async (project, name, closeWorkers) => {
            const task = groupTask(projects(), project, name);
            if (task) {
                unpinnedOrThrow(projects(), project, task);
            }
            return withMembers(project, name, (one, task) =>
                inner.taskDone(one, task, closeWorkers),
            );
        },
        taskUndone: async (project, name) => {
            await withMembers(project, name, async (one, task) => {
                await inner.taskUndone(one, task);
                return undefined;
            });
        },
    };
}

/**
 * Makes task `name` of `project` as the core does if `project` is a group, refused for what a
 * group's task cannot take; `null` for anything else, which is made as it always is.
 */
export function groupTaskMake(
    host: GroupHost,
    project: string,
    name: string,
    asked: { branch: string | null; environment: EnvironmentChoice; account: AccountChoice },
): Task | null {
    const group = host.projects().find((one) => one.name === project && one.group);
    if (!group) {
        return null;
    }
    const refused = groupStartRefused(asked.branch, asked.environment, asked.account);
    if (refused) {
        throw refused;
    }
    return sampleGroupTaskMade(host, group, name).task;
}

/**
 * Why the core refuses to start a task in `project` with what was asked, if it is a group and
 * the core does; `null` otherwise.
 */
export function groupStartRefusedIn(
    projects: Project[],
    project: string,
    start: TaskStart,
): Error | null {
    if (!projects.some((one) => one.name === project && one.group)) {
        return null;
    }
    return groupStartRefused(start.branch, start.environment, start.account, start);
}

/**
 * Why the core refuses to make a task in a group with what was asked, if it does: a group's
 * task starts on a new branch, in each repository's own setup, on the main account, from no
 * pull request or issue.
 */
export function groupStartRefused(
    branch: string | null,
    environment: EnvironmentChoice,
    account: AccountChoice,
    start?: Pick<TaskStart, "pull" | "issue" | "tracker_issue">,
): Error | null {
    const refused = (what: string) =>
        new Error(`a group's task cannot take ${what} yet: start it without, or in a repository`);
    if (branch !== null) {
        return refused("an existing branch");
    }
    if (typeof environment === "object") {
        return refused("a named environment");
    }
    if (typeof account === "object") {
        return refused("an account");
    }
    if (start?.pull != null) {
        return refused("a pull request");
    }
    if (start?.issue != null || start?.tracker_issue != null) {
        return refused("an issue");
    }
    return null;
}

/** The sample member's check that runs at first and then fails. */
const MEMBER_FAILING_CHECK = "Unit tests";

/** How long after the sample group is added its storefront member's running check fails. */
export const MEMBER_CHECK_FAILS_AFTER = 20_000;

/** Where the sample storefront member's pull request is. */
const MEMBER_PULL_URL = "https://github.com/example/storefront/pull/421";

/** Its description on GitHub, as it was opened: before fsum's had one to link. */
const MEMBER_PULL_BODY =
    "**Checkout takes payment, its receipt checked by fsum.**\n\n- Add the payment step\n- Round the total the receipt's checksum is taken over";

/** The sample storefront member's pull request, as the core last read it: a check still running. */
function memberPull(): Pull {
    return {
        number: 421,
        title: "Take payment at checkout",
        url: MEMBER_PULL_URL,
        state: "open",
        draft: false,
        review: "review_required",
        checks: [
            {
                name: "Lint",
                workflow: "CI",
                outcome: "passed",
                url: "https://github.com/example/storefront/runs/41",
                required: true,
            },
            {
                name: MEMBER_FAILING_CHECK,
                workflow: "CI",
                outcome: "running",
                url: "https://github.com/example/storefront/runs/42",
                required: true,
            },
        ],
        conflicts: false,
        head: "4e2d9c1b7a8f3e6d5c4b3a2f1e0d9c8b7a6f5e4d",
        base: "main",
        auto_merge: null,
        merge_state: null,
        merged_at: null,
    };
}

/** What the sample storefront member's pull request comes to once its running check failed. */
export interface MemberNews {
    /** The member task whose pull request it is. */
    taskId: number;
    pull: Pull;
    /** The session its news is recorded in: the group task's. */
    sessionId: number;
    change: PullChange;
}

/**
 * The sample storefront member's running check fails, as the core's follower would find it: its
 * pull request as read next, kept on the member task, and the session its news is recorded in,
 * the group task's, written to last of its and its group task's sessions (`session_for_news`).
 * `null` once the group, its session or an open pull request is gone.
 */
export function sampleMemberCheckFailed(projects: Project[]): MemberNews | null {
    const group = projects.find((one) => one.name === SAMPLE_GROUP && one.group);
    const home = group?.tasks.find((one) => one.name === SAMPLE_GROUP_TASK && !one.archived);
    const member = home && membersOf(projects, home.id).find(isPullMember);
    const pull = member?.task.pull;
    const session = home?.sessions[0];
    if (!(member && session && pull?.state === "open")) {
        return null;
    }
    const failed: Pull = {
        ...pull,
        checks: pull.checks.map((check) =>
            check.name === MEMBER_FAILING_CHECK ? { ...check, outcome: "failed" } : check,
        ),
    };
    member.task.pull = failed;
    const change: PullChange = { kind: "checks_failed", checks: [MEMBER_FAILING_CHECK] };
    return { taskId: member.task.id, pull: failed, sessionId: session.id, change };
}

function isPullMember(member: MemberTask): boolean {
    return member.repository.name === PULL_MEMBER;
}

/** The line a description's block of sibling links starts with, as the core writes it. */
export const SIBLINGS_SAID = "Part of one change across repositories, with:";

/**
 * `body` with `url` linked at its end, as the core links a sibling's pull request: a line added
 * to the block of sibling links, or the block added; `null` when `body` holds `url` already.
 */
export function linkedBody(body: string, url: string): string | null {
    if (body.includes(url)) {
        return null;
    }
    const kept = body.trimEnd();
    if (kept.includes(SIBLINGS_SAID)) {
        return `${kept}\n- ${url}`;
    }
    const block = `${SIBLINGS_SAID}\n- ${url}`;
    return kept === "" ? block : `${kept}\n\n${block}`;
}

/** `body` with each of `urls` linked at its end, as a member's draft is; those it holds stay once. */
export function withSiblings(body: string, urls: string[]): string {
    return urls.reduce((linked, url) => linkedBody(linked, url) ?? linked, body);
}

/** The files each sample member changed, by repository. */
const MEMBER_CHANGES: Record<string, FileChange[]> = {
    storefront: [
        { path: "src/checkout/pay.ts", kind: "added", added: 8, removed: 0 },
        { path: "src/checkout/total.ts", kind: "modified", added: 3, removed: 1 },
    ],
    fsum: [
        { path: "src/receipt.rs", kind: "added", added: 8, removed: 0 },
        { path: "src/lib.rs", kind: "modified", added: 1, removed: 0 },
    ],
};

/** Each sample member's diff of each file it changed, by path. */
const MEMBER_DIFFS: Record<string, string> = {
    "src/checkout/pay.ts": `diff --git a/src/checkout/pay.ts b/src/checkout/pay.ts
new file mode 100644
index 0000000..3c4d5e6
--- /dev/null
+++ b/src/checkout/pay.ts
@@ -0,0 +1,8 @@
+import { receipt } from "fsum";
+
+/** Takes payment for an order, its receipt checked by fsum. */
+export async function pay(order: Order): Promise<Receipt> {
+    const paid = await charge(order.total);
+    paid.checksum = receipt(paid.lines);
+    return paid;
+}
`,
    "src/checkout/total.ts": `diff --git a/src/checkout/total.ts b/src/checkout/total.ts
index 7a8b9c0..1d2e3f4 100644
--- a/src/checkout/total.ts
+++ b/src/checkout/total.ts
@@ -4,3 +4,5 @@ export function total(order: Order): number {
     const items = order.items.reduce((sum, item) => sum + item.price, 0);
-    return items + order.shipping;
+    const shipping = order.items.length > 0 ? order.shipping : 0;
+    // What the receipt's checksum is taken over, in cents.
+    return Math.round((items + shipping) * 100) / 100;
 }
`,
    "src/receipt.rs": `diff --git a/src/receipt.rs b/src/receipt.rs
new file mode 100644
index 0000000..9f8e7d6
--- /dev/null
+++ b/src/receipt.rs
@@ -0,0 +1,8 @@
+//! A receipt's checksum, as the storefront's checkout takes it.
+
+use crate::digest;
+
+/// The checksum of a receipt's lines, one after another.
+pub fn receipt(lines: &[&str]) -> String {
+    digest(lines.join("\\n").as_bytes())
+}
`,
    "src/lib.rs": `diff --git a/src/lib.rs b/src/lib.rs
index 2b3c4d5..6e7f8a9 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,4 @@
 mod digest;
+pub mod receipt;
 
 pub use digest::digest;
`,
};

/** A title and a description each sample member's pull request starts from, by repository. */
const MEMBER_DRAFTS: Record<string, PullDraft> = {
    storefront: { title: "Take payment at checkout", body: "- Add the payment step" },
    fsum: { title: "Take a receipt's checksum", body: "- Add `receipt`, over a receipt's lines" },
};

/** The number each sample repository's next pull request takes. */
const NEXT_NUMBERS: Record<string, number> = { storefront: 430, fsum: 18 };

/** How a sample member task's work stands: files not committed, commits not pushed, pushed. */
interface Work {
    changed: number;
    unpushed: number;
    pushed: boolean;
}

/**
 * The sample members' publishing, each in its own repository, as the core does it with that
 * repository's git and `gh`: what is left, committing, pushing, a draft that links the siblings'
 * pull requests, opening one, and linking it from each open sibling's description afterwards.
 * Every other task is the rest of the mock's.
 */
export class MemberPublishing {
    private readonly work = new Map<number, Work>();
    /** Each pull request's description on GitHub, by its address, once written here. */
    private readonly bodies = new Map<string, string>();
    private opened = 0;

    constructor(private readonly projects: () => Project[]) {}

    /** Member task `name` of repository `project`; `null` for any task that is no member. */
    member(project: string, name: string): MemberTask | null {
        const repository = this.projects().find(
            (one) => one.name === project && !(one.chats || one.group),
        );
        const task = repository?.tasks.find(
            (one) => one.name === name && !one.archived && one.group_task !== null,
        );
        return repository && task ? { repository, task } : null;
    }

    /** What has not left a member's worktree. */
    unpublished(member: MemberTask): Unpublished {
        const { changed, unpushed, pushed } = this.workOf(member);
        const branch = member.task.branch;
        return {
            changed,
            unpushed,
            pushed_before: pushed,
            branch,
            branches: [branch],
            rebasing: false,
        };
    }

    commit(member: MemberTask) {
        const work = this.workOf(member);
        work.changed = 0;
        work.unpushed += 1;
    }

    push(member: MemberTask) {
        const work = this.workOf(member);
        work.unpushed = 0;
        work.pushed = true;
    }

    /** What a member's pull request starts from, its siblings' pull requests linked at its end. */
    draft(member: MemberTask, from?: PullDraft): PullDraft {
        const draft = from ?? MEMBER_DRAFTS[member.repository.name] ?? DRAFT_OF_NONE;
        return { ...draft, body: withSiblings(draft.body, this.siblingUrls(member)) };
    }

    /** Opens a member's pull request, kept on its task as the core keeps what it read. */
    open(member: MemberTask, draft: PullDraft, asDraft: boolean): Pull {
        const repository = member.repository.name;
        const number = (NEXT_NUMBERS[repository] ?? 1) + this.opened;
        this.opened += 1;
        const pull: Pull = {
            number,
            title: draft.title,
            url: `https://github.com/example/${repository}/pull/${number}`,
            state: "open",
            draft: asDraft,
            review: asDraft ? null : "review_required",
            // GitHub has started none yet.
            checks: [],
            conflicts: false,
            head: "7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d9c8b",
            base: "main",
            auto_merge: null,
            merge_state: asDraft ? "draft" : null,
            merged_at: null,
        };
        this.bodies.set(pull.url, draft.body);
        member.task.pull = pull;
        return pull;
    }

    /**
     * Links member task `name`'s pull request from each open sibling's description, as the core
     * does: those that hold it already are left; a merged or closed one is not edited. Refused
     * for a task in no group, or one with no pull request.
     */
    linkSiblings(project: string, name: string): SiblingLink[] {
        const member = this.member(project, name);
        if (!member) {
            throw new Error(`task \`${name}\` of \`${project}\` is in no group`);
        }
        const own = member.task.pull;
        if (!own) {
            throw new Error(`task \`${name}\` of \`${project}\` has no pull request to link`);
        }
        return this.siblings(member).flatMap(({ repository, task }) => {
            const pull = task.pull;
            if (pull?.state !== "open") {
                return [];
            }
            const linked = linkedBody(this.description(pull.url), own.url);
            if (linked !== null) {
                this.bodies.set(pull.url, linked);
            }
            const outcome = linked === null ? "already" : "linked";
            const { number, url } = pull;
            return [{ repository: repository.name, number, url, outcome, why: null }];
        });
    }

    /** The description of the pull request at `url` on GitHub, as the sample has it. */
    description(url: string): string {
        return this.bodies.get(url) ?? (url === MEMBER_PULL_URL ? MEMBER_PULL_BODY : "");
    }

    /** The files a member changed: the sample group task's, by repository; none for another. */
    changes({ repository, task }: MemberTask): FileChange[] {
        return task.name === SAMPLE_GROUP_TASK ? (MEMBER_CHANGES[repository.name] ?? []) : [];
    }

    private siblings(member: MemberTask): MemberTask[] {
        const all = membersOf(this.projects(), member.task.group_task ?? -1);
        return all.filter(({ task }) => task.id !== member.task.id);
    }

    /** The addresses of a member's siblings' kept pull requests, open or merged, in order. */
    private siblingUrls(member: MemberTask): string[] {
        return this.siblings(member).flatMap(({ task }) =>
            task.pull && task.pull.state !== "closed" ? [task.pull.url] : [],
        );
    }

    /** How a member's work stands: the sample's as it was set up, until something is done. */
    private workOf({ repository, task }: MemberTask): Work {
        const kept = this.work.get(task.id);
        if (kept) {
            return kept;
        }
        const dirty = task.name === SAMPLE_GROUP_TASK && repository.name === UNCOMMITTED_MEMBER;
        const changed = dirty ? (MEMBER_CHANGES[repository.name]?.length ?? 0) : 0;
        const work = { changed, unpushed: 0, pushed: task.pull !== null };
        this.work.set(task.id, work);
        return work;
    }
}

const DRAFT_OF_NONE: PullDraft = { title: "", body: "" };

/** What publishing asks of the rest of the mock, for every task that is no member. */
type Publishing = Pick<
    Api,
    | "taskUnpublished"
    | "taskCommit"
    | "taskPush"
    | "taskPullDraft"
    | "taskPullMessage"
    | "taskPullCreate"
    | "taskChanges"
    | "taskDiff"
>;

/**
 * Publishing as the core does it with groups: a member task's in its own repository
 * (`MemberPublishing`), any other task's as the rest of the mock has it (`inner`); and linking a
 * member's pull request from its siblings', refused for a task in no group.
 */
export function membersPublishing(
    publishing: MemberPublishing,
    inner: Publishing,
): Publishing & Pick<Api, "taskPullLinkSiblings"> {
    const either = async <T>(
        [project, name]: [string, string],
        mine: (member: MemberTask) => T | Promise<T>,
        theirs: () => Promise<T>,
    ): Promise<T> => {
        const member = publishing.member(project, name);
        return member ? mine(member) : theirs();
    };
    return {
        taskUnpublished: (project, name) =>
            either(
                [project, name],
                (member) => publishing.unpublished(member),
                () => inner.taskUnpublished(project, name),
            ),
        // fsum, whose member has work to commit, has no hooks (`mockPublishHooks.ts`).
        taskCommit: (project, name, message, pastHook) =>
            either<Published>(
                [project, name],
                (member) => {
                    publishing.commit(member);
                    return { outcome: "done" };
                },
                () => inner.taskCommit(project, name, message, pastHook),
            ),
        taskPush: (project, name, pastHook) =>
            either<Published>(
                [project, name],
                (member) => {
                    publishing.push(member);
                    return { outcome: "done" };
                },
                () => inner.taskPush(project, name, pastHook),
            ),
        taskPullDraft: (project, name) =>
            either(
                [project, name],
                (member) => publishing.draft(member),
                () => inner.taskPullDraft(project, name),
            ),
        taskPullMessage: (project, name, session) =>
            either(
                [project, name],
                async (member) =>
                    publishing.draft(member, await inner.taskPullMessage(project, name, session)),
                () => inner.taskPullMessage(project, name, session),
            ),
        taskPullCreate: (project, name, draft, asDraft) =>
            either(
                [project, name],
                (member) => publishing.open(member, draft, asDraft),
                () => inner.taskPullCreate(project, name, draft, asDraft),
            ),
        taskPullLinkSiblings: async (project, name) => publishing.linkSiblings(project, name),
        taskChanges: (project, name) =>
            either(
                [project, name],
                (member) => publishing.changes(member),
                () => inner.taskChanges(project, name),
            ),
        taskDiff: (project, name, path) =>
            either(
                [project, name],
                (): FileDiff => ({
                    text: MEMBER_DIFFS[path] ?? "",
                    truncated: false,
                    ignored: false,
                }),
                () => inner.taskDiff(project, name, path),
            ),
    };
}

/** The title of the sample group task's session. */
const GROUP_SESSION_TITLE = "Take payment in the storefront through fsum's checksums";

const MINUTE = 60_000;
const NOW = Date.now();

/** What fsum's receipt said of its checksum before the second turn of the group's session. */
const RECEIPT_FIRST = `diff --git a/src/receipt.rs b/src/receipt.rs
new file mode 100644
index 0000000..4c5d6e7
--- /dev/null
+++ b/src/receipt.rs
@@ -0,0 +1,8 @@
+//! A receipt's checksum, as the storefront's checkout takes it.
+
+use crate::digest;
+
+/// The checksum of a receipt's lines.
+pub fn receipt(lines: &[&str]) -> String {
+    digest(lines.join("\\n").as_bytes())
+}
`;

/** The second turn of the group's session, saying how fsum's receipt reads its lines. */
const RECEIPT_SECOND = `diff --git a/src/receipt.rs b/src/receipt.rs
index 4c5d6e7..9f8e7d6 100644
--- a/src/receipt.rs
+++ b/src/receipt.rs
@@ -4,3 +4,3 @@ use crate::digest;
 
-/// The checksum of a receipt's lines.
+/// The checksum of a receipt's lines, one after another.
 pub fn receipt(lines: &[&str]) -> String {
`;

/** fsum's README, before the second turn of the group's session and after it. */
const README_BEFORE = `# fsum

Checksums of files and folders, the same on every machine.

## Use

\`fsum::digest(bytes)\` gives the checksum of any bytes.
`;

const README_AFTER = `${README_BEFORE}
\`fsum::receipt(lines)\` gives a receipt's checksum: of its lines, one after another, so that
the storefront's checkout and fsum take it alike.
`;

const README_DIFF = `diff --git a/README.md b/README.md
index 1a2b3c4..5d6e7f8 100644
--- a/README.md
+++ b/README.md
@@ -5,3 +5,6 @@ Checksums of files and folders, the same on every machine.
 ## Use
 
 \`fsum::digest(bytes)\` gives the checksum of any bytes.
+
+\`fsum::receipt(lines)\` gives a receipt's checksum: of its lines, one after another, so that
+the storefront's checkout and fsum take it alike.
`;

/**
 * The sample group task's session's turns: the first changed files in storefront and fsum, the
 * second in fsum alone. Each file is named by its path in the group task's folder, which starts
 * with its member's folder, sorted by path, as the core lists them.
 */
export const GROUP_TURNS: SampleTurn[] = [
    {
        message: 0,
        words: "Take payment at checkout, and have fsum take the receipt's checksum",
        at_ms: NOW - 50 * MINUTE,
        ended: true,
        beside: [],
        files: [
            { path: "fsum/src/lib.rs", kind: "modified", added: 1, removed: 0 },
            { path: "fsum/src/receipt.rs", kind: "added", added: 8, removed: 0 },
            { path: "storefront/src/checkout/pay.ts", kind: "added", added: 8, removed: 0 },
        ],
        skipped: [],
        diffs: {
            "fsum/src/lib.rs": MEMBER_DIFFS["src/lib.rs"] ?? "",
            "fsum/src/receipt.rs": RECEIPT_FIRST,
            "storefront/src/checkout/pay.ts": MEMBER_DIFFS["src/checkout/pay.ts"] ?? "",
        },
    },
    {
        message: 1,
        words: "Say in fsum how a receipt's lines are read",
        at_ms: NOW - 20 * MINUTE,
        ended: true,
        beside: [],
        files: [
            { path: "fsum/README.md", kind: "modified", added: 3, removed: 0 },
            { path: "fsum/src/receipt.rs", kind: "modified", added: 1, removed: 1 },
        ],
        skipped: [],
        diffs: { "fsum/README.md": README_DIFF, "fsum/src/receipt.rs": RECEIPT_SECOND },
        texts: { "fsum/README.md": { old: README_BEFORE, new: README_AFTER } },
    },
];

/** A tool call of the group's session and what came of it. */
function toolCall(id: string, name: string, path: string, said: string): AgentEvent[] {
    return [
        { type: "tool_use", id, name, input: { file_path: path } },
        { type: "tool_result", tool_use_id: id, content: said, is_error: false },
    ];
}

/** What the sample group task's session has said: its two turns, ended. */
function groupConversation(): AgentEvent[] {
    const [first, second] = GROUP_TURNS;
    const done = (duration_ms: number): AgentEvent => ({
        type: "turn_done",
        is_error: false,
        result: null,
        cost_usd: 0.05,
        duration_ms,
    });
    return [
        { type: "user_message", text: first?.words ?? "" },
        {
            type: "text",
            text: "I'll add the payment step in storefront, and the receipt's checksum in fsum.",
        },
        ...toolCall("g1", "Write", "storefront/src/checkout/pay.ts", "Wrote 8 lines"),
        ...toolCall("g2", "Write", "fsum/src/receipt.rs", "Wrote 8 lines"),
        ...toolCall("g3", "Edit", "fsum/src/lib.rs", "Applied 1 edit"),
        { type: "text", text: "Checkout takes payment, and fsum takes the receipt's checksum." },
        done(12_400),
        { type: "user_message", text: second?.words ?? "" },
        ...toolCall("g4", "Edit", "fsum/src/receipt.rs", "Applied 1 edit"),
        ...toolCall("g5", "Edit", "fsum/README.md", "Applied 1 edit"),
        { type: "text", text: "fsum's README and its doc comment say how the lines are read." },
        done(6_800),
    ];
}

/**
 * Who wrote the lines of each sample member's diff, by repository and path (`MEMBER_DIFFS`):
 * fsum's receipt by both turns of the group's session, the rest of what it changed by the first;
 * storefront's payment step by the first, its total earlier than any.
 */
const GROUP_RUNS: Record<string, AuthorRun[]> = {
    "fsum/src/receipt.rs": [
        { from: 1, to: 4, by: { kind: "turns", turns: [{ session: 0, message: 0 }] } },
        { from: 5, to: 5, by: { kind: "turns", turns: [{ session: 0, message: 1 }] } },
        { from: 6, to: 8, by: { kind: "turns", turns: [{ session: 0, message: 0 }] } },
    ],
    "fsum/src/lib.rs": [
        { from: 2, to: 2, by: { kind: "turns", turns: [{ session: 0, message: 0 }] } },
    ],
    "storefront/src/checkout/pay.ts": [
        { from: 1, to: 8, by: { kind: "turns", turns: [{ session: 0, message: 0 }] } },
    ],
};

/** `runs` with the turns they name of the group's session, whose id is only known once added. */
function runsOf(runs: AuthorRun[], session: number): AuthorRun[] {
    return runs.map((run) =>
        run.by.kind === "turns"
            ? {
                  ...run,
                  by: { kind: "turns", turns: run.by.turns.map((turn) => ({ ...turn, session })) },
              }
            : run,
    );
}

/** The sample group task's session, once the group is added. */
function sampleGroupSession(projects: Project[]): { session: Session; home: Task } | null {
    const group = projects.find((one) => one.name === SAMPLE_GROUP && one.group);
    const home = group?.tasks.find((one) => one.name === SAMPLE_GROUP_TASK && !one.archived);
    const session = home?.sessions[0];
    return home && session ? { session, home } : null;
}

/**
 * The turns of the sample group task's session (`GROUP_TURNS`), and who wrote the lines its
 * members' diffs add: the core's walk takes the group's session's turns of each member too.
 */
export function sampleGroupTurns(projects: () => Project[]): MoreTurns {
    return {
        turns: (id) => (sampleGroupSession(projects())?.session.id === id ? GROUP_TURNS : null),
        authors: (project, name, path): LineAuthors | null => {
            const found = sampleGroupSession(projects());
            const member = found
                ? membersOf(projects(), found.home.id).find(
                      ({ repository, task }) => repository.name === project && task.name === name,
                  )
                : undefined;
            const runs = GROUP_RUNS[`${project}/${path}`];
            if (!(found && member && runs)) {
                return null;
            }
            const { id, title } = found.session;
            const turns = GROUP_TURNS.map(({ message, words }) => ({
                session: id,
                place: 0,
                title,
                message,
                words,
            }));
            return { turns, runs: runsOf(runs, id) };
        },
    };
}
