import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { Project } from "./api/types";
import {
    BRANCH_FITS,
    BRANCH_ROOM,
    branchAsked,
    branchChoiceList,
    branchesRead,
    branchShown,
    CHATS,
    chatsOf,
    inSidebarOrder,
    isChats,
    newTaskPlace,
    newTaskRepository,
    newTaskSays,
    placeName,
    repositoriesOf,
    repositoryChoices,
} from "./chats";
import { wordsFor } from "./wording";

const projects = sampleProjects();
const words = wordsFor("plain");

/** The sample without its chats, as a window shows it before the first chat is made. */
const noChats = repositoriesOf(projects);

/** A repository named what the window calls the chats. */
function general(): Project {
    return {
        id: 99,
        name: "general",
        repo_path: "/Users/you/code/general",
        chats: false,
        group: false,
        members: [],
        tasks: [],
        has_note: false,
        cloud: [],
        pinned: false,
        muted: false,
    };
}

describe("the chats and the repositories", () => {
    it("are told apart by the flag, not by what the window calls them", () => {
        const all = [...projects, general()];
        expect(chatsOf(all)?.name).toBe(CHATS);
        expect(repositoriesOf(all).map((one) => one.name)).toEqual([
            "storefront",
            "bonsai-lint",
            "fsum",
            "general",
        ]);
        expect(chatsOf(noChats)).toBeUndefined();
        expect(isChats(CHATS)).toBe(true);
        expect(isChats("general")).toBe(false);
    });

    it("are listed with the chats first, wherever the core keeps them", () => {
        // The sample keeps the chats last, as the core does a home made after a repository.
        expect(projects.at(-1)?.chats).toBe(true);
        expect(inSidebarOrder(projects).map((one) => one.name)).toEqual([
            CHATS,
            "storefront",
            "bonsai-lint",
            "fsum",
        ]);
        expect(inSidebarOrder(noChats)).toEqual(noChats);
    });

    it("ask for an existing branch only in a repository", () => {
        const repository = noChats[0] ?? null;
        expect(branchAsked(repository, "main", "new")).toBe("main");
        expect(branchAsked(repository, "new", "new")).toBeNull();
        // One picked for a repository before is not sent for a chat.
        expect(branchAsked(null, "main", "new")).toBeNull();
    });

    it("offer a repository's branches only once read for it, never another's", () => {
        const storefront = { base: "origin/main", existing: ["feature/vat-export"] };
        const read = { project: "storefront", choices: storefront };
        expect(branchesRead(read, "storefront")).toEqual({ choices: storefront, loading: false });
        // Another repository picked: the list read for storefront is not its own.
        expect(branchesRead(read, "fsum")).toEqual({ choices: null, loading: true });
        // Nothing read yet, as just after a repository is picked.
        expect(branchesRead(null, "fsum")).toEqual({ choices: null, loading: true });
        // A read that failed is done: only a new branch is left to start on.
        const failed = { project: "fsum", choices: null };
        expect(branchesRead(failed, "fsum")).toEqual({ choices: null, loading: false });
        // A chat has no branches to read.
        expect(branchesRead(null, undefined)).toEqual({ choices: null, loading: false });
        expect(branchesRead(read, undefined)).toEqual({ choices: null, loading: false });
    });

    it("offer a new branch whatever is typed, then each existing one by its exact name", () => {
        const offered = branchChoiceList(["feature/vat-export", "Main"], "", "New branch");
        expect(offered).toEqual([
            { value: "", label: "New branch", always: true },
            { value: "feature/vat-export", label: "feature/vat-export" },
            { value: "Main", label: "Main" },
        ]);
        // The one chosen goes to the core as it is, case and all.
        const chosen = offered[2]?.value ?? "";
        expect(branchAsked(noChats[0] ?? null, chosen, "")).toBe("Main");
    });

    it("show the chats under the style's heading, and a repository by its name", () => {
        expect(placeName(CHATS, words)).toBe("General");
        expect(placeName("general", words)).toBe("general");
        expect(placeName(CHATS, wordsFor("colony"))).toBe("Commons");
    });
});

