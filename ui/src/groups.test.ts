import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { type GroupHost, sampleGroupAdd, sampleGroupTaskMade } from "./api/mockGroups";
import type { Project, Pull, Session, SiblingLink, Task } from "./api/types";
import {
    CHATS,
    inSidebarOrder,
    newTaskPlace,
    newTaskSays,
    repositoriesOf,
    repositoryChoices,
} from "./chats";
import {
    filesByRepository,
    folderSeenFrom,
    groupAddProblem,
    groupSaid,
    groupsOf,
    groupTaskOf,
    groupTaskOfSession,
    hasChanges,
    hasRepository,
    linkFailuresSaid,
    linkRefusedSaid,
    linkSiblingsSaid,
    type MemberTask,
    memberFolder,
    memberHeadSaid,
    memberOfSaid,
    memberPulls,
    memberRows,
    memberSetupSaid,
    membersOf,
    membersRemovedWith,
    memberTicked,
    memberWithPull,
    namedByRepository,
    namesSaid,
    openSiblingPulls,
    pullNamed,
    pullNewsOf,
    removalTarget,
    repositoryNamed,
    repositoryOfPull,
    sharedBranch,
    throughGroupTask,
} from "./groups";
import { kinKept, removalKept } from "./pinned";
import { wordsFor } from "./wording";

const words = wordsFor("plain");

/** The sample, with the group `shop` of fsum and storefront (in that order) and a task in it. */
function withGroup(): { projects: Project[]; group: Project; task: Task } {
    const projects = sampleProjects();
    let id = 1000;
    const host: GroupHost = {
        projects: () => projects,
        task: (project, name, branch, worktree) => {
            id += 1;
            const base = projects[0]?.tasks[0];
            if (!base) {
                throw new Error("the sample has a task");
            }
            return {
                ...structuredClone(base),
                id,
                project_id: project.id,
                name,
                branch,
                worktree_path: worktree,
                sessions: [],
                pinned: false,
                pull: null,
                issue: null,
                tracker_issue: null,
                group_task: null,
            };
        },
        branch: (name) => `you/${name}`,
        newSession: () => ({}) as Session,
    };
    const group = sampleGroupAdd(projects, "shop", ["fsum", "storefront"]);
    const { task } = sampleGroupTaskMade(host, group, "checkout");
    return { projects, group, task };
}

describe("groups", () => {
    it("are told apart from the repositories and the chats, and have no repository", () => {
        const { projects, group } = withGroup();
        expect(groupsOf(projects).map((one) => one.name)).toEqual(["shop"]);
        expect(repositoriesOf(projects).map((one) => one.name)).toEqual([
            "storefront",
            "bonsai-lint",
            "fsum",
        ]);
        expect(hasRepository(group)).toBe(false);
        expect(projects.filter(hasRepository)).toEqual(repositoriesOf(projects));
        expect(repositoryNamed(projects, "fsum")).toBe(true);
        expect(repositoryNamed(projects, "shop")).toBe(false);
        expect(repositoryNamed(projects, "gone")).toBe(false);
    });

    it("have changes to show, their members', as a repository has and a chat has not", () => {
        const { projects, group } = withGroup();
        expect(hasChanges(group)).toBe(true);
        expect(repositoriesOf(projects).every(hasChanges)).toBe(true);
        expect(projects.filter((one) => !hasChanges(one)).map((one) => one.name)).toEqual([CHATS]);
    });

    it("are drawn after the chats, among the repositories in the core's order", () => {
        const { projects } = withGroup();
        const drawn = (list: Project[]) => inSidebarOrder(list).map((one) => one.name);
        expect(drawn(projects)).toEqual([".chats", "storefront", "bonsai-lint", "fsum", "shop"]);
        // Where the core puts the group, after storefront, it is drawn, not after the others.
        const groups = projects.filter((one) => one.group);
        const others = projects.filter((one) => !one.group);
        const moved = [...others.slice(0, 1), ...groups, ...others.slice(1)];
        expect(drawn(moved)).toEqual([".chats", "storefront", "shop", "bonsai-lint", "fsum"]);
        // Pinned, it comes first, as the core lists the pinned first.
        const pinned = [...groups.map((one) => ({ ...one, pinned: true })), ...others];
        expect(drawn(pinned)).toEqual([".chats", "shop", "storefront", "bonsai-lint", "fsum"]);
    });

    it("are offered for a new task after the repositories, said as groups", () => {
        const { projects } = withGroup();
        expect(repositoryChoices(projects, words.noRepository, words.terms.group).at(-1)).toEqual([
            "shop",
            "shop (group)",
        ]);
    });

    it("take a new task as a group's, with none of a repository's pickers", () => {
        const { projects } = withGroup();
        const place = newTaskPlace(projects, "shop", null);
        expect(place.repository).toBeNull();
        expect(place.group?.name).toBe("shop");
        expect(place.home).toBe("shop");
        expect(place.taken).toEqual(["checkout"]);
        // Opened from the group's plus, it is the group's too.
        expect(newTaskPlace(projects, null, "shop").group?.name).toBe("shop");
        expect(newTaskSays(words, null, place.group).hint).toBe(
            "Creates a task for this in each of its repositories, on one branch.",
        );
        expect(newTaskSays(words, null, place.group).send).toBe(words.startTask);
    });

    it("say what they name under the pointer", () => {
        const { group } = withGroup();
        expect(groupSaid(group, words)).toBe("The group shop: fsum, storefront");
        expect(groupSaid(group, wordsFor("colony"))).toBe("The supercolony shop: fsum, storefront");
    });
});

