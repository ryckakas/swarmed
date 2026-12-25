// The `commit` and `push` hooks of the sample repositories (`publish_hooks.rs`), to see in a
// browser what one that passes, fails, runs until it is stopped or waits for a place looks like.
// storefront alone has both, one of them running at once (`max_hooks`); the other repositories
// have none, so their commits and pushes are done at once.
//
// What the user commits in `fix-login-redirect` goes by its message: with `fail` in it the hook
// fails, with `slow` it runs until it is stopped, and with anything else it passes. A push from a
// task fails its hook the first time and passes it when it is pushed again. Committed, the
// task's changes are a commit to push, and pushed, they are gone from what is left.
//
// An agent pushes with `hook`, `hook fail` and `hook slow`, typed in any session's box of a task
// in storefront: the hook passes, fails or runs until stopped, its call answered as git would.
// While one runs there, a commit or a push from another of its tasks waits for its place.

import type { Api } from "./client";
import type {
    AgentEvent,
    HookMark,
    HookRun,
    HookState,
    HookStop,
    Project,
    Published,
    PublishHook,
    Task,
    Unpublished,
} from "./types";

/** The repository whose tasks have hooks, and how many of them run at once there. */
const HOOKED = "storefront";
const MAX_HOOKS = 1;

/** The messages that have the sample agent push, by how its hook goes. */
export const HOOK_WORDS: Record<string, HookWay> = {
    hook: "passes",
    "hook fail": "fails",
    "hook slow": "runs",
};

/** How a sample hook goes: it passes, it fails, or it runs until it is stopped. */
export type HookWay = "passes" | "fails" | "runs";

/** How long a sample hook takes over each line it prints, in milliseconds. */
export const HOOK_PACE = 500;

/** What each hook prints before it ends, in more than ASCII, as test runners do. */
const PRINTS: Record<PublishHook, string[]> = {
    commit: ["$ pnpm lint", "Checked 214 files in 48ms. No fixes applied.", "$ pnpm typecheck"],
    push: [
        "$ pnpm test",
        " ✓ src/cart/total.test.ts (12 tests) 9ms",
        " ✓ src/checkout/vat.test.ts (31 tests) 22ms",
    ],
};

/** What each prints last where it fails. */
const FAILS_WITH: Record<PublishHook, string[]> = {
    commit: [
        "src/auth/login.ts:42:13 - error TS2345: Argument of type 'string | null' is not",
        "  assignable to parameter of type 'string'.",
        "Found 1 error.",
    ],
    push: [
        " ❯ src/auth/login.test.ts (4 tests | 1 failed) 18ms",
        "   × sends a signed-in visitor to “next” → expected '/login' to be '/account'",
        " Tests  1 failed | 46 passed (47)",
    ],
};

/** What the core says of each way a hook is stopped (`HookStop::reason`). */
const STOPPED: Record<HookStop, string> = {
    user: "Stopped by you.",
    gone: "Stopped because the command that waited for it ended.",
    removed: "Stopped because the task was removed.",
    asked: "Stopped because Swarmed quit, or the command line that ran it was interrupted.",
};

function bytes(text: string): number {
    return new TextEncoder().encode(text).length;
}

/** One run under way or over, as this Swarmed holds it. */
interface Run {
    shown: HookRun;
    project: string;
    /** Why it is to stop, once it is, and what wakes it to see that. */
    stopped: HookStop | null;
    wake: () => void;
}

/** What the sample's hooks need of the rest of the mock. */
export interface HookHost {
    projects(): Project[];
    /** Publishes `event` with session id 0, never stored. */
    announce(event: AgentEvent): void;
}

/** The repository and task called so. */
function found(projects: Project[], project: string, name: string): Task {
    const home = projects.find((one) => one.name === project);
    const task = home?.tasks.find((one) => one.name === name && !one.archived);
    if (!task) {
        throw new Error(`task \`${name}\` not found`);
    }
    return task;
}

/** Whether a run is over, well or not. */
const over = (run: Run) => run.shown.state !== "waiting" && run.shown.state !== "running";

/** The sample's hooks, told as the core tells them: `publish_hook` events with session id 0. */
export class MockPublishHooks {
    private runs: Run[] = [];
    private numbered = 0;
    /** The tasks whose push hook failed once. */
    private readonly failedOnce = new Set<number>();

    constructor(private readonly host: HookHost) {}

