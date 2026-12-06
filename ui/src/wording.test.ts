import { describe, expect, it } from "vitest";
import codingAgents from "../../docs/coding-agents.md?raw";
import {
    activityWords,
    capitalized,
    dictionary,
    pickWord,
    searchTerms,
    statusKind,
    uncapitalized,
    withArticle,
    wordsFor,
} from "./wording";

describe("wordsFor", () => {
    it("keeps the plain words in the plain style", () => {
        const words = wordsFor("plain");
        expect(words.newSession).toBe("New session");
        expect(words.overview).toBe("");
        expect(words.newTask).toBe("What should the agent work on?");
        expect(words.status.idle).toEqual(["Idle"]);
        expect(words.status.working).toEqual(["Working"]);
    });

    it("uses the default style's words before the settings are read", () => {
        expect(wordsFor(undefined)).toEqual(wordsFor("colony"));
    });

    it("names things after the swarm in the Swarm style", () => {
        const words = wordsFor("swarm");
        expect(words.overview).toBe("Hive");
        expect(words.newSession).toBe("Spawn a session");
        expect(words.noSessions).toBe("Nothing spawned yet");
        expect(words.newTask).toBe("What should the swarm work on?");
        expect(words.status.idle).toEqual(["Dormant"]);
        expect(words.status.unread).toEqual(["Hatched"]);
        expect(words.status.working).toEqual(["Mutating", "Incubating"]);
    });

    it("names the installed version as an evolution in the swarm's styles", () => {
        expect(wordsFor("plain").versionTag("0.2.1")).toBe("v0.2.1");
        expect(wordsFor("plain").versionName("0.2.1")).toBe("Version 0.2.1");
        expect(wordsFor("swarm").versionTag("0.2.1")).toBe("e0.2.1");
        expect(wordsFor("colony").versionName("0.2.1")).toBe("Evolution 0.2.1");
    });

    it("counts in the swarm's terms", () => {
        expect(wordsFor("plain").needYou(1)).toBe("1 session needs you");
        expect(wordsFor("plain").needYou(3)).toBe("3 sessions need you");
        expect(wordsFor("plain").unread(2)).toBe("2 unread");
        expect(wordsFor("swarm").needYou(1)).toBe("1 awaits you");
        expect(wordsFor("swarm").needYou(3)).toBe("3 await you");
        expect(wordsFor("swarm").unread(2)).toBe("2 hatched");
        expect(wordsFor("swarm").noTasks).toBe("The nest is empty");
    });

    it("renames the tree only when asked to", () => {
        expect(wordsFor("swarm").addRepository).toBe("Add repository");
        expect(wordsFor("swarm").closed(2)).toBe("2 closed");
        const colony = wordsFor("colony");
        expect(colony.addRepository).toBe("Found a colony");
        expect(colony.startTask).toBe("New brood");
        expect(colony.closed(2)).toBe("2 burrowed");
        expect(colony.reopen).toBe("Unburrow");
        // Everything else is the swarm's.
        expect(colony.status).toEqual(wordsFor("swarm").status);
    });

    it("has other words for what the agent is doing, and leaves the rest alone", () => {
        expect(activityWords(wordsFor("plain"), "Thinking")).toEqual(["Thinking"]);
        expect(activityWords(wordsFor("swarm"), "Thinking")).toContain("Gestating");
        expect(activityWords(wordsFor("swarm"), "Running Bash")).toEqual(["Running Bash"]);
    });

    it("never leaves a status without a word", () => {
        for (const style of ["plain", "swarm", "colony"] as const) {
            for (const words of Object.values(wordsFor(style).status)) {
                expect(words.length).toBeGreaterThan(0);
            }
        }
    });
});

describe("inBackground", () => {
    it("says what runs in the background, each kind counted and none left out", () => {
        const plain = wordsFor("plain").inBackground;
        expect(plain({ agents: 2, commands: 1 })).toBe("2 sub-agents, 1 command in the background");
        expect(plain({ agents: 1, commands: 0 })).toBe("1 sub-agent in the background");
        expect(plain({ agents: 0, commands: 3 })).toBe("3 commands in the background");
        const swarm = wordsFor("swarm").inBackground;
        expect(swarm({ agents: 2, commands: 1 })).toBe(
            "2 hatchlings foraging, 1 command left running",
        );
        expect(swarm({ agents: 0, commands: 1 })).toBe("1 command left running");
    });
});