describe("a group's task", () => {
    it("lists its members in the group's order, each under its own repository", () => {
        const { projects, task } = withGroup();
        const members = membersOf(projects, task.id);
        expect(members.map((one) => one.repository.name)).toEqual(["fsum", "storefront"]);
        expect(members.map((one) => one.task.worktree_path)).toEqual([
            "/Users/you/swarmed/shop/checkout/fsum",
            "/Users/you/swarmed/shop/checkout/storefront",
        ]);
        expect(sharedBranch(members)).toBe("you/checkout");
    });

    it("leaves out a member already removed, and says no one branch where they differ", () => {
        const { projects, task } = withGroup();
        const [first, second] = membersOf(projects, task.id);
        if (!(first && second)) {
            throw new Error("two members");
        }
        second.task.branch = "you/elsewhere";
        expect(sharedBranch([first, second])).toBeNull();
        first.task.archived = true;
        expect(membersOf(projects, task.id).map((one) => one.repository.name)).toEqual([
            "storefront",
        ]);
        expect(sharedBranch([])).toBeNull();
    });

    it("is found from each member, and from no other task", () => {
        const { projects, task } = withGroup();
        const [member] = membersOf(projects, task.id);
        expect(member && groupTaskOf(projects, member.task)?.task.id).toBe(task.id);
        expect(member && groupTaskOf(projects, member.task)?.group.name).toBe("shop");
        expect(groupTaskOf(projects, { group_task: null })).toBeNull();
        expect(groupTaskOf(projects, { group_task: 424242 })).toBeNull();
        const home = member && groupTaskOf(projects, member.task);
        expect(home && memberOfSaid(home, words)).toBe("Part of the group task shop/checkout");
    });

    it("is what removing a member asks about, and anything else stays as asked", () => {
        const { projects } = withGroup();
        expect(removalTarget(projects, { project: "fsum", task: "checkout" })).toEqual({
            project: "shop",
            task: "checkout",
        });
        const plain = { project: "storefront", task: "invoice-export" };
        expect(removalTarget(projects, plain)).toBe(plain);
        const repository = { project: "fsum", task: null };
        expect(removalTarget(projects, repository)).toBe(repository);
        const gone = { project: "fsum", task: "gone" };
        expect(removalTarget(projects, gone)).toBe(gone);
    });

    it("takes its members with it when it is removed, and a group takes all of its tasks'", () => {
        const { projects } = withGroup();
        const names = (target: { project: string; task: string | null }) =>
            membersRemovedWith(projects, target).map((one) => one.repository.name);
        expect(names({ project: "shop", task: "checkout" })).toEqual(["fsum", "storefront"]);
        expect(names({ project: "shop", task: null })).toEqual(["fsum", "storefront"]);
        expect(names({ project: "shop", task: "gone" })).toEqual([]);
        expect(names({ project: "storefront", task: "invoice-export" })).toEqual([]);
    });

    it("is what putting a member away or bringing it back acts on", () => {
        const { projects } = withGroup();
        expect(throughGroupTask(projects, "storefront", "checkout")).toEqual({
            project: "shop",
            task: "checkout",
        });
        expect(throughGroupTask(projects, "storefront", "invoice-export")).toEqual({
            project: "storefront",
            task: "invoice-export",
        });
    });

    it("shows each member's repository, branch, worktree and setup", () => {
        const { projects, task } = withGroup();
        const [fsum, storefront] = membersOf(projects, task.id);
        if (!(fsum && storefront)) {
            throw new Error("two members");
        }
        fsum.task.setup = "failed";
        fsum.task.setup_reason = "killed";
        storefront.task.setting_up = { state: "here", step: "hook", began: 0, latest: null };
        const rows = memberRows(projects, task.id);
        expect(rows.map((row) => row.member)).toEqual([fsum, storefront]);
        expect(rows.map(({ member: _member, ...shown }) => shown)).toEqual([
            {
                repository: "fsum",
                task: "checkout",
                branch: "you/checkout",
                worktree: "/Users/you/swarmed/shop/checkout/fsum",
                setup: "Setup failed: killed",
                failed: true,
            },
            {
                repository: "storefront",
                task: "checkout",
                branch: "you/checkout",
                worktree: "/Users/you/swarmed/shop/checkout/storefront",
                setup: "Setting up…",
                failed: false,
            },
        ]);
    });

    it("says a member's setup in its folded card until it is done, else its branch", () => {
        const { projects, task } = withGroup();
        const said = (folded: boolean) =>
            memberRows(projects, task.id).map((row) => memberHeadSaid(row, folded));
        const [fsum] = membersOf(projects, task.id);
        const branch = { said: "you/checkout", of: "branch" };
        expect(said(true)).toEqual([branch, branch]);
        if (fsum) {
            fsum.task.setup = "failed";
            fsum.task.setup_reason = "killed";
        }
        expect(said(true)).toEqual([{ said: "Setup failed: killed", of: "setup" }, branch]);
        expect(said(false)).toEqual([branch, branch]);
    });
});

