// The sample's accounts, as the core keeps them (`accounts.rs`): two of Claude Code's beside its
// main sign-in, `work` in `~/.claude-work` and `side` in `~/.claude-side`. storefront's default
// is `work`, and its `invoice-export` runs on it, both its sessions with it; everything else is
// on the main account. Each account's usage is its own, and differs from the main account's:
// `work` is half a window further along in each (`SAMPLE_SHIFT`), past the warning in its
// weekly ones, so its sessions' coins and the notice say so, naming it, and `side` a little
// behind; asking for the figures in a session answers with its account's. As the core does, adding
// one refuses a name that is not a plain one or is `main`, one taken, an agent but Claude
// Code, a directory not given in full and one another account has; removing one is refused
// while a task or session runs on it or a schedule's new task is to, saying which, and clears
// the defaults that name it.

import type { Api } from "./client";
import type {
    Account,
    AccountChoice,
    AccountUsage,
    Project,
    Schedule,
    Session,
    Task,
} from "./types";

/** How the main account is written where an account is named. */
const MAIN = "main";

/** The agent with accounts: Claude Code. */
const CLAUDE = "claude";

/** The sample's accounts, by name, with their directories. */
const SAMPLE_ACCOUNTS: [string, string][] = [
    ["side", "/Users/you/.claude-side"],
    ["work", "/Users/you/.claude-work"],
];

/** The sample tasks that run on an account, by their names. */
export const SAMPLE_ACCOUNT_TASKS: Record<string, string> = { "invoice-export": "work" };

/** The sample repositories with a default account, by their names. */
const SAMPLE_DEFAULTS: Record<string, string> = { storefront: "work" };

/** How much more of each window an account has used than the main one, as a share. */
const SAMPLE_SHIFT: Record<string, number> = { work: 0.5, side: -0.1 };

/** The command that signs an account in, as the core words it. */
function signIn(dir: string): string {
    const plain = /^[A-Za-z0-9/._\-+,:@%]+$/.test(dir);
    return `CLAUDE_CONFIG_DIR=${plain ? dir : `'${dir.replaceAll("'", "'\\''")}'`} claude`;
}

function account(name: string, dir: string): Account {
    return { name, agent: CLAUDE, dir, sign_in: signIn(dir) };
}

/** Whether `name` can be an account's, as the core's `validate_name` has it. */
function plainName(name: string): boolean {
    return /^[a-z0-9][a-z0-9._-]{0,63}$/.test(name) && !name.endsWith(".") && !name.includes("..");
}

/**
 * `usage` as an account `shift` further along would have it: each window's share moved by
 * `shift`, kept between none and nearly all.
 */
export function shiftedUsage(usage: AccountUsage, shift: number): AccountUsage {
    const moved = (used: number) => Math.min(0.97, Math.max(0.02, used + shift));
    return {
        ...usage,
        windows: usage.windows.map((window) => ({ ...window, used: moved(window.used) })),
    };
}

/** How far along account `name`'s figures are beside the main account's. */
export function accountShift(name: string | null): number {
    return name === null ? 0 : (SAMPLE_SHIFT[name] ?? 0);
}

/** The sample's accounts, and each repository's default. */
export class MockAccounts {
    private readonly kept = new Map(SAMPLE_ACCOUNTS.map(([name, dir]) => [name, dir]));
    private readonly defaults = new Map(Object.entries(SAMPLE_DEFAULTS));
    /** The schedules kept, once there are any: whose new task may name an account. */
    schedules: () => Schedule[] = () => [];

    constructor(private readonly projects: () => Project[]) {}

    /** Every account, by name. */
    list(): Account[] {
        return [...this.kept]
            .sort(([one], [other]) => one.localeCompare(other))
            .map(([name, dir]) => account(name, dir));
    }

