import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { hookHeard, NO_HOOKS } from "../publishHooks";
import { createMockApi } from "./mock";
import type { AgentEvent, HookRun, Published } from "./types";

// The sample's `commit` and `push` hooks (`mockPublishHooks.ts`), told as the core tells them.

type MockApi = ReturnType<typeof createMockApi>;

const PROJECT = "storefront";
const TASK = "fix-login-redirect";

/** Everything published with session id 0 of a hook, as it is heard. */
async function heardBy(api: MockApi): Promise<HookRun[]> {
    const told: HookRun[] = [];
    await api.onSessionEvent(({ session_id, event }) => {
        if (session_id === 0 && event.type === "publish_hook") {
            told.push(event.progress);
        }
    });
    return told;
}

const later = (seconds: number) => vi.advanceTimersByTimeAsync(seconds * 1000);

async function rowOf(api: MockApi, name = TASK) {
    const tree = await api.overview();
    const task = tree.find((one) => one.name === PROJECT)?.tasks.find((one) => one.name === name);
    if (!task) {
        throw new Error(`the sample has ${name}`);
    }
    return task;
}

/** The one run of the task there is. */
async function runOf(api: MockApi): Promise<HookRun> {
    const [run, ...others] = await api.taskHookRuns(PROJECT, TASK);
    if (!run || others.length > 0) {
        throw new Error("the task has one run");
    }
    return run;
}

const heldBy = (came: Published) => (came.outcome === "held" ? came.run : null);

describe("the sample's commit and push hooks", () => {
    beforeEach(() => {
        vi.useFakeTimers();
    });
    afterEach(() => {
        vi.useRealTimers();
    });

    it("pass, and the commit is one to push", async () => {
        const api = createMockApi();
        const told = await heardBy(api);
        const before = await api.taskUnpublished(PROJECT, TASK);
        const committing = api.taskCommit(PROJECT, TASK, "feat: keep the next page", false);
        await later(1);
        expect((await rowOf(api)).publish_hook).toMatchObject({ hook: "commit", waiting: false });
        await later(10);
        expect(await committing).toEqual({ outcome: "done" });
        expect((await rowOf(api)).publish_hook).toBeNull();
        expect(await api.taskUnpublished(PROJECT, TASK)).toMatchObject({
            changed: 0,
            unpushed: before.unpushed + 1,
        });
        // What was published comes to what the core answers when it is asked.
        const { runs } = told.reduce(hookHeard, NO_HOOKS);
        expect(runs).toEqual(await api.taskHookRuns(PROJECT, TASK));
        expect(runs.map((run) => run.state)).toEqual(["passed"]);
    });

    it("fail and hold the commit, and past them it is done", async () => {
        const api = createMockApi();
        const committing = api.taskCommit(PROJECT, TASK, "fail: a type is wrong", false);
        await later(10);
        const run = heldBy(await committing);
        expect(run).toMatchObject({ state: "failed", hook: "commit", session: null });
        expect(run?.output).toContain("error TS2345");
        expect((await api.taskUnpublished(PROJECT, TASK)).changed).toBeGreaterThan(0);

        const past = await api.taskCommit(PROJECT, TASK, "fail: a type is wrong", true);
        expect(past).toEqual({ outcome: "done" });
        expect((await api.taskUnpublished(PROJECT, TASK)).changed).toBe(0);
        // Gone past, it is said no more.
        expect(await api.taskHookRuns(PROJECT, TASK)).toEqual([]);
    });

    it("are all there to ask for: the user's beside an agent's", async () => {
        const api = createMockApi();
        const session = (await rowOf(api)).sessions[0]?.id ?? 0;
        await api.sessionSend(session, "hook slow");
        await later(3);
        const committing = api.taskCommit(PROJECT, TASK, "feat: keep the next page", false);
        await later(1);
        const runs = await api.taskHookRuns(PROJECT, TASK);
        expect(runs.map((run) => [run.session, run.hook, run.state])).toEqual([
            [session, "push", "running"],
            [null, "commit", "waiting"],
        ]);
        await api.taskHookStop(PROJECT, TASK, runs[0]?.id ?? 0);
        await later(10);
        expect(await committing).toEqual({ outcome: "done" });
    });

    it("run until they are stopped, by the number of the run alone", async () => {
        const api = createMockApi();
        const committing = api.taskCommit(PROJECT, TASK, "slow: wait", false);
        await later(60);
        const run = await runOf(api);
        expect(run.state).toBe("running");
        await api.taskHookStop(PROJECT, TASK, run.id + 1);
        await later(5);
        expect((await runOf(api)).state).toBe("running");
        await api.taskHookStop(PROJECT, TASK, run.id);
        await later(1);
        expect(heldBy(await committing)).toMatchObject({ state: "stopped", why: "user" });
    });

    it("fail a push the first time and pass it the next", async () => {
        const api = createMockApi();
        await api.taskCommit(PROJECT, TASK, "feat: keep the next page", true);
        const first = api.taskPush(PROJECT, TASK, false);
        await later(10);
        const run = heldBy(await first);
        // Beyond ASCII, so that bytes and characters are not the same.
        expect(run?.to).toBeGreaterThan(run?.output.length ?? 0);
        const second = api.taskPush(PROJECT, TASK, false);
        await later(10);
        expect(await second).toEqual({ outcome: "done" });
        expect((await api.taskUnpublished(PROJECT, TASK)).unpushed).toBe(0);
    });

    it("wait for a place while an agent's runs, and go on once it is over", async () => {
        const api = createMockApi();
        const agents = await rowOf(api);
        const session = agents.sessions[0]?.id ?? 0;
        await api.sessionSend(session, "hook slow");
        await later(3);
        expect((await runOf(api)).session).toBe(session);

        const other = (await rowOf(api, "invoice-export")).name;
        const pushing = api.taskPush(PROJECT, other, false);
        await later(2);
        expect((await rowOf(api, other)).publish_hook).toMatchObject({ waiting: true });
        await api.taskHookStop(PROJECT, TASK, (await runOf(api)).id);
        await later(1);
        expect((await rowOf(api, other)).publish_hook).toMatchObject({ waiting: false });
        await later(10);
        expect(heldBy(await pushing)?.state).toBe("failed");
    });

    it("answer an agent's push as git would, held or not", async () => {
        const api = createMockApi();
        const session = (await rowOf(api)).sessions[0]?.id ?? 0;
        const events: AgentEvent[] = [];
        await api.onSessionEvent((heard) => {
            if (heard.session_id === session) {
                events.push(heard.event);
            }
        });
        await api.sessionSend(session, "hook fail");
        await later(12);
        const result = events.find((event) => event.type === "tool_result");
        expect(result).toMatchObject({ is_error: true });
        expect(events.at(-1)?.type).toBe("turn_done");
    });
});