/** A pull request of the sample's, numbered and in the state asked. */
function pullAt(repository: string, number: number, state: Pull["state"] = "open"): Pull {
    return {
        number,
        title: "Take payment",
        url: `https://github.com/example/${repository}/pull/${number}`,
        state,
        draft: false,
        review: null,
        checks: [],
        conflicts: false,
        head: "0123456789abcdef",
        base: "main",
        auto_merge: null,
        merge_state: null,
        merged_at: null,
    };
}

/** The sample group task's two members, fsum's then storefront's. */
function twoMembers(projects: Project[], task: Task): [MemberTask, MemberTask] {
    const [fsum, storefront] = membersOf(projects, task.id);
    if (!(fsum && storefront)) {
        throw new Error("two members");
    }
    return [fsum, storefront];
}

describe("a group session's turn", () => {
    it("is told by its session, which works in the group task's folder", () => {
        const { projects, group, task } = withGroup();
        const own = projects[0]?.tasks[0]?.sessions[0];
        if (!own) {
            throw new Error("the sample has a session");
        }
        task.sessions = [{ ...own, id: 77, task_id: task.id }];
        expect(groupTaskOfSession(projects, 77)).toEqual({ group, task });
        // A repository's session is none of a group's.
        expect(groupTaskOfSession(projects, own.id)).toBeNull();
        expect(groupTaskOfSession(projects, 404)).toBeNull();
    });

    it("names each member's files under the folder its worktree has in the group task's", () => {
        expect(memberFolder({ worktree_path: "/Users/you/swarmed/shop/checkout/fsum" })).toBe(
            "fsum",
        );
        expect(memberFolder({ worktree_path: "/Users/you/swarmed/shop/checkout/api/" })).toBe(
            "api",
        );
    });

    it("is told a member's files by that folder too, and the member's own sessions are not", () => {
        const { projects, task } = withGroup();
        const [fsum, storefront] = twoMembers(projects, task);
        const own = projects[0]?.tasks[0]?.sessions[0];
        if (!own) {
            throw new Error("the sample has a session");
        }
        task.sessions = [{ ...own, id: 77, task_id: task.id }];
        fsum.task.sessions = [{ ...own, id: 78, task_id: fsum.task.id }];
        expect(folderSeenFrom(projects, 77, fsum.task.id)).toBe("fsum/");
        expect(folderSeenFrom(projects, 77, storefront.task.id)).toBe("storefront/");
        expect(folderSeenFrom(projects, 78, fsum.task.id)).toBe("");
        // The group's task names its files by its members' folders already, and another task has none.
        expect(folderSeenFrom(projects, 77, task.id)).toBe("");
        expect(folderSeenFrom(projects, own.id, own.task_id)).toBe("");
    });

    it("lists its files by repository, in the group's order, each without its folder", () => {
        const { projects, task } = withGroup();
        const members = membersOf(projects, task.id);
        const file = (path: string) => ({ path, kind: "modified" as const });
        // Sorted by path, as the core gives them: storefront's after fsum's.
        const files = [
            file("fsum/src/lib.rs"),
            file("fsum/src/receipt.rs"),
            file("gone/notes.md"),
            file("storefront/src/checkout/pay.ts"),
        ];
        const lists = filesByRepository(files, members);
        const shown = lists.map(({ repository, files: listed }) => [
            repository,
            listed.map((one) => one.shown),
        ]);
        expect(shown).toEqual([
            ["fsum", ["src/lib.rs", "src/receipt.rs"]],
            ["storefront", ["src/checkout/pay.ts"]],
            // Under no member's folder: last, as it is.
            [null, ["gone/notes.md"]],
        ]);
        // Each keeps its path in the folder, which reads it.
        expect(lists[0]?.files[0]?.file).toBe(files[0]);
    });

    it("names the first repositories' files first, and counts the rest after every list", () => {
        const { projects, task } = withGroup();
        // Storefront comes first in this order but sorts after fsum by path, which has many files.
        const members = membersOf(projects, task.id).toReversed();
        const files = [
            ...Array.from({ length: 30 }, (_, at) => ({ path: `fsum/src/${at}.rs` })),
            ...Array.from({ length: 5 }, (_, at) => ({ path: `storefront/src/${at}.ts` })),
        ];
        const { lists, more } = namedByRepository(files, members, 8);
        expect(lists.map(({ repository, files: named }) => [repository, named.length])).toEqual([
            ["storefront", 5],
            ["fsum", 3],
        ]);
        expect(more).toBe(27);
        // Within the limit, every file is named and none is counted.
        const few = namedByRepository(files.slice(27), members, 8);
        expect(few.lists.map(({ files: named }) => named.length)).toEqual([5, 3]);
        expect(few.more).toBe(0);
        expect(namedByRepository([], members, 8)).toEqual({ lists: [], more: 0 });
    });

    it("leaves out a repository it changed nothing in, and a folder named alike", () => {
        const { projects, task } = withGroup();
        const members = membersOf(projects, task.id);
        const lists = filesByRepository(
            [{ path: "fsumx/a.rs" }, { path: "storefront/b.ts" }],
            members,
        );
        expect(lists.map(({ repository }) => repository)).toEqual(["storefront", null]);
        expect(filesByRepository([], members)).toEqual([]);
    });
});

