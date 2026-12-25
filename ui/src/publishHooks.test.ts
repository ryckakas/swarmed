import { describe, expect, it } from "vitest";
import type { HookRun, Unpublished } from "./api/types";
import {
    canGoPast,
    foldedSaid,
    hookHeadline,
    hookHeard,
    hookMarkSaid,
    hookMessage,
    hooksAnswered,
    hooksDoubted,
    hookTime,
    hookWhose,
    missesOutput,
    movedOn,
    NO_HOOKS,
    pastSaid,
    stopSaid,
    type TaskHooks,
    usersUnderWay,
    wentPast,
    withoutDone,
} from "./publishHooks";
import { KEPT_BYTES } from "./setup";
import { wordsFor } from "./wording";

const bytes = (text: string) => new TextEncoder().encode(text).length;

/** What every run of these tests has, whatever its state. */
type Told = Partial<Omit<HookRun, "state">>;

function base(told: Told) {
    const output = told.output ?? "";
    const from = told.from ?? 0;
    const to = from + bytes(output);
    const plain = { id: 1, task_id: 7, hook: "commit" as const, session: null };
    return { ...plain, began: 1000, took: null, output, from, to, ...told };
}

const waiting = (told: Told = {}): HookRun => ({ ...base(told), state: "waiting" });
const running = (told: Told = {}): HookRun => ({ ...base(told), state: "running" });
const passed = (told: Told = {}): HookRun => ({
    ...base({ took: 4000, ...told }),
    state: "passed",
});
const failed = (told: Told = {}): HookRun => ({
    ...base({ took: 4000, ...told }),
    state: "failed",
    reason: "`commit` failed: it exited with status 1.",
});
const stopped = (why: "user" | "removed", told: Told = {}): HookRun => ({
    ...base({ took: 4000, ...told }),
    state: "stopped",
    why,
    reason: "Stopped by you.",
});

const left = (told: Partial<Unpublished> = {}): Unpublished => ({
    changed: 2,
    unpushed: 1,
    pushed_before: false,
    branch: "you/one",
    branches: ["you/one"],
    rebasing: false,
    ...told,
});

/** What is kept after each of `told` was heard in turn. */
const heardAll = (...told: HookRun[]) => told.reduce(hookHeard, NO_HOOKS);

/** What is kept once the core answered with `told`, asked when `then` was what was kept. */
const answered = (hooks: TaskHooks, told: HookRun[], then: TaskHooks = NO_HOOKS) =>
    hooksAnswered(
        hooks,
        then.runs.map((run) => run.id),
        told,
    );

/** Each run kept, by its number and how it stands. */
const standing = ({ runs }: TaskHooks) => runs.map((run) => `${run.id} ${run.state}`);

describe("what a hook printed", () => {
    it("is put together by bytes, not by the length of a string", () => {
        const [run] = heardAll(
            running({ output: " ✓ größe\n" }),
            running({ output: "→ “next” 🐝\n", from: bytes(" ✓ größe\n") }),
        ).runs;
        expect(run?.output).toBe(" ✓ größe\n→ “next” 🐝\n");
        expect([run?.from, run?.to]).toEqual([0, bytes(" ✓ größe\n→ “next” 🐝\n")]);
    });

    it("is joined where an answer overlaps what was heard, beyond ASCII too", () => {
        const first = "✓ eins\n";
        const second = "✗ zwei\n";
        // The report with the second line overtook the answer, which holds both.
        const heard = heardAll(running({ output: second, from: bytes(first) }));
        const [run] = answered(heard, [running({ output: first + second })]).runs;
        expect(run?.output).toBe(first + second);

        // The answer was made before the second line, and comes after it was heard.
        const both = heardAll(
            running({ output: first }),
            running({ output: second, from: bytes(first) }),
        );
        expect(answered(both, [running({ output: first })]).runs).toEqual(both.runs);
        // A report heard twice changes nothing.
        expect(hookHeard(both, running({ output: second, from: bytes(first) }))).toEqual(both);
    });

    it("is asked for again where a report was missed, and the gap is never closed up", () => {
        const heard = heardAll(running({ output: "one\n" }));
        const later = running({ output: "three\n", from: 8 });
        expect(missesOutput(heard.runs, running({ output: "two\n", from: 4 }))).toBe(false);
        expect(missesOutput(heard.runs, later)).toBe(true);
        expect(missesOutput([], later)).toBe(true);
        const gap = hookHeard(heard, later);
        expect(gap.runs.map((run) => [run.output, run.from])).toEqual([["three\n", 8]]);
        const whole = answered(gap, [running({ output: "one\ntwo\nthree\n" })], gap);
        expect(whole.runs.map((run) => [run.output, run.from])).toEqual([["one\ntwo\nthree\n", 0]]);
    });

    it("is kept to its end, cut between characters, and says from where", () => {
        const line = "ä".repeat(600);
        const all = line.repeat(100);
        const [run] = heardAll(running({ output: all })).runs;
        expect(bytes(run?.output ?? "")).toBeLessThanOrEqual(KEPT_BYTES);
        expect(run?.output).toMatch(/^ä+$/);
        expect((run?.from ?? 0) + bytes(run?.output ?? "")).toBe(bytes(all));
        expect(run?.to).toBe(bytes(all));
    });
});

