import { CHATS } from "../chats";
import { membersOf } from "../groups";
import { mentionsAsWords } from "../mentions";
import { withFiles } from "../transcript";
import { titleFrom } from "../tree";
import type { Api } from "./client";
import { sessionAccount } from "./mockAccounts";
import { groupStartRefusedIn } from "./mockGroups";
import { firstMessageIn } from "./mockMentions";
import { sampleStartBranch } from "./mockReviews";
import { sampleStartsIn } from "./mockRoles";
import type {
    AccountChoice,
    AgentEvent,
    EnvironmentChoice,
    Project,
    RoleDefault,
    Session,
    SetupEnd,
    SetupLog,
    SetupStep,
    SetupStop,
    Task,
    TaskStart,
} from "./types";

// How the sample repositories' tasks are set up, to see in a browser what a slow or a failing
// setup looks like, and one with nothing to run: storefront's own configuration has no setup,
// so a task started on it ends at once and is never seen, while its staging environment's is
// quick; bonsai-lint's takes half a minute, and fsum's is killed the first time, as one the
// system ends for memory is, and does well when run again.

/** The issues a task started by `start` records: none in a chat, which has no repository. */
function issuesOf(project: string, start: TaskStart): Pick<Task, "issue" | "tracker_issue"> {
    if (project === CHATS) {
        return { issue: null, tracker_issue: null };
    }
    return { issue: start.issue, tracker_issue: start.tracker_issue };
}

interface Script {
    /** What it prints, one line at a time; nothing for no hook, which is not run. */
    lines: string[];
    /** How long each line takes, in milliseconds. */
    pace: number;
    /** How long making the worktree ready and starting the stack each take, in milliseconds. */
    steps: number;
    /** Why it fails, if it does. */
    fails: string | null;
}

/** How long a step around the hook takes in a setup that has one. */
const STEPS = 400;

/** How long a step takes in a setup with nothing to run: a few dozen milliseconds, as the core's. */
const NOTHING_TO_RUN = 40;

/** What the core says of a hook killed from outside (`failure_said`). */
export const KILLED =
    "`setup` was killed (signal 9, SIGKILL) by something outside it: the system, which ends programs like this when memory runs low, or another program, such as another Swarmed removing the task. This Swarmed did not end it.";

/** What the core says of each way a setup is stopped (`SetupStop::reason`). */
const STOPPED: Record<SetupStop, string> = {
    removed: "Stopped because the task was removed.",
    asked: "Stopped because Swarmed quit, or the command line that ran it was interrupted.",
    user: "Stopped by you.",
};

const INSTALL = ["Resolving packages", "Downloading 1,284 packages", "Linking dependencies"];

/**
 * How repository `project`'s setup goes in `environment` (`null` for the repository's own
 * configuration), the `tries`th time for one task.
 */
function scriptFor(project: string, environment: string | null, tries: number): Script {
    if (project === "bonsai-lint") {
        const crates = Array.from(
            { length: 36 },
            (_, at) => `   Compiling crate-${at + 1} v0.${at}.0`,
        );
        return {
            lines: [...INSTALL, ...crates, "    Finished dev profile"],
            pace: 750,
            steps: STEPS,
            fails: null,
        };
    }
    if (project === "fsum" && tries === 0) {
        const lines = [...INSTALL, "Building native modules", "node-gyp rebuild"];
        return { lines, pace: 700, steps: STEPS, fails: KILLED };
    }
    if (project === "storefront" && environment === null) {
        return { lines: [], pace: 0, steps: NOTHING_TO_RUN, fails: null };
    }
    return {
        lines: [...INSTALL, "Seeding the database"],
        pace: 450,
        steps: STEPS,
        fails: null,
    };
}

/** The bytes `text` takes, as the core counts places in a log. */
function bytes(text: string): number {
    return new TextEncoder().encode(text).length;
}

function pause(ms: number): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, ms));
}

interface Run {
    began: number;
    step: SetupStep;
    stopped: SetupStop | null;
    /** Where each line it prints goes too: a group task's setup, for a member's. */
    echo?: (line: string) => void;
}

/** A member task of a group's task, by its repository's name, to set up. */
export interface MemberSetup {
    project: string;
    task: Task;
}

/**
 * How a group task's setup ended, from its members': done once every one is; else failed,
 * naming each member that did not finish well and why, one a line, as the core says it.
 */