describe("a group's pull requests", () => {
    it("are each member's, in the group's order, none where one has none", () => {
        const { projects, task } = withGroup();
        const [fsum, storefront] = twoMembers(projects, task);
        const open = pullAt("storefront", 421);
        const pulls = { [storefront.task.id]: open, [fsum.task.id]: null };
        expect(memberPulls(projects, pulls, task.id)).toEqual([null, open]);
        expect(memberPulls(projects, {}, task.id)).toEqual([null, null]);
        expect(memberPulls(projects, pulls, storefront.task.id)).toEqual([]);
        expect(pullNamed("storefront", 421)).toBe("storefront#421");
    });

    it("link a member's new one from its siblings' open ones, never from its own", () => {
        const { projects, task } = withGroup();
        const [fsum, storefront] = twoMembers(projects, task);
        const open = pullAt("storefront", 421);
        const pulls = { [storefront.task.id]: open };
        const siblings = openSiblingPulls(projects, pulls, fsum.task);
        expect(siblings).toEqual([{ repository: "storefront", task: storefront.task, pull: open }]);
        expect(linkSiblingsSaid(siblings)).toBe("Link it from storefront#421 too");
        // Its own is no sibling's, and a task in no group has none.
        expect(openSiblingPulls(projects, pulls, storefront.task)).toEqual([]);
        const plain = projects[0]?.tasks[0];
        expect(plain && openSiblingPulls(projects, pulls, plain)).toEqual([]);
    });

    it("leave out a sibling's merged or closed one", () => {
        const { projects, task } = withGroup();
        const [fsum, storefront] = twoMembers(projects, task);
        for (const state of ["merged", "closed"] as const) {
            const pulls = { [storefront.task.id]: pullAt("storefront", 421, state) };
            expect(openSiblingPulls(projects, pulls, fsum.task)).toEqual([]);
        }
    });

    it("name each sibling in the box, as a sentence lists them", () => {
        const one = { repository: "api", task: {} as Task, pull: pullAt("api", 12) };
        const two = { repository: "web", task: {} as Task, pull: pullAt("web", 7) };
        expect(linkSiblingsSaid([one, two])).toBe("Link it from api#12 and web#7 too");
    });

    it("say the siblings a new one could not be linked from, with gh's words", () => {
        const link = (repository: string, number: number, outcome: SiblingLink["outcome"]) => ({
            repository,
            number,
            url: `https://github.com/example/${repository}/pull/${number}`,
            outcome,
            why: outcome === "failed" ? "HTTP 403: Resource not accessible" : null,
        });
        expect(
            linkFailuresSaid([link("api", 12, "linked"), link("web", 7, "already")], words),
        ).toBeNull();
        expect(linkFailuresSaid([link("api", 12, "failed"), link("web", 7, "linked")], words)).toBe(
            "The pull request is open, but it could not be linked from api#12 (HTTP 403: Resource not accessible).",
        );
        const quiet = { ...link("web", 7, "failed"), why: null };
        expect(linkFailuresSaid([link("api", 12, "failed"), quiet], wordsFor("colony"))).toBe(
            "The offering is open, but it could not be linked from api#12 (HTTP 403: Resource not accessible) and web#7.",
        );
    });

    it("say a link refused as a whole, with the core's words", () => {
        expect(linkRefusedSaid("gh is not signed in", words)).toBe(
            "The pull request is open, but it could not be linked from its siblings: gh is not signed in",
        );
    });

    it("tell whose a line of the group task's session is of, by the pull request's address", () => {
        const { projects, group, task } = withGroup();
        const [fsum, storefront] = twoMembers(projects, task);
        const open = pullAt("storefront", 421);
        const pulls = { [storefront.task.id]: open, [fsum.task.id]: null };
        expect(memberWithPull(projects, pulls, task.id, open.url)).toEqual(storefront);
        expect(memberWithPull(projects, pulls, task.id, pullAt("fsum", 18).url)).toBeNull();
        expect(pullNewsOf(projects, pulls, { project: group, task }, open.url)).toEqual({
            project: "storefront",
            task: storefront.task,
            repository: "storefront",
            pull: open,
        });
        // Of no member's kept one, it is the group task's own, which has none, named by the
        // repository in its address.
        const elsewhere = pullAt("fsum", 18).url;
        expect(pullNewsOf(projects, pulls, { project: group, task }, elsewhere)).toEqual({
            project: "shop",
            task,
            repository: "fsum",
            pull: null,
        });
        const odd = "https://example.com/pulls/18";
        expect(pullNewsOf(projects, pulls, { project: group, task }, odd).repository).toBeNull();
    });

    it("read the repository a pull request's address names", () => {
        expect(repositoryOfPull("https://github.com/example/storefront/pull/421")).toBe(
            "storefront",
        );
        expect(repositoryOfPull("https://github.example.com/team/api/pull/12/files")).toBe("api");
        expect(repositoryOfPull("https://github.com/example/storefront/issues/421")).toBeNull();
        expect(repositoryOfPull("not an address")).toBeNull();
    });

    it("leave a repository's task's line its own", () => {
        const { projects } = withGroup();
        const [storefront] = projects;
        const own = storefront?.tasks[0];
        if (!(storefront && own)) {
            throw new Error("the sample has a task");
        }
        const open = pullAt("storefront", 412);
        const pulls = { [own.id]: open };
        expect(pullNewsOf(projects, pulls, { project: storefront, task: own }, open.url)).toEqual({
            project: "storefront",
            task: own,
            repository: null,
            pull: open,
        });
    });
});

