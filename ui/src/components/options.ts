import { useEffect, useState } from "react";
import { api } from "../api";
import type {
    AgentInfo,
    AgentSetup,
    LimitWarnings,
    MathShown,
    NoticeKind,
    NotifyLevel,
    RoleInfo,
    Session,
    SessionSettings,
    SlashCommand,
    Supervision,
    Theme,
    ToolCalls,
    UsageShown,
} from "../api/types";
import { CLAUDE } from "../claude";
import { knownAgent } from "../providerIcons";
import { reportUnasked, useStore } from "../store";
import { asksNothing, supervisionTaken } from "../unasked";
import { usageShownOf } from "../usageShown";
import { useLinkBack } from "../useLinkBack";

// The choices a session is started with, and how they are named in the UI.

export const SUPERVISION_LABELS: Record<Supervision, string> = {
    ask: "Ask before commands",
    auto: "Auto mode",
    bypass: "Never ask",
    plan: "Plan mode",
};

/**
 * How a supervision of a session on an agent is named. In a window `elsewhere`, paired with the
 * Mac, one in which the agent asks nothing says that it is chosen only there (`unasked.ts`): a
 * session taken out of it from here is not put back from here.
 */
export function supervisionName(
    supervision: Supervision,
    agentId: string,
    elsewhere: boolean,
): string {
    const name = SUPERVISION_LABELS[supervision];
    return elsewhere && asksNothing(agentId, supervision) ? `${name} (set only on the Mac)` : name;
}

/** What a new session can be given. Never asking is deliberately not offered here. */
export const SUPERVISION_CHOICES: Supervision[] = ["ask", "auto", "plan"];

/**
 * What a session on an agent goes on with once its plan is approved, in a window `elsewhere` or one
 * of the Mac's own: the way new sessions start.
 */
export function afterPlan(
    defaultSupervision: Supervision | undefined,
    agentId: string,
    elsewhere: boolean,
): Supervision {
    const usual = defaultSupervision && defaultSupervision !== "plan" ? defaultSupervision : "ask";
    return supervisionTaken(usual, agentId, elsewhere);
}

/**
 * A session's settings with plan mode toggled, as its hotkey does: into plan mode, or out of it
 * to the way new sessions start. Every other setting stays as the session has it, since the
 * core takes what is left out as off or the agent's default.
 */
export function planToggled(
    session: Pick<Session, "agent" | keyof SessionSettings>,
    defaultSupervision: Supervision | undefined,
    elsewhere: boolean,
): SessionSettings {
    const { agent, model, supervision: now, effort, fast, compact_window } = session;
    const supervision = now === "plan" ? afterPlan(defaultSupervision, agent, elsewhere) : "plan";
    return { model, supervision, effort, fast, compact_window };
}

/** The id of the agent every installation has, for the components that import it here. */
export { CLAUDE };

/**
 * Whether sessions on an agent can be given an effort, as the table of known agents says
 * (`providerIcons.ts`); the core matches the level to the nearest of the agent's own. An agent
 * set up by hand offers none.
 */
export function takesEffort(agentId: string): boolean {
    return knownAgent(agentId)?.effort ?? false;
}

/** Whether an agent has a fast mode to ask for, as the table of known agents says. */
export function takesFast(agentId: string): boolean {
    return knownAgent(agentId)?.fast ?? false;
}

/**
 * Whether sessions on an agent can be given a size to compact at, as the table of known agents
 * says: Claude Code alone. An agent set up by hand cannot.
 */
export function takesCompactWindow(agentId: string): boolean {
    return knownAgent(agentId)?.compactWindow ?? false;
}

/**
 * Whether sessions on an agent can be put in plan mode, as the table of known agents says: only
 * an agent whose plan the core asks to have approved is. An agent set up by hand is not.
 */
export function takesPlan(agentId: string): boolean {
    return knownAgent(agentId)?.plan ?? false;
}

/**
 * The supervision choices as menu options, with the current one even if it is not offered, named
 * as in a window `elsewhere` or one of the Mac's own (`supervisionName`). Plan mode is left out for
 * an agent that has none (`takesPlan`), and elsewhere so is Auto for one that asks nothing in it.
 */
export function supervisionChoices(
    current?: Supervision,
    agentId: string = CLAUDE,
    elsewhere = false,
) {
    const plans = takesPlan(agentId);
    const offered = new Set<Supervision>(
        SUPERVISION_CHOICES.filter(
            (choice) =>
                (plans || choice !== "plan") &&
                choice === supervisionTaken(choice, agentId, elsewhere),
        ),
    );
    if (current) {
        offered.add(current);
    }
    return [...offered].map((choice): [string, string] => [
        choice,
        supervisionName(choice, agentId, elsewhere),
    ]);
}

/**
 * The `/` commands a message can call, for a session or, with `null`, for a new one. Read again
 * when `refreshOn` changes: an agent only reports its commands once it has started.
 */
