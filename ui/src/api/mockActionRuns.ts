// Background actions' runs in the sample (`action_runs.rs`): pressing an action that runs in
// the background starts a pretend run of its command, out of sight. `open …` completes at once,
// printing nothing; a command with `--watch` or `dev` in it runs until it is stopped from the
// task's Background list, printing a line a second; `exit N` fails with code N, as the sample's
// `pnpm db:migrate` fails with 1, within a second, which the button reports; anything else
// completes after a second, with a few lines. As in the core, the press waits a few seconds for
// a quick end, a run still going is refused, and only the latest run of each action in a
// session is kept. What a run printed is held in memory only, read through `output`.

import type {
    ActionRun,
    AgentEvent,
    BackgroundOutput,
    BackgroundState,
    BackgroundTask,
    Project,
} from "./types";

/** How long a press waits for a quick end before it says the run goes on, as the core does. */
export const ACTION_RUN_WAIT = 3000;

/** How often a run that goes on until stopped prints a line. */
const PRINTS_EVERY = 1000;

/** What a pretend run prints and how it ends: `code` `null` runs until stopped. */
export interface RunScript {
    lines: string[];
    code: number | null;
    /** How long it takes to end, in milliseconds; for one that never ends, unused. */
    after: number;
}

const RED = "\u001b[31m";
const DIM = "\u001b[2m";
const PLAIN = "\u001b[0m";

/** What the sample's commands print and how they end, for those that do not go by the rules. */
const SAMPLE_SCRIPTS: Record<string, RunScript> = {
    "pnpm db:migrate": {
        lines: [
            "> storefront@1.4.0 db:migrate",
            "Applying 0042_invoice_vat.sql",
            `${RED}error${PLAIN}: column "vat_rate" of relation "invoices" already exists`,
        ],
        code: 1,
        after: 700,
    },
};

/** What a pretend run of `command` prints and how it ends. */
export function scriptFor(command: string): RunScript {
    const sample = SAMPLE_SCRIPTS[command.trim()];
    if (sample) {
        return sample;
    }
    const exit = /\bexit (\d+)/.exec(command);
    if (exit) {
        return { lines: [], code: Number(exit[1]), after: 300 };
    }
    if (/^open\s/.test(command.trim())) {
        return { lines: [], code: 0, after: 200 };
    }
    if (/--watch|\bdev\b/.test(command)) {
        return { lines: [`${DIM}Watching for changes…${PLAIN}`], code: null, after: 0 };
    }
    return { lines: [`$ ${command}`, "Done in 0.9s"], code: 0, after: 1000 };
}

/** One pretend run, as this Swarmed holds it. */
interface Run {
    id: number;
    sessionId: number;
    name: string;
    icon: string;
    state: BackgroundState;
    code: number | null;
    printed: string;
    /** What ends it or keeps it printing, while it runs. */
    timer: ReturnType<typeof setTimeout> | null;
}

/** What the sample's agent does for the runs. */
export interface RunHost {
    /** Publishes `event` on a session, with what it has in the background now; never stored. */
    shown(sessionId: number, event: AgentEvent): void;
    /** The repositories, to find a session's task and title in. */
    projects(): Project[];
}

/** Where a session is: its repository, its task, and its title. `null` once it is closed. */
export function placeOf(
    projects: Project[],
    sessionId: number,
): { project: string; task: string; title: string } | null {
    for (const project of projects) {
        for (const task of project.tasks) {
            const session = task.sessions.find((one) => one.id === sessionId);
            if (session) {
                return { project: project.name, task: task.name, title: session.title };
            }
        }
    }
    return null;
}

/** The background actions' runs of the sample, held in memory. */
export class MockActionRuns {
    private readonly runs: Run[] = [];
    private nextId = 1;

    constructor(private readonly host: RunHost) {}

    /** How many runs still go on in a session, which its background count holds. */
    running(sessionId: number): number {
        return this.runs.filter((run) => run.sessionId === sessionId && run.state === "running")
            .length;
    }