    /** Adds an account, refused as the core refuses one. */
    add(name: string, agent: string, dir: string): Account {
        if (!plainName(name)) {
            throw new Error(`\`${name}\` is not a valid name`);
        }
        if (name.toLowerCase() === MAIN) {
            throw new Error(
                "`main` is Claude Code's own sign-in, which needs no account: choose another name",
            );
        }
        if (agent !== CLAUDE) {
            throw new Error(`accounts are for Claude Code only for now, not for \`${agent}\``);
        }
        if (!dir.startsWith("/")) {
            throw new Error(
                `an account's directory is given in full, from \`/\`: \`${dir}\` is not`,
            );
        }
        if (this.kept.has(name)) {
            throw new Error(`there is an account \`${name}\` already: choose another name`);
        }
        const other = [...this.kept].find(([, kept]) => kept === dir);
        if (other) {
            throw new Error(
                `account \`${other[0]}\` has that directory already, and with it the same sign-in`,
            );
        }
        this.kept.set(name, dir);
        return account(name, dir);
    }

    /** Removes an account, unless a task or session runs on it; clears the defaults naming it. */
    remove(name: string) {
        if (!this.kept.has(name)) {
            throw new Error(`no account \`${name}\``);
        }
        const users = this.users(name);
        if (users.length > 0) {
            throw new Error(
                `account \`${name}\` is used by ${users.join(", ")}: remove those first`,
            );
        }
        this.kept.delete(name);
        for (const [project, usual] of this.defaults) {
            if (usual === name) {
                this.defaults.delete(project);
            }
        }
    }

    /** A repository's default account, if it names one that is there. */
    defaultOf(project: string): string | null {
        this.project(project);
        const usual = this.defaults.get(project);
        return usual !== undefined && this.kept.has(usual) ? usual : null;
    }

    /** Makes an account a repository's default, or none; refused for one that is not there. */
    setDefault(project: string, name: string | null) {
        if (this.project(project).chats) {
            throw new Error("a chat has no repository: start a task in a repository for that");
        }
        if (name === null) {
            this.defaults.delete(project);
            return;
        }
        if (!this.kept.has(name)) {
            throw new Error(`no account \`${name}\``);
        }
        this.defaults.set(project, name);
    }

    /** The account a new task of `project` runs on for `choice`; `null` for the main one. */
    forTask(project: string, choice: AccountChoice): string | null {
        if (this.project(project).chats || choice === "main") {
            return null;
        }
        if (choice === "default") {
            return this.defaultOf(project);
        }
        if (!this.kept.has(choice.named)) {
            throw new Error(`no account \`${choice.named}\``);
        }
        return choice.named;
    }

    /**
     * The tasks and sessions that run on account `name`, and the schedules whose new task is
     * to, said as the core says them.
     */
    private users(name: string): string[] {
        const tasks = this.projects().flatMap((project) =>
            project.tasks.map((task) => ({ project, task })),
        );
        const onTasks = tasks
            .filter(({ task }) => task.account === name)
            .map(({ project, task }) => `${project.name}/${task.name}`);
        const onSessions = tasks
            .filter(({ task }) => task.account !== name)
            .flatMap(({ task }) => task.sessions)
            .filter((session) => session.account === name)
            .map((session) => `session ${session.id}`);
        const onSchedules = this.schedules()
            .filter(({ target }) => {
                const account = target.kind === "new_task" ? target.task?.account : undefined;
                return typeof account === "object" && account.named === name;
            })
            .map((schedule) => `schedule ${schedule.id}`);
        return [...onTasks, ...onSessions, ...onSchedules];
    }

    private project(name: string): Project {
        const found = this.projects().find((one) => one.name === name);
        if (!found) {
            throw new Error(`project \`${name}\` not found`);
        }
        return found;
    }
}

/** The account a new session on `agent` in `task` takes: its task's, for Claude Code alone. */
export function sessionAccount(task: Pick<Task, "account"> | undefined, agent: string) {
    return agent === CLAUDE ? (task?.account ?? null) : null;
}

/** The account a fork of `source` onto `agent` takes: its source's on the same agent. */
export function forkAccount(source: Session, task: Task, agent: string): string | null {
    return agent === source.agent ? source.account : sessionAccount(task, agent);
}

/** What the window asks of the accounts. */
export function accountsApi(
    accounts: MockAccounts,
): Pick<Api, "accounts" | "accountAdd" | "accountRemove" | "accountDefault" | "accountSetDefault"> {
    return {
        accounts: async () => accounts.list(),
        accountAdd: async (name, agent, dir) => accounts.add(name, agent, dir),
        accountRemove: async (name) => accounts.remove(name),
        accountDefault: async (project) => accounts.defaultOf(project),
        accountSetDefault: async (project, name) => accounts.setDefault(project, name),
    };
}