describe("a pin on a group's task or one of its members", () => {
    /** The member of `task` in `repository`, as the tree holds it. */
    const memberIn = (projects: Project[], task: Task, repository: string): Task => {
        const found = membersOf(projects, task.id).find(
            (one) => one.repository.name === repository,
        );
        if (!found) {
            throw new Error(`no member in ${repository}`);
        }
        return found.task;
    };
    /** Why removing what the × on `project`'s task `task` asks about is refused. */
    const removingKept = (projects: Project[], project: string, task: string | null) => {
        const asked = removalTarget(projects, { project, task });
        const home = projects.find((one) => one.name === asked.project);
        return home ? removalKept(projects, home, asked.task, words) : null;
    };

    it("keeps nothing while none is pinned", () => {
        const { projects, task } = withGroup();
        expect(kinKept(projects, task, words)).toBeNull();
        expect(removingKept(projects, "shop", null)).toBeNull();
        expect(removingKept(projects, "shop", "checkout")).toBeNull();
    });

    it("keeps the group's task and the group while a member is pinned, naming its repository", () => {
        const { projects, task } = withGroup();
        memberIn(projects, task, "storefront").pinned = true;
        const kept = "Its task in storefront is pinned: unpin it first";
        expect(kinKept(projects, task, words)).toBe(kept);
        expect(kinKept(projects, task, words, false)).toBe(
            "Its task in storefront is pinned: unpin it in Swarmed on the Mac",
        );
        expect(removingKept(projects, "shop", "checkout")).toBe(kept);
        // The member's × asks about the group's task, which the same pin keeps.
        expect(removingKept(projects, "storefront", "checkout")).toBe(kept);
        expect(removingKept(projects, "shop", null)).toBe(
            "The task in storefront of its task checkout is pinned: unpin it first",
        );
    });

    it("keeps them while an open session of a member is pinned", () => {
        const { projects, task } = withGroup();
        const pinned = { id: 77, pinned: true, title: "Checksums" } as Session;
        memberIn(projects, task, "fsum").sessions = [pinned];
        const kept = "The session “Checksums” of its task in fsum is pinned: unpin it first";
        expect(kinKept(projects, task, words)).toBe(kept);
        // A session's pin can be taken off in a window elsewhere too.
        expect(kinKept(projects, task, words, false)).toBe(kept);
        expect(removingKept(projects, "shop", null)).toBe(
            "The session “Checksums” of the task in fsum of its task checkout is pinned: unpin it first",
        );
    });

    it("says the group's task's own pin first, and a member put away keeps nothing by its own", () => {
        const { projects, task } = withGroup();
        Object.assign(memberIn(projects, task, "fsum"), { pinned: true, done_at: 1 });
        expect(kinKept(projects, task, words)).toBeNull();
        memberIn(projects, task, "storefront").pinned = true;
        task.pinned = true;
        expect(kinKept(projects, task, words)).toBe("Pinned: unpin it first");
    });
});