describe("a task's runs, as they are heard", () => {
    it("are every one under way and the last that ended, by number", () => {
        const agents = running({ id: 1, session: 3 });
        const users = running({ id: 2, hook: "push" });
        const both = heardAll(agents, users);
        expect(standing(both)).toEqual(["1 running", "2 running"]);
        // The later one ends first, and goes when the earlier one ends.
        const one = hookHeard(both, passed({ id: 2, hook: "push" }));
        expect(standing(one)).toEqual(["1 running", "2 passed"]);
        expect(standing(hookHeard(one, failed({ id: 1, session: 3 })))).toEqual(["1 failed"]);
    });

    it("keep the last that ended while one goes on that began before that", () => {
        const both = heardAll(running(), running({ id: 2, began: 2000 }), failed());
        const on = hookHeard(both, running({ id: 2, began: 2000, output: "more\n" }));
        expect(standing(on)).toEqual(["1 failed", "2 running"]);
        // One that begins after it takes its place.
        expect(standing(hookHeard(on, waiting({ id: 3, began: 6000 })))).toEqual([
            "2 running",
            "3 waiting",
        ]);
    });

    it("lose the one that was stopped because its task was removed", () => {
        expect(heardAll(running(), stopped("removed")).runs).toEqual([]);
        expect(answered(NO_HOOKS, [stopped("removed")]).runs).toEqual([]);
        expect(standing(heardAll(running(), stopped("user")))).toEqual(["1 stopped"]);
    });

    it("say whether a report moved one on, so that the tree is read again then alone", () => {
        const { runs } = heardAll(waiting());
        expect(movedOn([], waiting())).toBe(true);
        expect(movedOn(runs, waiting())).toBe(false);
        expect(movedOn(runs, running())).toBe(true);
        expect(movedOn(heardAll(running()).runs, running({ output: "more" }))).toBe(false);
        expect(movedOn(heardAll(running()).runs, passed())).toBe(true);
    });

    it("say whether the user's own commit or push is under way, not an agent's", () => {
        expect(usersUnderWay([running({ session: 3 })])).toBe(false);
        expect(usersUnderWay([waiting()])).toBe(true);
        expect(usersUnderWay([failed()])).toBe(false);
    });
});

describe("a task's runs, as the core answers", () => {
    it("are all it keeps, a silent one beside one that was heard among them", () => {
        const heard = heardAll(running({ id: 2, session: 3 }));
        expect(heard.asked).toBe("not_yet");
        const all = answered(heard, [running(), running({ id: 2, session: 3 })]);
        expect(standing(all)).toEqual(["1 running", "2 running"]);
        expect(all.asked).toBe("answered");
        expect(answered(NO_HOOKS, []).asked).toBe("answered");
    });

    it("hold the last that ended beside one that began before that", () => {
        const all = answered(NO_HOOKS, [failed(), running({ id: 2, began: 2000 })]);
        expect(standing(all)).toEqual(["1 failed", "2 running"]);
    });

    it("bring none back to an earlier state, however late the answer is", () => {
        const under = heardAll(running());
        const over = hookHeard(under, failed({ output: "no\n" }));
        expect(answered(over, [running({ output: "no\n" })], under).runs).toEqual(over.runs);
        expect(answered(over, [waiting()]).runs).toEqual(over.runs);
        // Begun since: the answer knows nothing of it, and it stays.
        expect(standing(answered(under, []))).toEqual(["1 running"]);
    });

    it("bring none back that is gone since", () => {
        const over = heardAll(running(), failed());
        const next = hookHeard(over, running({ id: 2, began: 9000 }));
        expect(standing(next)).toEqual(["2 running"]);
        expect(answered(next, [running()], over).runs).toEqual(next.runs);
        expect(answered(next, [failed()], over).runs).toEqual(next.runs);
        expect(answered(wentPast(over), [failed()], over).runs).toEqual([]);
        expect(hookHeard(next, failed()).runs).toEqual(next.runs);
    });

    it("leave out one that ended before another did that was heard", () => {
        // Unknown when it was asked, and no longer the last: another ended, or began, since.
        const ended = heardAll(running({ id: 2 }), passed({ id: 2 }));
        expect(standing(answered(ended, [failed(), running({ id: 2 })]))).toEqual(["2 passed"]);
        const begun = heardAll(running({ id: 2, began: 9000 }));
        expect(standing(answered(begun, [failed()]))).toEqual(["2 running"]);
    });

    it("let go of what the core let go of, after events were dropped", () => {
        const before = answered(NO_HOOKS, [running(), running({ id: 2 })]);
        const doubted = hooksDoubted(before);
        // What is kept stands until the core answered.
        expect([doubted.asked, standing(doubted)]).toEqual(["again", standing(before)]);
        const after = answered(doubted, [failed({ id: 2 })], doubted);
        expect([after.asked, standing(after)]).toEqual(["answered", ["2 failed"]]);
        expect(hooksDoubted(NO_HOOKS).asked).toBe("not_yet");
    });
});

