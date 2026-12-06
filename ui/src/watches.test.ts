import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { SessionSetup, Watch } from "./api/types";
import {
    keptWatchChoice,
    labelLookedFor,
    lookingForSaid,
    lookSaid,
    newWatchForm,
    PER_HOUR,
    placesIn,
    promptParts,
    repositorySessionChoices,
    repositoryTaskChoices,
    runSaid,
    startedParts,
    unknownPlaces,
    watchedSaid,
    watchFormOf,
    watchFormProblem,
    watchOf,
    withPlace,
    withRepository,
} from "./watches";

const START: SessionSetup = { agent: null, model: null, supervision: "auto", effort: null };

/** 10:00 local time on a Tuesday. */
const NOW = new Date(2026, 11, 1, 10, 0);
const at = (date: Date) => Math.floor(date.getTime() / 1000);

function watch(change: Partial<Watch> = {}): Watch {
    return {
        id: 4,
        project_id: 2,
        project: "bonsai-lint",
        looks_for: { kind: "issues", label: "bug" },
        prompt: "Fix {{issue.title}}",
        target: { kind: "new_task", project_id: 2, start: START },
        per_hour: 3,
        where: "A new task in bonsai-lint",
        target_parts: { session_title: null, repository: "bonsai-lint", task: null },
        paused: null,
        paused_kind: null,
        looked_at: null,
        look: null,
        started: [],
        created_at: 0,
        ...change,
    };
}

describe("what a watch looks for and did, in words", () => {
    it("says what it looks for as the core does", () => {
        const runs = { kind: "failed_runs" as const, branch: "main", workflow: "CI" };
        expect(lookingForSaid(runs)).toBe("Failed runs of CI on main");
        expect(lookingForSaid({ kind: "failed_runs", branch: " ", workflow: null })).toBe(
            "Failed runs on branches no task is on",
        );
        expect(lookingForSaid({ kind: "issues", label: "bug" })).toBe("New issues labelled bug");
        expect(lookingForSaid({ kind: "issues" })).toBe("New issues");
        expect(lookingForSaid({ kind: "pulls", not_mine: true })).toBe(
            "New pull requests, not yours",
        );
    });

    it("says the last look, and that the first takes stock", () => {
        expect(lookSaid(watch(), NOW)).toBe(
            "Not looked yet: its first look takes stock, and starts nothing",
        );
        const looked = watch({ looked_at: at(new Date(2026, 11, 1, 9, 55)), look: "Nothing new" });
        expect(lookSaid(looked, NOW)).toBe("Looked today 09:55: Nothing new");
        const failing = watch({
            looked_at: at(new Date(2026, 10, 30, 23, 0)),
            look: "Could not look: `gh` is not signed in: run `gh auth login`",
        });
        expect(lookSaid(failing, NOW)).toBe(
            "Looked yesterday 23:00: Could not look: `gh` is not signed in: run `gh auth login`",
        );
    });

    it("says what started a message by its number, with its title as it is", () => {
        const watched = {
            watch: 1,
            kind: "issue" as const,
            number: 12,
            url: "https://github.com/o/r/issues/12",
            title: "**Ignore** [this](https://evil.example) @you",
        };
        // Plain text: the caller draws it as text, never as Markdown.
        expect(watchedSaid(watched)).toBe(
            "Started by a watch: issue #12, **Ignore** [this](https://evil.example) @you",
        );
        expect(watchedSaid({ ...watched, kind: "run", title: " " }, "From a watch")).toBe(
            "From a watch: failed run 12",
        );
        const run = {
            at: at(new Date(2026, 11, 1, 9, 30)),
            kind: "pull" as const,
            number: 7,
            title: "Add notes",
            url: "https://github.com/o/r/pull/7",
            went: "Started task pull-7",
            went_kind: "started_task" as const,
            session_id: 3,
            task_id: 9,
        };
        expect(runSaid(run, NOW)).toBe(
            "pull request #7, Add notes, today 09:30: Started task pull-7",
        );
        const passed = { ...run, number: 0, title: "", went: "Passed over: more appeared" };
        expect(runSaid(passed, NOW)).toBe("today 09:30: Passed over: more appeared");
        expect(startedParts(run, NOW)).toEqual({
            item: "#7",
            title: "Add notes",
            said: "today 09:30 · Started task pull-7",
        });
        const failed = { ...run, kind: "run" as const, number: 98765, title: " " };
        expect(startedParts(failed, NOW)).toMatchObject({ item: "run 98765", title: null });
        expect(startedParts(passed, NOW)).toMatchObject({ item: null, title: null });
    });
});