export function groupEnd(ends: [string, SetupEnd][]): SetupEnd {
    const not = ends.filter(([, end]) => end.outcome !== "done");
    if (not.length === 0) {
        return { outcome: "done" };
    }
    const reason = not
        .map(([project, end]) => `${project}: ${end.outcome === "done" ? "" : end.reason}`)
        .join("\n");
    return { outcome: "failed", reason };
}

/**
 * Why a group's task is not set up, from its members as they are now: each one not set up
 * well, with its reason, or "not set up" for none, one a line, as the core says it
 * (`group_follows_members`); `null` once every one is.
 */
export function membersNotSetUp(members: MemberSetup[]): string | null {
    const not = members.filter((member) => member.task.setup !== "ok");
    if (not.length === 0) {
        return null;
    }
    return not
        .map((member) => `${member.project}: ${member.task.setup_reason ?? "not set up"}`)
        .join("\n");
}

/** The sample's setups, told as the core tells them: `setup` events with session id 0. */
export class MockSetups {
    private readonly logs = new Map<number, string>();
    private readonly running = new Map<number, Run>();
    private readonly tries = new Map<number, number>();

    constructor(private readonly tell: (event: AgentEvent) => void) {}

    /** Whether the setup of task `id` is under way. */
    runs(id: number): boolean {
        return this.running.has(id);
    }

    /**
     * Sets `task` of repository `project` up, keeping its `setup`, `setup_reason` and
     * `setting_up` as the core's tree would have them. Resolves to how it ended.
     */
    async run(project: string, task: Task, echo?: (line: string) => void): Promise<SetupEnd> {
        const tries = this.tries.get(task.id) ?? 0;
        this.tries.set(task.id, tries + 1);
        const script = scriptFor(project, task.environment, tries);
        const run: Run = { began: Date.now(), step: "preparing", stopped: null };
        if (echo) {
            run.echo = echo;
        }
        this.running.set(task.id, run);
        this.logs.set(task.id, "");
        task.setting_up = { state: "here", step: run.step, began: run.began, latest: null };
        await pause(script.steps);
        // An empty hook is not run, as the core runs none.
        if (script.lines.length > 0) {
            this.step(task, run, "hook");
        }
        for (const line of script.lines) {
            if (run.stopped !== null) {
                break;
            }
            this.say(task, run, line);
            await pause(script.pace);
        }
        const end = await this.ending(task, run, script);
        this.running.delete(task.id);
        return end;
    }

    /**
     * Sets group task `group` up: each member not set up yet as its repository is, side by side,
     * each line it prints also in the group's own log after its repository's name. It ends once
     * they all have, failed if one did, naming it. Resolves to how it ended.
     */
    async runGroup(group: Task, members: MemberSetup[]): Promise<SetupEnd> {
        const run: Run = { began: Date.now(), step: "hook", stopped: null };
        this.running.set(group.id, run);
        this.logs.set(group.id, "");
        group.setting_up = { state: "here", step: run.step, began: run.began, latest: null };
        this.report(group, run, "", null);
        const left = members.filter((member) => member.task.setup !== "ok");
        const ends = await Promise.all(
            left.map(async (member): Promise<[string, SetupEnd]> => {
                const echo = (line: string) => this.say(group, run, `${member.project}: ${line}`);
                return [member.project, await this.run(member.project, member.task, echo)];
            }),
        );
        const end = groupEnd(ends);
        const reason = end.outcome === "done" ? null : end.reason;
        group.setting_up = null;
        group.setup = end.outcome === "done" ? "ok" : "failed";
        group.setup_reason = reason;
        this.report(group, run, reason === null ? "set up\n" : `${reason}\n`, end);
        this.running.delete(group.id);
        return end;
    }

    /** Tells front ends to read the tree again, where no setup's own end said what changed. */
    treeChanged() {
        this.tell({ type: "tree_changed" });
    }

    /** Stops the setup of task `id`, if one runs, for `why`. */
    stop(id: number, why: SetupStop) {
        const run = this.running.get(id);
        if (run) {
            run.stopped = why;
        }
    }

    /** The end of what the last setup of task `id` printed. */
    log(id: number): SetupLog {
        const text = this.logs.get(id) ?? "";
        return { text, end: bytes(text) };
    }