describe("where a new task goes", () => {
    it("is no repository unless one was picked or the view was opened for one", () => {
        expect(newTaskRepository(projects, null, null)).toBeNull();
        expect(newTaskRepository(projects, null, "bonsai-lint")?.name).toBe("bonsai-lint");
        expect(newTaskRepository(projects, "fsum", "bonsai-lint")?.name).toBe("fsum");
        // Picking no repository, or opening the view from a chat, is a chat.
        expect(newTaskRepository(projects, CHATS, "bonsai-lint")).toBeNull();
        expect(newTaskRepository(projects, null, CHATS)).toBeNull();
        // A repository that is gone leaves none picked.
        expect(newTaskRepository(projects, null, "removed")).toBeNull();
    });

    it("takes the names of the tasks there, or of the chats", () => {
        const chat = newTaskPlace(projects, null, null);
        expect(chat).toEqual({
            repository: null,
            group: null,
            home: CHATS,
            taken: ["what-is-a-monad"],
        });
        // Before the first chat there are none to step past.
        expect(newTaskPlace(noChats, null, null).taken).toEqual([]);
        const task = newTaskPlace(projects, null, "storefront");
        expect(task.home).toBe("storefront");
        expect(task.taken).toContain("fix-login-redirect");
        // A repository called what the chats are called is a repository.
        const named = newTaskPlace([...projects, general()], "general", null);
        expect(named.repository?.name).toBe("general");
        expect(named.taken).toEqual([]);
    });

    it("offers no repository first in the picker, then each repository", () => {
        expect(repositoryChoices(projects, words.noRepository)).toEqual([
            [CHATS, "No repository"],
            ["storefront", "storefront"],
            ["bonsai-lint", "bonsai-lint"],
            ["fsum", "fsum"],
        ]);
    });

    it("says what sending does for a task and for a chat", () => {
        expect(newTaskSays(words, null)).toEqual({
            placeholder: "Ask anything",
            hint: words.newChatHint,
            send: "New chat",
        });
        const storefront = newTaskRepository(projects, "storefront", null);
        expect(newTaskSays(words, storefront).hint).toBe(words.newTaskHint);
        expect(newTaskSays(wordsFor("colony"), storefront).send).toBe("New brood");
    });
});

describe("branchShown", () => {
    it("says a new branch is made from the base, quietly, then the base", () => {
        expect(branchShown("", "", "origin/main", wordsFor("colony"))).toEqual({
            prefix: "New strain from",
            name: "origin/main",
            title: "New strain from origin/main",
        });
    });

    it("says an existing branch is one, then its name", () => {
        expect(branchShown("fix-login", "", "origin/main", wordsFor("plain"))).toEqual({
            prefix: "Branch",
            name: "fix-login",
            title: "fix-login",
        });
    });

    it("names no base while the branches are read, and says so under the pointer", () => {
        expect(branchShown("", "", null, wordsFor("plain"))).toEqual({
            prefix: "New branch from",
            name: null,
            title: "Reading the branches…",
        });
    });

    it("names a branch whole under the pointer, however much of it the chip's room shows", () => {
        const plain = wordsFor("plain");
        expect(branchShown("", "", "upstream/release-2026", plain).title).toBe(
            "New branch from upstream/release-2026",
        );
        expect(branchShown("shop-118-invoices", "", "origin/main", plain).title).toBe(
            "shop-118-invoices",
        );
    });
});

describe("BRANCH_ROOM", () => {
    it("holds origin/master whole, in the chip's mono font, whatever the chip shows", () => {
        expect(BRANCH_FITS).toBe("origin/master");
        expect(BRANCH_ROOM).toBe("13ch");
    });

    it("leaves origin/main room to spare and cuts origin/develop short", () => {
        const room = Number.parseInt(BRANCH_ROOM, 10);
        expect("origin/main".length).toBeLessThan(room);
        expect("origin/develop".length).toBeGreaterThan(room);
    });
});
