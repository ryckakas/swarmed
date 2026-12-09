import { describe, expect, it } from "vitest";
import type { Api } from "./api/client";
import type { BackgroundTask } from "./api/types";
import { kindLabel, readRowOutput, stopOffered, stopRow, unstoppableSaid } from "./background";
import { wordsFor } from "./wording";

function task(change: Partial<BackgroundTask>): BackgroundTask {
    return {
        session_id: 1,
        session_title: "A session",
        task_id: "b1",
        description: "Run the dev server",
        kind: "local_bash",
        state: "running",
        summary: null,
        tool_use_id: null,
        output: false,
        stoppable: true,
        run: null,
        ...change,
    };
}

describe("what a row offers to stop it", () => {
    it("is a button while it runs and its agent can stop it", () => {
        expect(stopOffered(task({}))).toBe("button");
    });

    it("says it cannot be stopped while it runs and its agent has no way to", () => {
        expect(stopOffered(task({ stoppable: false }))).toBe("cannot");
    });

    it("is nothing once it has ended, however it could have been stopped", () => {
        expect(stopOffered(task({ state: "completed" }))).toBeNull();
        expect(stopOffered(task({ state: "stopped", stoppable: false }))).toBeNull();
    });
});

describe("a background action's run in the list", () => {
    const run = task({ task_id: "action-4", kind: "action", run: 4, output: true });
    const calls: string[] = [];
    const api: Pick<
        Api,
        "actionRunStop" | "sessionStopBackground" | "actionRunOutput" | "sessionBackgroundOutput"
    > = {
        actionRunStop: async (id) => {
            calls.push(`run stop ${id}`);
        },
        sessionStopBackground: async (id, taskId) => {
            calls.push(`agent stop ${id} ${taskId}`);
        },
        actionRunOutput: async (id, from) => ({ text: `run ${id}`, start: from ?? 0, end: 5 }),
        sessionBackgroundOutput: async (id, taskId, from) => ({
            text: `agent ${id} ${taskId}`,
            start: from ?? 0,
            end: 5,
        }),
    };

    it("is stopped by its run, and what an agent left by asking its agent", async () => {
        calls.length = 0;
        await stopRow(api, run);
        await stopRow(api, task({}));
        expect(calls).toEqual(["run stop 4", "agent stop 1 b1"]);
    });

    it("has what it printed read by its run, and what an agent left from its agent", async () => {
        expect(await readRowOutput(api, run, 2)).toEqual({ text: "run 4", start: 2, end: 5 });
        expect(await readRowOutput(api, task({}), null)).toEqual({
            text: "agent 1 b1",
            start: 0,
            end: 5,
        });
    });

    it("is called an action, in each style's words", () => {
        expect(kindLabel(run, wordsFor("plain"))).toBe("Action");
        expect(kindLabel(run, wordsFor("swarm"))).toBe("Instinct");
        expect(kindLabel(task({}), wordsFor("plain"))).toBe("Command");
        expect(kindLabel(task({ kind: "local_agent" }), wordsFor("swarm"))).toBe("Hatchling");
        expect(kindLabel(task({ kind: "remote_agent" }), wordsFor("plain"))).toBe("remote_agent");
    });

    it("says why it cannot be stopped from here when another Swarmed holds it", () => {
        const words = wordsFor("plain");
        expect(unstoppableSaid({ ...run, stoppable: false }, words)).toBe(
            "Another Swarmed started it, and only that one can stop it.",
        );
        expect(unstoppableSaid(task({ stoppable: false }), words)).toBe(
            "Its agent offers no way to stop it from here.",
        );
    });
});