    /** How a push from task `id` goes: its hook fails the first time. */
    pushGoes(id: number): HookWay {
        if (this.failedOnce.has(id)) {
            return "passes";
        }
        this.failedOnce.add(id);
        return "fails";
    }

    /**
     * Runs `hook` for `task` of repository `project`, for the user or for `session`'s agent, and
     * resolves to how it ended; to `null` in a repository with none.
     */
    async run(
        { project, task }: { project: string; task: Task },
        hook: PublishHook,
        session: number | null,
        way: HookWay,
    ): Promise<HookRun | null> {
        if (project !== HOOKED) {
            return null;
        }
        this.numbered += 1;
        const run: Run = {
            project,
            stopped: null,
            wake: () => undefined,
            shown: {
                id: this.numbered,
                task_id: task.id,
                hook,
                session,
                state: this.placeFree(project) ? "running" : "waiting",
                began: Date.now(),
                took: null,
                output: "",
                from: 0,
                to: 0,
            },
        };
        // In place of the task's last one, as the core keeps them.
        this.runs = this.runs.filter((one) => one.shown.task_id !== task.id || !over(one));
        this.runs.push(run);
        this.report(run, "");
        while (run.shown.state === "waiting" && run.stopped === null) {
            await this.pause(run);
            if (run.stopped === null && this.placeFree(project)) {
                this.become(run, { state: "running" });
                run.shown.began = Date.now();
                this.report(run, "");
            }
        }
        await this.print(run, way);
        this.end(run, way);
        return structuredClone(run.shown);
    }

    /** The runs of task `id`: every one under way and the last that ended, by number. */
    kept(id: number): HookRun[] {
        const own = this.runs.filter((run) => run.shown.task_id === id);
        return own.map((run) => structuredClone(run.shown));
    }

    /** The user went past task `id`'s hook: the last that ended is said no more. */
    wentPast(id: number) {
        this.runs = this.runs.filter((run) => run.shown.task_id !== id || !over(run));
    }

    /** Stops the runs of task `id` for `why`: the one numbered `run`, or all of them. */
    stop(id: number, why: HookStop, run?: number) {
        for (const one of this.runs) {
            if (one.shown.task_id === id && (run === undefined || one.shown.id === run)) {
                one.stopped ??= why;
                one.wake();
            }
        }
    }

    private placeFree(project: string): boolean {
        const running = this.runs.filter(
            (run) => run.project === project && run.shown.state === "running",
        );
        return running.length < MAX_HOOKS;
    }

    private async print(run: Run, way: HookWay) {
        const { hook } = run.shown;
        const last = way === "fails" ? FAILS_WITH[hook] : [];
        const lines = [...PRINTS[hook], ...last];
        for (let at = 0; run.stopped === null && (at < lines.length || way === "runs"); at += 1) {
            await this.pause(run);
            if (run.stopped === null) {
                this.report(run, `${lines[at] ?? " ⠹ still waiting for the database…"}\n`);
            }
        }
    }

    /** Waits for the next line's time, or until the run is stopped. */
    private pause(run: Run): Promise<void> {
        return new Promise((resolve) => {
            const timer = setTimeout(resolve, HOOK_PACE);
            run.wake = () => {
                clearTimeout(timer);
                resolve();
            };
        });
    }

    private end(run: Run, way: HookWay) {
        const { hook, began } = run.shown;
        if (run.stopped !== null) {
            this.become(run, { state: "stopped", why: run.stopped, reason: STOPPED[run.stopped] });
        } else if (way === "fails") {
            const reason = `\`${hook}\` failed: it exited with status 1.`;
            this.become(run, { state: "failed", reason });
        } else {
            this.become(run, { state: "passed" });
        }
        run.shown.took = Date.now() - began;
        this.runs = this.runs.filter(
            (one) => one === run || one.shown.task_id !== run.shown.task_id || !over(one),
        );
        this.report(run, "");
    }

    private become(run: Run, state: HookState) {
        Object.assign(run.shown, state);
    }

    /** Publishes how a run stands, with only what it printed since the last report. */
    private report(run: Run, output: string) {
        const from = run.shown.to;
        run.shown.output += output;
        run.shown.to = from + bytes(output);
        // Written down before it is said, as the core does: the tree read again on it has it.
        this.mark(run.shown.task_id);
        const progress = { ...structuredClone(run.shown), output, from };
        this.host.announce({ type: "publish_hook", progress });
    }