export function useSlashCommands(sessionId: number | null, refreshOn?: unknown): SlashCommand[] {
    const [commands, setCommands] = useState<SlashCommand[]>([]);
    // biome-ignore lint/correctness/useExhaustiveDependencies: refreshOn exists to trigger a re-read
    useEffect(() => {
        let current = true;
        api.slashCommands(sessionId)
            .then((read) => current && setCommands(read))
            // Suggestions are a convenience: without them the box still sends what is typed.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [sessionId, refreshOn]);
    return commands;
}

/** The agents as they were read last, for what is drawn anew to start with. */
let agentsRead: AgentInfo[] = [];

/** How many times the agents were asked for, and which of those times gave `agentsRead`. */
let agentsAsked = 0;
let agentsAnswered = 0;

/**
 * Reads the agents, and returns the newest there are: one asked for before a change can answer
 * after one asked for since, with what was before. What is read is kept for the next one drawn
 * (`agentsRead`), whether or not what asked is still there.
 */
async function newestAgents(): Promise<AgentInfo[]> {
    agentsAsked += 1;
    const asked = agentsAsked;
    const read = await api.agents();
    if (asked > agentsAnswered) {
        agentsAnswered = asked;
        agentsRead = read;
    }
    return agentsRead;
}

/** The agents sessions can run on; empty until they are read. */
export function useAgents(): AgentInfo[] {
    const [agents, setAgents] = useState(agentsRead);
    // Read again when an agent is set up or its models are changed in the settings.
    const version = useStore((state) => state.agentsVersion);
    const linkBack = useLinkBack();
    // biome-ignore lint/correctness/useExhaustiveDependencies: version and linkBack exist to trigger a re-read
    useEffect(() => {
        let current = true;
        newestAgents()
            .then((newest) => current && setAgents(newest))
            .catch(reportUnasked);
        return () => {
            current = false;
        };
    }, [version, linkBack]);
    return agents;
}

/**
 * The agents whose program was not found on the Mac; none until that is known. Asked again as
 * another agent is `chosen`, since one can be installed in a terminal meanwhile.
 */
export function useNotInstalled(chosen: string): AgentSetup[] {
    const [missing, setMissing] = useState<AgentSetup[]>([]);
    const version = useStore((state) => state.agentsVersion);
    const linkBack = useLinkBack();
    // biome-ignore lint/correctness/useExhaustiveDependencies: all three exist to trigger a re-read
    useEffect(() => {
        let current = true;
        api.agentSetups()
            .then((setups) => {
                if (current) {
                    setMissing(setups.filter(({ installed }) => installed === null));
                }
            })
            // Not knowing is no reason to say anything.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [chosen, version, linkBack]);
    return missing;
}

/** The roles read once from the core, which keeps them for as long as it runs. */
let rolesRead: Promise<RoleInfo[]> | null = null;

/** The roles a session can have, in the order they are offered; none until they are read. */
export function useRoles(): RoleInfo[] {
    const [roles, setRoles] = useState<RoleInfo[]>([]);
    const linkBack = useLinkBack();
    // biome-ignore lint/correctness/useExhaustiveDependencies: linkBack exists to trigger a re-read of what failed
    useEffect(() => {
        rolesRead ??= api.roles();
        rolesRead.then(setRoles).catch((error: unknown) => {
            // Asked again next time, rather than failing for good.
            rolesRead = null;
            reportUnasked(error);
        });
    }, [linkBack]);
    return roles;
}

/** Whether agent `id` takes a message into the turn under way; `false` until the agents are read. */
export function useHearsMidTurn(id: string): boolean {
    return useAgents().some((agent) => agent.id === id && agent.hears_mid_turn);
}

/**
 * Whether agent `id` can send work a call waits on to the background; `false` until the
 * agents are read.
 */
export function useSendsToBackground(id: string): boolean {
    return useAgents().some((agent) => agent.id === id && agent.sends_to_background);
}

/**
 * How the account's usage of agent `id` is shown, for one whose usage can be read, so that
 * its sessions have the coins; `null` with no agent, and until the agents are read. Never
 * taken from the figures: those are unread for a moment at every reload, and a read that
 * failed would leave none.
 */
export function useUsageShown(id: string | undefined): UsageShown | null {
    return usageShownOf(useAgents(), id);
}

/**
 * What an agent's default effort came to the last time a session left it to the agent, on
 * `model` or, for `null`, on the agent's default model. `null` until that is known.
 */
export function useEffortDefault(agentId: string, model: string | null): string | null {
    const [effort, setEffort] = useState<string | null>(null);
    useEffect(() => {
        let current = true;
        setEffort(null);
        api.effortDefault(agentId, model).then(
            (read) => current && setEffort(read),
            // Not knowing it only leaves the default unexplained.
            () => undefined,
        );
        return () => {
            current = false;
        };
    }, [agentId, model]);
    return effort;
}

/** Editors offered by name, by the command that opens a folder in them. */
export const EDITORS: [command: string, name: string][] = [
    ["code", "VS Code"],
    ["cursor", "Cursor"],
    ["zed", "Zed"],
    ["subl", "Sublime Text"],
    ["idea", "IntelliJ IDEA"],
];

/** Terminal applications offered, by the name macOS knows them under. */
export const TERMINAL_APPS: [app: string, name: string][] = [
    ["Terminal", "Terminal"],
    ["iTerm", "iTerm"],
    ["Ghostty", "Ghostty"],
    ["Warp", "Warp"],
];

/** The terminal applications as menu options, with the configured one even if it is none of them. */
export function terminalAppChoices(current: string): [string, string][] {
    const known = TERMINAL_APPS.some(([app]) => app === current);
    return known ? TERMINAL_APPS : [...TERMINAL_APPS, [current, current]];
}

/** An editor command as shown: a known editor by its name, any other command as it is. */
export function editorName(command: string): string {
    return EDITORS.find(([known]) => known === command)?.[1] ?? command;
}

/** The editors as menu options, with the configured command even if it is none of them. */
export function editorChoices(current: string): [string, string][] {
    const known = EDITORS.some(([command]) => command === current);
    return known ? EDITORS : [...EDITORS, [current, current]];
}

export const THEMES: [Theme, string][] = [
    ["system", "Same as the system"],
    ["dark", "Dark"],
    ["light", "Light"],
];

/** How the agents' tool calls can show in a conversation. */
export const TOOL_CALLS: [ToolCalls, string][] = [
    ["all", "All, each on its own line"],
    ["folded", "Folded, one line for the calls in a row"],
    ["hidden", "Hidden, with a larger animation while it works"],
];

/** Which formulas in what agents write can be drawn as math. */
export const MATH_SHOWN: [MathShown, string][] = [
    ["off", "Off"],
    ["standard", "$$ and brackets"],
    ["with_single_dollars", "Also single $"],
];

/** Which levels of the account's usage the notice at the top of the window says. */
export const LIMIT_WARNINGS: [LimitWarnings, string][] = [
    ["frequent", "Frequent"],
    ["rare", "Rare"],
    ["none", "None"],
];

/**
 * The kinds of notice, in the order Settings lists them: each by the core's key, its name, and
 * what it covers.
 */
export const NOTICE_KINDS: [kind: NoticeKind, label: string, hint: string][] = [
    [
        "needs_you",
        "Needs you",
        "A permission request, a question or a plan to approve, or a helper waiting in its terminal.",
    ],
    [
        "finished",
        "Finished",
        "A session's turn ended. Not while it is snoozed or reports to another session.",
    ],
    [
        "failed",
        "Stopped with an error",
        "A session's agent exited with an error, or was ended from outside.",
    ],
    [
        "worktree_moved",
        "Moved its worktree",
        "A session moved its task's worktree to another branch in the middle of a turn.",
    ],
    ["checks_failed", "Checks failed", "A check of a task's pull request failed."],
    ["checks_passed", "Checks passed", "Every check of a task's pull request passed."],
    [
        "review",
        "Reviews and comments",
        "Someone approved, reviewed, asked for changes on or commented on a task's pull request.",
    ],
    [
        "conflicts",
        "Conflicts with its base",
        "A task's pull request no longer merges cleanly into its base.",
    ],
    ["merged_or_closed", "Merged or closed", "A task's pull request was merged or closed."],
    [
        "removed",
        "Task removed by itself",
        "A task put away was removed by the rule under Finished tasks.",
    ],
    [
        "paused",
        "Paused by itself",
        "A schedule or a watch paused itself, or a pull request's news stopped going to its agent.",
    ],
];

/** How loudly a kind of notice can notify. */
export const NOTIFY_LEVELS: [NotifyLevel, string][] = [
    ["sound", "Sound"],
    ["quiet", "Quiet"],
    ["off", "Off"],
];

/** Text sizes offered, in percent of the normal size. */
export const TEXT_SCALES: [string, string][] = [
    ["90", "Small"],
    ["100", "Normal"],
    ["110", "Large"],
    ["125", "Larger"],
    ["140", "Largest"],
];

/**
 * How many open sessions may work for one session, as the core takes it (`WORKER_LIMITS`), and
 * how many unless the user chose (`MAX_SPAWNED`).
 */
export const WORKERS = { fewest: 1, most: 20, unchosen: 6 } as const;

/** The choices for how many open sessions may work for one session, the default named. */
export const WORKER_CHOICES: [string, string][] = Array.from(
    { length: WORKERS.most - WORKERS.fewest + 1 },
    (_, index) => {
        const count = WORKERS.fewest + index;
        const label = count === WORKERS.unchosen ? `${count} (default)` : String(count);
        return [String(count), label];
    },
);