describe("statusKind", () => {
    it("counts unread only for an idle session", () => {
        expect(statusKind("idle", true)).toBe("unread");
        expect(statusKind("idle", false)).toBe("idle");
        expect(statusKind("working", true)).toBe("working");
        expect(statusKind("errored", true)).toBe("errored");
    });
});

describe("pickWord", () => {
    it("spreads the rolls evenly over the words", () => {
        const words = ["Mutating", "Incubating"];
        expect(pickWord(words, 0)).toBe("Mutating");
        expect(pickWord(words, 0.49)).toBe("Mutating");
        expect(pickWord(words, 0.5)).toBe("Incubating");
        expect(pickWord(words, 0.999)).toBe("Incubating");
    });

    it("stays within the list whatever the roll", () => {
        expect(pickWord(["Idle"], 0.7)).toBe("Idle");
        expect(pickWord(["a", "b"], 1)).toBe("b");
        expect(pickWord(["a", "b"], -1)).toBe("a");
        expect(pickWord([], 0.3)).toBe("");
    });

    it("renames closing a session and the environments in the swarm's styles only", () => {
        expect(wordsFor("plain").closeSession).toBe("Close session");
        expect([wordsFor("plain").archiveSession, wordsFor("plain").deleteSession]).toEqual([
            "Archive",
            "Delete",
        ]);
        expect(wordsFor("plain").environments).toBe("Environments");
        for (const style of ["swarm", "colony"] as const) {
            expect(wordsFor(style).closeSession).toBe("Terminate spawn");
            expect(wordsFor(style).closeAsk).toBe("Terminate this spawn?");
            // Put away with its conversation kept, or gone for good.
            expect(wordsFor(style).archiveSession).toBe("Burrow");
            expect(wordsFor(style).files).toBe("Tunnels");
            expect(wordsFor(style).forkAll).toBe("Split this spawn");
            expect(wordsFor(style).deleteSession).toBe("Cull");
            expect(wordsFor(style).environment).toBe("Spawning pool");
        }
    });

    it("says Go on after an error in every style, apart from waking a snoozed session", () => {
        for (const style of ["plain", "swarm", "colony"] as const) {
            expect(wordsFor(style).goOn).toBe("Go on");
            expect(wordsFor(style).goOn).not.toBe(wordsFor(style).wake);
        }
    });

    it("puts the right article before a name", () => {
        expect(withArticle("Environment")).toBe("an environment");
        expect(withArticle("Spawning pool")).toBe("a spawning pool");
    });

    it("has the swarm's own words for a turn's end, a stack and the time worked", () => {
        expect(wordsFor("plain").stack.starting).toBe("Stack starting");
        expect(wordsFor("colony").stack).toEqual({
            stopped: "Pool dormant",
            starting: "Pool gestating",
            running: "Pool thriving",
        });
        expect(wordsFor("swarm").turnDone).toBe("Molt complete");
        expect(wordsFor("swarm").timeWorked).toBe("Time mutating");
    });
});