    /** Marks a task in the tree while a hook of its is under way, by one that runs first. */
    private mark(id: number) {
        const task = this.host
            .projects()
            .flatMap((project) => project.tasks)
            .find((one) => one.id === id);
        const live = this.runs.filter((run) => run.shown.task_id === id && !over(run));
        const chosen = live.find((run) => run.shown.state === "running") ?? live[0];
        if (task) {
            task.publish_hook = chosen ? markOf(chosen.shown) : null;
        }
    }
}

function markOf({ hook, state, began }: HookRun): HookMark {
    return { hook, waiting: state === "waiting", began };
}

/** How the user's commit goes, by its message. */
function commitGoes(message: string): HookWay {
    if (/\bfail/i.test(message)) {
        return "fails";
    }
    return /\bslow\b/i.test(message) ? "runs" : "passes";
}

type Publishing = Pick<Api, "taskUnpublished" | "taskCommit" | "taskPush">;

/**
 * Committing and pushing as the core does it with hooks, for a task whose work is its own, over
 * what the sample says is left of it (`unpublished`).
 */
export function hookedPublishing(
    hooks: MockPublishHooks,
    projects: () => Project[],
    unpublished: Api["taskUnpublished"],
): Publishing & Pick<Api, "taskHookRuns" | "taskHookStop"> {
    /** What was committed and pushed since, by the task's worktree and its branch. */
    const done = new Map<string, Partial<Unpublished>>();
    const place = async (project: string, name: string) => {
        const before = await unpublished(project, name);
        const key = `${project}/${name}/${before.branch}`;
        return { key, left: { ...before, ...done.get(key) } };
    };
    const through = async (
        [project, name]: [string, string],
        hook: PublishHook,
        way: ((task: Task) => HookWay) | null,
        act: () => Promise<void>,
    ): Promise<Published> => {
        const task = found(projects(), project, name);
        const run = way && (await hooks.run({ project, task }, hook, null, way(task)));
        if (run && run.state !== "passed") {
            return { outcome: "held", run };
        }
        await act();
        if (way === null) {
            hooks.wentPast(task.id);
        }
        return { outcome: "done" };
    };
    return {
        taskUnpublished: async (project, name) => (await place(project, name)).left,
        taskCommit: (project, name, message, pastHook) =>
            through(
                [project, name],
                "commit",
                pastHook ? null : () => commitGoes(message),
                async () => {
                    const { key, left } = await place(project, name);
                    done.set(key, { changed: 0, unpushed: left.unpushed + 1 });
                },
            ),
        taskPush: (project, name, pastHook) =>
            through(
                [project, name],
                "push",
                pastHook ? null : (task) => hooks.pushGoes(task.id),
                async () => {
                    const { key, left } = await place(project, name);
                    done.set(key, { changed: left.changed, unpushed: 0, pushed_before: true });
                },
            ),
        taskHookRuns: async (project, name) => hooks.kept(found(projects(), project, name).id),
        taskHookStop: async (project, name, run) =>
            hooks.stop(found(projects(), project, name).id, "user", run),
    };
}

/** What the sample's agent does to push: say so, publish its calls, and end its turn. */
export interface HookAgent {
    publish(event: AgentEvent, status: "working" | "idle"): void;
}

/** Has the agent of `session` push from its task, as its own git would: held by the hook or not. */
export async function agentPushes(
    hooks: MockPublishHooks,
    at: { project: string; task: Task; session: number; call: string },
    way: HookWay,
    agent: HookAgent,
    done: AgentEvent,
) {
    const { project, task, session, call } = at;
    const input = { command: "git push", timeout: 600_000 };
    agent.publish({ type: "tool_use", id: call, name: "Bash", input }, "working");
    const run = await hooks.run({ project, task }, "push", session, way);
    const held = run !== null && run.state !== "passed";
    const refused = "error: failed to push some refs to 'origin'";
    const content = `${run?.output ?? ""}${held ? refused : `   3f1c2ab..9d0e4f7  ${task.branch}`}`;
    agent.publish({ type: "tool_result", tool_use_id: call, content, is_error: held }, "working");
    const text = held ? "The push hook held my push: I will look into it." : "Pushed.";
    agent.publish({ type: "text", text }, "working");
    agent.publish(done, "idle");
}