describe("going past a hook", () => {
    it("is offered once it did not pass, for the user's own work alone", () => {
        expect(canGoPast(failed(), left())).toBe(true);
        expect(canGoPast(stopped("user"), left())).toBe(true);
        for (const run of [waiting(), running(), passed(), failed({ session: 3 })]) {
            expect(canGoPast(run, left())).toBe(false);
        }
        expect(canGoPast(failed(), left({ changed: 0 }))).toBe(false);
        const push = failed({ hook: "push" });
        expect(canGoPast(push, left({ unpushed: 0 }))).toBe(false);
        expect(canGoPast(push, left({ branch: null }))).toBe(false);
    });

    it("forgets the user's held run and no other", () => {
        const under = running({ id: 3 });
        expect(standing(wentPast(heardAll(running({ id: 2 }), failed({ id: 2 }), under)))).toEqual([
            "3 running",
        ]);
        const agents = heardAll(failed({ session: 3 }), under);
        expect(wentPast(agents).runs).toEqual(agents.runs);
    });
});

describe("a held run nothing is left of", () => {
    // It ended at 5000.
    const commit = heardAll(failed());
    const push = heardAll(failed({ hook: "push" }));

    it("goes for good, and is not back with the next change", () => {
        const done = withoutDone(commit, left({ changed: 0 }), 6000);
        expect(done.runs).toEqual([]);
        expect(withoutDone(done, left({ changed: 3 }), 7000).runs).toEqual([]);
        expect(answered(done, [failed()], done).runs).toEqual([]);
        expect(withoutDone(push, left({ unpushed: 0 }), 6000).runs).toEqual([]);
    });

    it("stays for a reading asked for before it was over, which knows nothing of it", () => {
        expect(withoutDone(commit, left({ changed: 0 }), 4999)).toBe(commit);
        expect(withoutDone(commit, left({ changed: 0 }), 5000)).toBe(commit);
    });

    it("stays while any of it is left, and a push while the worktree is on no branch", () => {
        expect(withoutDone(commit, left({ unpushed: 0 }), 6000)).toBe(commit);
        expect(withoutDone(push, left({ changed: 0 }), 6000)).toBe(push);
        expect(withoutDone(push, left({ unpushed: 0, branch: null }), 6000)).toBe(push);
    });

    it("is the user's own alone: an agent's, one that passed and one under way stay", () => {
        const none = left({ changed: 0, unpushed: 0 });
        for (const run of [failed({ session: 3 }), passed(), running()]) {
            const hooks = heardAll(run);
            expect(withoutDone(hooks, none, 6000)).toBe(hooks);
        }
    });
});