    /**
     * Starts action `name`'s `command` for a session, and says how it stands once it ended or
     * `ACTION_RUN_WAIT` went by, whichever comes first.
     */
    start(sessionId: number, action: { name: string; icon: string; command: string }) {
        const { name, icon, command } = action;
        const same = (run: Run) => run.sessionId === sessionId && run.name === name;
        if (this.runs.some((run) => same(run) && run.state === "running")) {
            throw new Error(`\`${name}\` is still running in this session`);
        }
        this.forget(same);
        const script = scriptFor(command);
        const run: Run = {
            id: this.nextId++,
            sessionId,
            name,
            icon,
            state: "running",
            code: null,
            printed: script.lines.map((line) => `${line}\r\n`).join(""),
            timer: null,
        };
        this.runs.push(run);
        this.told(run);
        run.timer =
            script.code === null
                ? setInterval(() => this.print(run), PRINTS_EVERY)
                : setTimeout(() => this.end(run, script.code ?? 0), script.after);
        const waited =
            script.code === null ? ACTION_RUN_WAIT : Math.min(script.after, ACTION_RUN_WAIT);
        return new Promise<ActionRun>((resolve) =>
            setTimeout(() => resolve({ id: run.id, state: run.state, code: run.code }), waited),
        );
    }

    /** Stops a run that goes on; one that ended stays as it ended. */
    stop(id: number) {
        const run = this.runs.find((one) => one.id === id);
        if (!run) {
            throw new Error(`There is no run ${id} of an action`);
        }
        if (run.state === "running") {
            this.settle(run, "stopped", null);
        }
    }

    /** What a run printed, from `from` on, or all of it; `null` for a run not held. */
    output(id: number, from: number | null): BackgroundOutput | null {
        const run = this.runs.find((one) => one.id === id);
        if (!run) {
            return null;
        }
        // The samples are plain ASCII but for a few marks: characters stand in for bytes.
        const text = run.printed;
        const start = from !== null && from <= text.length ? from : 0;
        return { text: text.slice(start), start, end: text.length };
    }

    /** The runs of a task's open sessions, as its Background list shows them, running first. */
    listed(task: string): BackgroundTask[] {
        const listed = this.runs.flatMap((run) => {
            const place = placeOf(this.host.projects(), run.sessionId);
            return place?.task === task ? [rowOf(run, place.title)] : [];
        });
        return [
            ...listed.filter((row) => row.state === "running"),
            ...listed.filter((row) => row.state !== "running"),
        ];
    }

    private forget(which: (run: Run) => boolean) {
        const kept = this.runs.filter((run) => !which(run));
        this.runs.splice(0, this.runs.length, ...kept);
    }

    private print(run: Run) {
        run.printed += `${DIM}${new Date().toLocaleTimeString()}${PLAIN} ✓ 42 tests passed\r\n`;
    }

    private end(run: Run, code: number) {
        this.settle(run, code === 0 ? "completed" : "failed", code);
    }

    private settle(run: Run, state: BackgroundState, code: number | null) {
        if (run.timer !== null) {
            clearTimeout(run.timer);
            clearInterval(run.timer);
        }
        run.timer = null;
        run.state = state;
        run.code = code;
        this.told(run);
    }

    private told(run: Run) {
        this.host.shown(run.sessionId, { type: "action_run", run: run.id, state: run.state });
    }
}

/** A run as its task's Background list shows it. */
function rowOf(run: Run, title: string): BackgroundTask {
    return {
        session_id: run.sessionId,
        session_title: title,
        task_id: `action-${run.id}`,
        description: run.icon === "" ? run.name : `${run.icon} ${run.name}`,
        kind: "action",
        state: run.state,
        summary: run.state === "failed" ? `ended with code ${run.code}` : null,
        tool_use_id: null,
        output: true,
        stoppable: run.state === "running",
        run: run.id,
    };
}