describe("a member's setup, in a few words", () => {
    const of = (setup: Task["setup"], setting_up: Task["setting_up"], reason: string | null) =>
        memberSetupSaid({ setup, setting_up, setup_reason: reason });

    it("says each state, and marks a failure or a cut", () => {
        expect(of("ok", null, null)).toEqual({ said: "Set up", failed: false });
        expect(of("pending", { state: "elsewhere" }, null)).toEqual({
            said: "Setting up in another Swarmed…",
            failed: false,
        });
        expect(of("pending", { state: "interrupted" }, null).failed).toBe(true);
        expect(of("failed", null, null)).toEqual({
            said: "Setup failed: it did not finish",
            failed: true,
        });
    });
});

describe("names in a sentence", () => {
    it("are listed with commas and a last and", () => {
        expect(namesSaid([])).toBe("");
        expect(namesSaid(["fsum"])).toBe("fsum");
        expect(namesSaid(["fsum", "storefront"])).toBe("fsum and storefront");
        expect(namesSaid(["a", "b", "c"])).toBe("a, b and c");
    });
});

describe("adding a group", () => {
    const projects = sampleProjects();

    it("asks for a name free of every project's and at least two repositories", () => {
        expect(groupAddProblem(projects, " ", ["fsum", "storefront"], words)).toBe(
            "Name the group.",
        );
        expect(groupAddProblem(projects, "fsum", ["fsum", "storefront"], words)).toBe(
            "Something is called fsum already.",
        );
        expect(groupAddProblem(projects, "shop", ["fsum"], words)).toBe(
            "Tick at least 2 repositories.",
        );
        expect(groupAddProblem(projects, "shop", ["fsum", "fsum"], words)).toBe(
            "Tick at least 2 repositories.",
        );
        expect(groupAddProblem(projects, " shop ", ["fsum", "storefront"], words)).toBeNull();
    });

    it("keeps the repositories ticked in the order they are listed", () => {
        const listed = ["storefront", "bonsai-lint", "fsum"];
        expect(memberTicked(listed, [], "fsum", true)).toEqual(["fsum"]);
        expect(memberTicked(listed, ["fsum"], "storefront", true)).toEqual(["storefront", "fsum"]);
        expect(memberTicked(listed, ["storefront", "fsum"], "storefront", false)).toEqual(["fsum"]);
    });
});
