import { useEffect, useState } from "react";
import { accountNames, accountRunOn, defaultFor } from "../accounts";
import { api } from "../api";
import { LinkError } from "../api/client";
import type {
    AccountChoice,
    AgentInfo,
    BranchChoices,
    Effort,
    ModelInfo,
    SessionSetup,
    Supervision,
} from "../api/types";
import { type BranchesRead, branchesRead } from "../chats";
import { effortTaken, mindOn } from "../models";
import { hookKey, reportUnasked, useStore } from "../store";
import { useLinkBack } from "../useLinkBack";
import type { Words } from "../wording";
import type { Accounts } from "./AccountPicker";
import { CLAUDE, takesEffort, takesFast } from "./options";
import { NAMING } from "./startTask";

// What can be chosen for a new task and what of that is read from the host, apart from how it is
// drawn: for the window's New task (`NewTask.tsx`) and the phone screens' New (`phone/New.tsx`).
// What is read is read again once a lost link is back, and what was read before stays meanwhile.

/** The value of the branch choice that means "create a new branch". */
export const NEW_BRANCH = "";

/** The agent and the model chosen for a session, among the `agents` there are. */
interface Chosen {
    agents: AgentInfo[];
    agentId: string;
    model: string;
}

/**
 * The account a new task picked as `account` runs on (`accountRunOn`), whose models are
 * offered, the model chosen as it runs there (`mindOn`: its default where that account does
 * not offer it), and that model's entry, whose efforts are offered.
 */
export function mindOf(
    chosen: Chosen,
    accounts: Accounts,
    home: string,
    account: AccountChoice,
): { runsOn: string | null; model: string; takes: ModelInfo | null } {
    const names = accountNames(accounts.list ?? [], chosen.agentId);
    const runsOn = accountRunOn(account, defaultFor(accounts.read, home, names));
    const agent = chosen.agents.find((candidate) => candidate.id === chosen.agentId);
    return { runsOn, ...mindOn(agent, runsOn, chosen.model) };
}

/**
 * What the session is created with. An effort only goes to an agent that takes one, and only
 * if the model chosen takes it (`takes`, from `chosenModel`; `null` where that is not known).
 */
export function setupFor(
    { agents, agentId, model }: Chosen,
    supervision: Supervision,
    effort: Effort | null,
    fast = false,
    takes: ModelInfo | null = null,
): SessionSetup {
    const agent = agents.find((candidate) => candidate.id === agentId);
    const claude = agentId === CLAUDE;
    return {
        agent: claude ? null : agentId,
        model: model || null,
        supervision,
        effort: takesEffort(agent) ? effortTaken(takes, effort) : null,
        fast: fast && takesFast(agent),
    };
}

/**
 * The task the new-task view of repository `home` is making, if any, and what making it said
 * last. Kept in the store, by repository: going elsewhere while a task is made and coming back
 * finds it still being made.
 */
export function useCreating(home: string): { creating: string | null; hookLine: string | null } {
    const creating = useStore((state) => state.creating[home]);
    const hookLine = useStore((state) =>
        creating === undefined ? undefined : state.hookLines[hookKey(home, creating)],
    );
    return { creating: creating ?? null, hookLine: hookLine ?? null };
}

/**
 * The line under the box: what sending will do, `hint`, said from the start, before anything is
 * typed; or what is being done.
 */
export function note(creating: string | null, hookLine: string | null, hint: string, words: Words) {
    if (creating === null) {
        return hint;
    }
    return creating === NAMING
        ? words.namingTask
        : `${words.settingUp(creating)} ${hookLine ?? ""}`;
}

/** A project's environments by name, and the one new tasks are set up in unless told otherwise. */
export interface Environments {
    names: string[];
    usual: string | null;
}

const NO_ENVIRONMENTS: Environments = { names: [], usual: null };

/** The project's environments and its default, read again whenever they may have been edited. */
export function useEnvironments(project: string | undefined): Environments {
    const [last, setLast] = useState<{ project: string; read: Environments } | null>(null);
    // The dialog that edits them closing is when they may have changed.
    const editing = useStore((state) => state.environmentsOf);
    const linkBack = useLinkBack();
    // biome-ignore lint/correctness/useExhaustiveDependencies: editing and linkBack exist to trigger a re-read
    useEffect(() => {
        if (project === undefined) {
            return;
        }
        let current = true;
        Promise.all([api.environments(project), api.environmentDefault(project)])
            .then(([read, usual]) => {
                if (current) {
                    setLast({ project, read: { names: Object.keys(read), usual } });
                }
            })
            // Without them the menu is left out, and the core still sets the task up in the
            // project's default.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [project, editing, linkBack]);
    return last !== null && last.project === project ? last.read : NO_ENVIRONMENTS;
}

/**
 * The branches a task in `project` can start from (`branchesRead`). Ones that could not be read
 * are said, and leave only a new branch to start on.
 */
export function useBranchChoices(project: string | undefined): BranchesRead {
    const [read, setRead] = useState<{ project: string; choices: BranchChoices | null } | null>(
        null,
    );
    const linkBack = useLinkBack();
    // biome-ignore lint/correctness/useExhaustiveDependencies: linkBack exists to trigger a re-read
    useEffect(() => {
        if (project === undefined) {
            return;
        }
        let current = true;
        api.branchChoices(project)
            .then((choices) => current && setRead({ project, choices }))
            .catch((error: unknown) => {
                if (current) {
                    setRead((was) =>
                        error instanceof LinkError && was?.project === project
                            ? was
                            : { project, choices: null },
                    );
                }
                reportUnasked(error);
            });
        return () => {
            current = false;
        };
    }, [project, linkBack]);
    return branchesRead(read, project);
}