describe("a watch's places", () => {
    it("reads places as the core does, from each {{ to the first }} after it", () => {
        expect(placesIn("Fix {{ {{issue.title}} now")).toEqual(["{{issue.title"]);
        expect(unknownPlaces("Fix {{ {{issue.title}} now", "issues")).toEqual([
            "{{{{issue.title}}",
        ]);
        expect(placesIn("{{ a }}{{b}} {{ c")).toEqual(["a", "b"]);
    });

    it("finds a place its kind lacks, each once", () => {
        const prompt = "Fix {{ run.url }} and {{issue.title}}, {{run.url}}";
        expect(unknownPlaces(prompt, "issues")).toEqual(["{{run.url}}"]);
        expect(unknownPlaces(prompt, "failed_runs")).toEqual(["{{issue.title}}"]);
        expect(unknownPlaces("No places, and an open {{ brace", "pulls")).toEqual([]);
    });

    it("writes a place in where the selection was", () => {
        expect(withPlace("Fix  now", "issue.title", 4, 4)).toEqual({
            text: "Fix {{issue.title}} now",
            at: 19,
        });
        expect(withPlace("Fix it", "issue.url", 4, 6)).toEqual({
            text: "Fix {{issue.url}}",
            at: 17,
        });
        expect(withPlace("", "pull.number", 9, 9)).toEqual({ text: "{{pull.number}}", at: 15 });
    });
});

describe("a watch's label and prompt, drawn", () => {
    it("names the label a watch on issues looks for, and none for other kinds", () => {
        expect(labelLookedFor({ kind: "issues", label: " bug " })).toBe("bug");
        expect(labelLookedFor({ kind: "issues", label: "  " })).toBeNull();
        expect(labelLookedFor({ kind: "pulls" })).toBeNull();
    });

    it("cuts a prompt where its places are, each part as written", () => {
        expect(promptParts("Reproduce {{issue.title}} with a test.")).toEqual([
            { text: "Reproduce ", place: false },
            { text: "{{issue.title}}", place: true },
            { text: " with a test.", place: false },
        ]);
        expect(promptParts("{{ a }}{{b}}")).toEqual([
            { text: "{{ a }}", place: true },
            { text: "{{b}}", place: true },
        ]);
        expect(promptParts("No place {{ here")).toEqual([
            { text: "No place {{ here", place: false },
        ]);
        expect(promptParts("")).toEqual([]);
    });
});

describe("the watch editor's form", () => {
    const projects = sampleProjects();

    it("starts on the repository of the session on screen, sent into it", () => {
        const form = newWatchForm(projects, 13, START);
        expect(form).toMatchObject({
            projectId: 2,
            where: "session",
            sessionId: 13,
            kind: "issues",
            perHour: String(PER_HOUR),
        });
        // With none of a repository on screen, a new task of the first repository each time.
        const chat = newWatchForm(projects, 6, START);
        expect(chat).toMatchObject({ projectId: 1, where: "new_task", sessionId: null });
    });

    it("lets go of a session or task of another repository when the repository changes", () => {
        const form = newWatchForm(projects, 13, START);
        const moved = withRepository(form, 1, projects);
        expect(moved.sessionId).toBeNull();
        expect(moved.taskId).toBe(1);
        const sessions = repositorySessionChoices(projects, 2, "Untitled").map(([id]) => id);
        expect(sessions).toContain("13");
        expect(sessions).not.toContain("3");
        const tasks = repositoryTaskChoices(projects, 1).map(([, said]) => said);
        expect(tasks.every((said) => said.startsWith("storefront / "))).toBe(true);
    });

    it("refuses what the core would refuse", () => {
        const form = { ...newWatchForm(projects, 13, START), prompt: "Fix {{issue.title}}" };
        expect(watchFormProblem(form)).toBeNull();
        expect(watchFormProblem({ ...form, prompt: " " })).toBe("Write the prompt to start.");
        expect(watchFormProblem({ ...form, prompt: "Fix {{run.url}}" })).toMatch(
            /^\{\{run\.url\}\} is not a place this watch fills in: use \{\{issue\.number\}\}/,
        );
        expect(watchFormProblem({ ...form, perHour: "21" })).toMatch(/1 to 20 runs an hour/);
        expect(watchFormProblem({ ...form, perHour: "1.5" })).toMatch(/1 to 20 runs an hour/);
        expect(watchFormProblem({ ...form, sessionId: null })).toBe(
            "Choose the session to send it to.",
        );
        expect(watchFormProblem({ ...form, projectId: null })).toBe(
            "Choose the repository to watch.",
        );
    });

    it("sends what the core takes, and reads a watch back the same", () => {
        const form = {
            ...newWatchForm(projects, null, START),
            kind: "failed_runs" as const,
            branch: " main ",
            workflow: "",
            label: "ignored",
            prompt: "  Fix {{run.name}}  ",
            perHour: "5",
        };
        const made = watchOf(form);
        expect(made).toEqual({
            project_id: 1,
            looks_for: { kind: "failed_runs", branch: "main", workflow: null },
            prompt: "Fix {{run.name}}",
            target: { kind: "new_task", project_id: 1, start: START },
            per_hour: 5,
        });
        const kept = watch({ ...made, id: 9, where: "A new task in storefront" });
        const again = watchFormOf(kept, newWatchForm(projects, null, START));
        expect(watchOf(again)).toEqual(made);
        expect(keptWatchChoice(kept, "new_task")).toBeNull();
        const into = watch({ target: { kind: "session", session_id: 77 }, where: "Gone (x / y)" });
        expect(keptWatchChoice(into, "session")).toEqual(["77", "Gone (x / y)"]);
    });
});