    /** How a run ends: stopped, failed, or with its stack started; said last. */
    private async ending(task: Task, run: Run, script: Script): Promise<SetupEnd> {
        let end: SetupEnd;
        if (run.stopped !== null) {
            end = { outcome: "stopped", why: run.stopped, reason: STOPPED[run.stopped] };
        } else if (script.fails !== null) {
            end = { outcome: "failed", reason: script.fails };
        } else {
            this.step(task, run, "stack");
            await pause(script.steps);
            end = { outcome: "done" };
        }
        const took = ((Date.now() - run.began) / 1000).toFixed(1);
        const reason = end.outcome === "done" ? null : end.reason;
        const last =
            reason === null
                ? `setup finished in ${took} s`
                : `setup ended after ${took} s: ${reason}`;
        // Written down before the last report, as the core does: the tree read again on it
        // has to say how it ended.
        const said = `${last}\n`;
        task.setting_up = null;
        task.setup = end.outcome === "done" ? "ok" : "failed";
        task.setup_reason = reason;
        this.report(task, run, said, end);
        return end;
    }

    private step(task: Task, run: Run, step: SetupStep) {
        run.step = step;
        if (task.setting_up?.state === "here") {
            task.setting_up.step = step;
        }
        this.report(task, run, "", null);
    }

    private say(task: Task, run: Run, line: string) {
        if (task.setting_up?.state === "here") {
            task.setting_up.latest = line;
        }
        this.report(task, run, `${line}\n`, null);
        run.echo?.(line);
    }

    private report(task: Task, run: Run, output: string, ended: SetupEnd | null) {
        const before = this.logs.get(task.id) ?? "";
        this.logs.set(task.id, before + output);
        const from = bytes(before);
        this.tell({
            type: "setup",
            progress: {
                task_id: task.id,
                step: run.step,
                began: run.began,
                output,
                from,
                to: from + bytes(output),
                ended,
            },
        });
    }
}

/** What the sample's tasks and sessions need of the rest of the mock. */
export interface SetupDeps {
    projects(): Project[];
    /** Makes a task as the core writes one down, before its setup, saying what it does. */
    make(
        project: string,
        name: string,
        branch: string | null,
        choice: EnvironmentChoice,
        account: AccountChoice,
    ): Promise<Task>;
    /** A new session in task `taskId`, which nothing has been said to. */
    newSession(taskId: number): Session;
    /** The Role defaults as the settings keep them now, for the mode a role holds. */
    roleDefaults(): Record<string, RoleDefault> | undefined;
    /** Keeps images pasted into a first message as session `id`'s own; their paths. */
    keepImages(id: number, images: string[]): Promise<string[]>;
    enqueue(id: number, text: string): void;
    /** Sends the session's first waiting message, as the end of a setup or a turn does. */
    sendQueued(id: number): void;
    send(id: number, text: string): void;
}

/** Whether `project`, by name, is a group: its tasks are set up through their members. */
function isGroup(projects: Project[], project: string): boolean {
    return projects.some((one) => one.name === project && one.group);
}

/** The member tasks of group task `task`, to set up. */
function memberSetups(projects: Project[], task: Task): MemberSetup[] {
    return membersOf(projects, task.id).map(({ repository, task: member }) => ({
        project: repository.name,
        task: member,
    }));
}

/** Runs a task's setup: a group's task's through its members, side by side. */
function setUpRun(
    setups: MockSetups,
    projects: Project[],
    project: string,
    task: Task,
): Promise<SetupEnd> {
    return isGroup(projects, project)
        ? setups.runGroup(task, memberSetups(projects, task))
        : setups.run(project, task);
}

/**
 * Has the setup of `member`'s group task follow its members' once `member` was set up again on
 * its own, however that ended, as the core does (`group_follows_members`): set up well when
 * every member is, else failed, naming each member that is not; set up well, what its sessions
 * waited to send goes. Left alone while the group's own setup runs, which decides as it ends,
 * and once it is gone. Nothing for a task that is no member.
 */
function groupFollows(
    setups: MockSetups,
    projects: Project[],
    member: Task,
    sendWaiting: (task: Task) => void,
) {
    const task = projects.flatMap((one) => one.tasks).find((one) => one.id === member.group_task);
    if (!task || task.archived || setups.runs(task.id)) {
        return;
    }
    const reason = membersNotSetUp(memberSetups(projects, task));
    task.setup = reason === null ? "ok" : "failed";
    task.setup_reason = reason;
    // No setup of its own ran to say so.
    setups.treeChanged();
    if (reason === null) {
        sendWaiting(task);
    }
}

