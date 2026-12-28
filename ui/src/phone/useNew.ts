import { useMemo } from "react";
import { accountNames, accountRunOn, accountSent, defaultFor } from "../accounts";
import type { Project, Task } from "../api/types";
import { branchAsked, newTaskPlace } from "../chats";
import { CLAUDE } from "../claude";
import { useAccounts } from "../components/AccountPicker";
import { remoteWindow } from "../components/OnTheMac";
import { useAgents, useEffortDefault, useNotInstalled, useRoles } from "../components/options";
import {
    NEW_BRANCH,
    useBranchChoices,
    useCreating,
    useEnvironments,
} from "../components/useNewTask";
import { environmentChoice } from "../environments";
import {
    type NewChoices,
    type NewPlace,
    type NewStarted,
    NO_CHOICES,
    placeKey,
    placeShown,
    wordsAt,
} from "../phoneNew";
import type { Draft } from "../sending";
import { useStore } from "../store";
import { mindFor, type NewRead, setupChosen } from "./newSettings";
import type { NewSetup } from "./startNew";

/** What New shows: where it starts something, what stands in its box and what is chosen for it. */
export interface New {
    place: NewPlace;
    /** What `place` is kept by (`placeKey`). */
    key: string;
    /** The task a session is started in; `null` for a task or a chat of its own. */
    task: Task | null;
    words: Draft;
    choices: NewChoices;
    /** What there is to choose from. */
    read: NewRead;
    /** All that is chosen, as a start takes it. */
    setup: NewSetup;
    /** The name of what is being made, empty while that is thought of; `null` while nothing is. */
    creating: string | null;
    /** What making it said last. */
    hookLine: string | null;
    /** What became of the last start here. */
    started: NewStarted | null;
}

/** New as the store has it, with what it reads of the host for it. */
export function useNew(): New {
    const projects = useStore((state) => state.projects);
    const chosen = useStore((state) => state.phoneNew);
    const place = useMemo(() => placeShown(chosen, projects), [chosen, projects]);
    const key = placeKey(place);
    const words = useStore((state) => wordsAt(state, place));
    const choices = useStore((state) => state.newChoices[key] ?? NO_CHOICES);
    const started = useStore((state) => state.newStarted[key] ?? null);
    const { creating, hookLine } = useCreating(key);
    const task = taskOf(projects, place);
    // A session in a task takes the branch, the environment and the account the task has.
    const repository =
        place.task === undefined ? newTaskPlace(projects, place.home, null).repository : null;
    const { account, environment, read } = useNewRead(choices, repository, task);
    const setup = {
        branch: branchAsked(repository, choices.branch, NEW_BRANCH),
        environment,
        account,
        setup: setupChosen(choices, read),
    };
    return { place, key, task, words, choices, read, setup, creating, hookLine, started };
}

function taskOf(projects: Project[], place: NewPlace): Task | null {
    const home = projects.find((project) => project.name === place.home);
    return home?.tasks.find((task) => task.id === place.task) ?? null;
}

/** What New reads of the host for a start in `repository`, or for a session in `task`. */
function useNewRead(choices: NewChoices, repository: Project | null, task: Task | null) {
    const name = repository?.name;
    const agents = useAgents();
    const notInstalled = useNotInstalled(choices.agent).map(({ id }) => id);
    const roles = useRoles();
    const accounts = useAccounts(name);
    const branches = useBranchChoices(name);
    const environments = useEnvironments(name);
    const onPull = useStore(
        (state) => name !== undefined && state.newTaskPulls[name] !== undefined,
    );
    const roleDefaults = useStore((state) => state.settings?.role_defaults);
    const usualMode = useStore((state) => state.settings?.default_supervision) ?? "auto";
    const list = accounts.list ?? [];
    const usualAccount =
        name === undefined
            ? undefined
            : defaultFor(accounts.read, name, accountNames(list, choices.agent));
    const account = accountSent(list, choices.agent, choices.account);
    const ofTask = choices.agent === CLAUDE ? (task?.account ?? null) : null;
    const runsOn = task === null ? accountRunOn(account, usualAccount) : ofTask;
    const { runs } = mindFor(choices, { agents, account: runsOn, roleDefaults });
    const usualEffort = useEffortDefault(choices.agent, runs || null);
    const read: NewRead = {
        agents,
        notInstalled,
        roles,
        roleDefaults,
        usualMode,
        elsewhere: remoteWindow(),
        usualEffort,
        account: runsOn,
        repository:
            repository === null
                ? null
                : {
                      branches: onPull ? null : branches,
                      environments,
                      accounts: list,
                      usualAccount,
                  },
    };
    const environment = environmentChoice(environments.names, choices.environment);
    return { account, environment, read };
}