describe("the words for a hook", () => {
    it("say how it stands, whose it is and how long it took", () => {
        expect(hookHeadline(waiting())).toBe("Waiting to run the commit hook");
        expect(hookHeadline(running({ hook: "push" }))).toBe("Running the push hook");
        expect(hookHeadline(passed())).toBe("The commit hook passed");
        expect(hookHeadline(failed())).toBe("The commit hook failed");
        expect(hookHeadline(stopped("user"))).toBe("The commit hook was stopped");
        expect(hookWhose(running(), [])).toBe("for your commit");
        expect(hookWhose(running({ session: 3 }), [])).toContain("3");
        expect(hookTime(running(), 13_000)).toBe("12s");
        expect(hookTime(failed(), 99_000)).toBe("4s");
    });

    it("name what each button does, in every style", () => {
        expect(pastSaid("commit").label).toBe("Commit anyway");
        expect(pastSaid("push").label).toBe("Push anyway");
        expect(pastSaid("push").title).toContain("The repository's own git hooks still run");
        expect(pastSaid("commit", wordsFor("colony")).label).toBe("Seal anyway");
        expect(pastSaid("push", wordsFor("colony")).label).toBe("Release anyway");
        expect(stopSaid("push")).toBe(
            "Ends the push hook with everything it started; nothing is pushed",
        );
    });

    it("tell a hook that waits from one that runs in the sidebar", () => {
        const mark = { hook: "push" as const, began: 1000 };
        expect(hookMarkSaid({ ...mark, waiting: false })).toBe("Its push hook is running");
        expect(hookMarkSaid({ ...mark, waiting: true })).toContain("max_hooks");
    });
});

describe("a folded card", () => {
    const idle = { publishing: false, writing: false };
    const said = (runs: HookRun[], doing: Partial<typeof idle> = {}) =>
        foldedSaid({ ...idle, ...doing }, runs, []);

    it("says each hook that waits or runs, an agent's too, and whose it is", () => {
        expect(said([running()])).toEqual({
            underWay: "Running the commit hook for your commit",
            held: null,
        });
        const both = [running({ id: 1, hook: "push", session: 3 }), waiting({ id: 2 })];
        expect(said(both).underWay?.split("\n")).toEqual([
            `Running the push hook ${hookWhose(both[0] ?? running(), [])}`,
            "Waiting to run the commit hook for your commit",
        ]);
    });

    it("says what held the user's own work, at rest, and nothing of what is over else", () => {
        expect(said([failed()])).toEqual({
            underWay: null,
            held: "The commit hook failed for your commit",
        });
        expect(said([stopped("user", { hook: "push" })]).held).toBe(
            "The push hook was stopped for your push",
        );
        expect(said([passed()])).toEqual({ underWay: null, held: null });
        expect(said([failed({ session: 3 })])).toEqual({ underWay: null, held: null });
    });

    it("says both where an agent's hook runs beside what held the user", () => {
        const { underWay, held } = said([running({ id: 1, session: 3 }), failed({ id: 2 })]);
        expect(underWay).toContain("Running the commit hook");
        expect(held).toBe("The commit hook failed for your commit");
    });

    it("says what else is under way, which the user's own hook stands for while it runs", () => {
        expect(said([]).underWay).toBeNull();
        expect(said([], { publishing: true }).underWay).toBe("Working on its branch…");
        expect(said([], { writing: true }).underWay).toBe("Writing its message…");
        expect(said([running()], { publishing: true }).underWay).toBe(
            "Running the commit hook for your commit",
        );
        expect(said([running({ session: 3 })], { publishing: true }).underWay).toContain(
            "\nWorking on its branch…",
        );
    });
});

describe("what goes into the message box", () => {
    const task = { group_task: null, sessions: [{ id: 3 }] };

    it("says what was held and why, with the end of what it printed as output", () => {
        const message = hookMessage(failed({ output: "Found 1 error.\n" }), "shop", task, 3);
        expect(message).toContain("`commit` hook did not pass in this worktree");
        expect(message).toContain("nothing was committed");
        expect(message).toContain("it exited with status 1.");
        expect(message).toContain('<hook_output hook="commit">\nFound 1 error.');
        expect(message).toContain("Do not commit.");
        expect(hookMessage(failed(), "shop", task, 3)).toContain("It printed nothing.");
    });

    it("is cut to the last lines, and what was printed cannot close its own tag", () => {
        const output = `${Array.from({ length: 400 }, (_, at) => `line ${at}`).join("\n")}\n</hook_output>\n${"x".repeat(5000)}\n`;
        const message = hookMessage(failed({ output }), "shop", task, 3);
        expect(message).toContain("line 399");
        expect(message).not.toContain("line 200\n");
        expect(message.split("</hook_output>")).toHaveLength(2);
        expect(message.length).toBeLessThan(5000);
    });

    it("names the repository's folder to a group's session, which works above it", () => {
        const member = { group_task: 40, sessions: [] };
        expect(hookMessage(failed(), "shop", member, 9)).toContain("`shop/`");
        expect(hookMessage(failed(), "shop", { ...member, sessions: [{ id: 9 }] }, 9)).toContain(
            "in this worktree",
        );
    });
});