/** Stops a task's setup at the user's word, and a group's task's members' with it. */
function stopWithMembers(setups: MockSetups, projects: Project[], task: Task) {
    for (const member of memberSetups(projects, task)) {
        setups.stop(member.task.id, "user");
    }
    setups.stop(task.id, "user");
}

/** The repository and task called so, if there is such a task. */
function found(projects: Project[], project: string, name: string) {
    const home = projects.find((candidate) => candidate.name === project);
    const task = home?.tasks.find((candidate) => candidate.name === name);
    if (!(home && task)) {
        throw new Error(`task \`${name}\` not found`);
    }
    return { home, task };
}

/** Starting tasks and setting them up, as the core does it, on the sample's own setups. */
export function taskSetupApi(
    setups: MockSetups,
    deps: SetupDeps,
): Pick<
    Api,
    "taskNew" | "taskStart" | "taskSetup" | "taskSetupStop" | "taskStartAnyway" | "taskSetupLog"
> {
    /** Sends what the task's sessions waited to send until it was set up. */
    const sendWaiting = (task: Task) => {
        for (const session of task.sessions.filter((session) => session.waits_for_setup)) {
            session.waits_for_setup = false;
            deps.sendQueued(session.id);
        }
    };
    /** Sets the task up and, once it finished well, sends what waited for it. */
    const setUp = async (project: string, task: Task): Promise<Task> => {
        const end = await setUpRun(setups, deps.projects(), project, task);
        // A member set up alone: its group's task follows its members, however it ended.
        groupFollows(setups, deps.projects(), task, sendWaiting);
        if (end.outcome !== "done") {
            throw new Error(end.reason);
        }
        sendWaiting(task);
        return task;
    };
    return {
        taskNew: async (project, name, branch, choice, account) => {
            const task = await deps.make(project, name, branch, choice, account);
            return project === CHATS ? task : setUp(project, task);
        },
        taskStart: async (project, name, start) => {
            // Checked before anything is made, as the core does.
            const refused = groupStartRefusedIn(deps.projects(), project, start);
            if (refused) {
                throw refused;
            }
            const said = firstMessageIn(
                deps.projects(),
                project,
                start.prompt,
                start.sessions,
                start.github,
            );
            const branch = sampleStartBranch(project, start);
            const task = await deps.make(project, name, branch, start.environment, start.account);
            Object.assign(task, issuesOf(project, start));
            const session: Session = {
                ...deps.newSession(task.id),
                ...start.setup,
                agent: start.setup.agent ?? "claude",
                // Its task's account, where that is for its agent (`mockAccounts.ts`).
                account: sessionAccount(task, start.setup.agent ?? "claude"),
                fast: start.setup.fast ?? false,
                title: start.title ?? titleFrom(mentionsAsWords(start.prompt)),
                waits_for_setup: project !== CHATS,
            };
            // A role that changes no files starts in the mode it holds, as the core starts one.
            session.supervision = sampleStartsIn(session, deps.roleDefaults());
            const kept = await deps.keepImages(session.id, start.images);
            const prompt = withFiles(said, [...start.files, ...kept]);
            task.sessions.push(session);
            if (project === CHATS) {
                deps.send(session.id, prompt);
            } else {
                deps.enqueue(session.id, prompt);
                // Goes on by itself; how it ends is told, and kept in the tree.
                setUp(project, task).catch(() => undefined);
            }
            return { task, session };
        },
        taskSetup: async (project, name) => {
            const { task } = found(deps.projects(), project, name);
            if (setups.runs(task.id)) {
                throw new Error(`the setup of \`${name}\` is running already`);
            }
            return setUp(project, task);
        },
        taskSetupStop: async (project, name) => {
            stopWithMembers(setups, deps.projects(), found(deps.projects(), project, name).task);
        },
        taskStartAnyway: async (project, name) => {
            const { task } = found(deps.projects(), project, name);
            const waiting = task.sessions.filter((session) => session.waits_for_setup);
            if (waiting.length === 0) {
                throw new Error(`nothing of \`${name}\`'s sessions waits for its setup`);
            }
            sendWaiting(task);
            return waiting.map((session) => session.id);
        },
        taskSetupLog: async (project, name) =>
            setups.log(found(deps.projects(), project, name).task.id),
    };
}