describe("dictionary", () => {
    const named = (style: "plain" | "swarm" | "colony") =>
        Object.fromEntries(dictionary(style).map((term) => [term.swarm, term.plain]));

    it("has nothing to explain in the plain style", () => {
        expect(dictionary("plain")).toEqual([]);
    });

    it("explains the swarm's words, and leaves git's to the colony", () => {
        const swarm = named("swarm");
        expect(swarm.Spawn).toBe("Session");
        expect(swarm["Evolution Chamber"]).toBe("Settings");
        expect(swarm.Cell).toBeUndefined();
        const colony = named("colony");
        expect(colony.Cell).toBe("Worktree");
        expect(colony.Strain).toBe("Branch");
        expect(colony.Offering).toBe("Pull request");
        expect(colony.Symbionts).toBe("MCP servers");
    });

    it("lists its words from A to Z", () => {
        const words = dictionary("colony").map((term) => term.swarm);
        expect(words).toEqual([...words].sort((a, b) => a.localeCompare(b)));
    });

    it("finds a word by either name or by what it means, ignoring case", () => {
        const terms = dictionary("colony");
        expect(searchTerms(terms, "WORKTREE").map((term) => term.swarm)).toContain("Cell");
        expect(searchTerms(terms, "github").map((term) => term.swarm)).toContain("Offering");
        expect(searchTerms(terms, "  ")).toEqual(terms);
        expect(searchTerms(terms, "zzz")).toEqual([]);
    });

    it("explains the castes in both of the swarm's styles", () => {
        for (const style of ["swarm", "colony"] as const) {
            expect(named(style)).toMatchObject({
                Caste: "Role",
                Queen: "Architect",
                Broodkeeper: "Planner",
                Worker: "Implementer",
                Sentinel: "Reviewer",
            });
        }
    });

    it("says what each caste is for as the roles table of the docs does", () => {
        const rows = [...codingAgents.matchAll(/^\| `(\w+)` \| (.+) \|$/gm)].filter(([, name]) =>
            ["architect", "planner", "implementer", "reviewer"].includes(name ?? ""),
        );
        expect(rows).toHaveLength(4);
        const terms = dictionary("colony");
        for (const [, name = "", what = ""] of rows) {
            const role = terms.find((term) => term.plain.toLowerCase() === name);
            expect(role?.meaning).toContain(`${capitalized(what)}.`);
        }
    });

    it("finds a caste by its name, its plain name or the short form on its row", () => {
        const terms = dictionary("swarm");
        const found = (query: string) => searchTerms(terms, query).map((term) => term.swarm);
        expect(found("queen")).toContain("Queen");
        expect(found("brood")).toContain("Broodkeeper");
        expect(found("worker")).toContain("Worker");
        expect(found("GUARD")).toContain("Sentinel");
        expect(found("planner")).toContain("Broodkeeper");
        expect(found("Reviewer")).toContain("Sentinel");
        // Where the short form is not the name, the entry says so.
        expect(terms.find((term) => term.swarm === "Sentinel")?.meaning).toContain("“guard”");
        expect(terms.find((term) => term.swarm === "Queen")?.meaning).not.toContain("“queen”");
    });

    it("explains the states, relations and actions of each style, and only there", () => {
        const swarm = named("swarm");
        expect(swarm).toMatchObject({
            Serves: "Works for",
            "Serving it": "Working for it",
            "Sent out by": "Started by",
            "Split this spawn": "Fork this conversation",
            "Split from here": "Fork from here",
            "Rewind to here": "Edit from here",
            "Terminate spawn": "Close session",
            "Pool thriving": "Stack running",
            Culled: "Stopped",
            "Gestating, Digesting, Brooding": "Thinking",
            Evolve: "Update",
            Spin: "Generate",
            "Molt complete": "Turn finished",
        });
        expect(swarm.Hunger).toBeUndefined();
        expect(swarm.Rouse).toBeUndefined();
        expect(swarm["New brood"]).toBeUndefined();
        expect(named("colony")).toMatchObject({
            "New brood": "New task",
            "Found a colony": "Add repository",
            "Consumed by this spawn": "Spent in this session",
            "Molt complete": "Turn finished",
            Hunger: "Usage",
            "Hunger limits": "Usage limits",
            "Borrowed biomass": "Extra usage",
            Sealed: "Done",
            Hibernating: "Snoozed",
            Rouse: "Wake",
            Burrowed: "Closed",
            Unburrow: "Reopen",
        });
    });

    it("explains each thing a word stands for", () => {
        const plainOf = (word: string) =>
            dictionary("colony")
                .filter((term) => term.swarm === word)
                .map((term) => term.plain);
        // A session deleted, and something left running stopped.
        expect(plainOf("Cull")).toEqual(["Delete", "Stop"]);
        expect(plainOf("Foraging")).toEqual(["At work", "Running"]);
        expect(plainOf("Returned")).toEqual(["Done", "Finished"]);
        // A change in a commit, and a task put away.
        expect(plainOf("Sealed")).toEqual(["Committed", "Done"]);
        const incubating = searchTerms(dictionary("colony"), "incubating");
        expect(incubating.map((term) => term.plain)).toEqual(["Setting up", "Working"]);
    });

    it("never lists one word for one thing twice", () => {
        for (const style of ["swarm", "colony"] as const) {
            const keys = dictionary(style).map((term) => `${term.swarm}-${term.plain}`);
            expect(new Set(keys).size).toBe(keys.length);
        }
    });
});

describe("uncapitalized", () => {
    it("starts a sentence small, to go on after a colon", () => {
        expect(uncapitalized("Takes this spawn back")).toBe("takes this spawn back");
    });

    it("leaves a word written in capitals throughout", () => {
        expect(uncapitalized("MCP servers start")).toBe("MCP servers start");
        expect(uncapitalized("A sentence")).toBe("a sentence");
    });
});
