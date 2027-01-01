import { accountNames, accountOffered, accountOptions, accountShown } from "../accounts";
import type {
    Account,
    AgentInfo,
    Effort,
    ModelInfo,
    ModelList,
    RoleDefault,
    RoleInfo,
    SessionSetup,
    Supervision,
} from "../api/types";
import type { Choice } from "../autocomplete";
import { type BranchesRead, branchChoiceList, branchShown } from "../chats";
import { SUPERVISION_LABELS, supervisionChoices, takesEffort } from "../components/options";
import { type Environments, NEW_BRANCH, setupFor } from "../components/useNewTask";
import { environmentOptions, environmentShown, OWN_SETUP } from "../environments";
import {
    chosenModel,
    EFFORT_CHOICES,
    effortChoicesFor,
    effortTaken,
    modelChoices,
    modelKept,
    modelName,
    modelsFor,
} from "../models";
import type { NewChoices } from "../phoneNew";
import { heldSaid, roleAbout, roleBrings, roleHolds, roleOptions } from "../roles";
import { supervisionTaken } from "../unasked";
import { capitalized, uncapitalized, type Words } from "../wording";

// What New can be told beside its words, as rows of its sheet and as the one line that stands for
// all of them while that is closed. The line leaves out nothing that was chosen, and names what
// will really be used: a role brings its own model, effort and mode where they are left open, which
// nobody would otherwise see. The choices offered are the window's own. Pure, so it can be tested.

/** What New goes by, as it was read from the host. */
export interface NewRead {
    agents: AgentInfo[];
    /** The ids of those that are not installed on the Mac, as far as that is known. */
    notInstalled: string[];
    roles: RoleInfo[];
    roleDefaults: Record<string, RoleDefault> | undefined;
    /** The mode new sessions start in unless told otherwise. */
    usualMode: Supervision;
    /** Whether this window is elsewhere, where an agent may be given less (`supervisionTaken`). */
    elsewhere: boolean;
    /** What leaving the effort open came to last, on this agent and model. */
    usualEffort: string | null;
    /** The account it runs on, by its name; `null` for the main one. */
    account: string | null;
    /** What only a repository has; `null` for a chat, a group's task and a session in a task. */
    repository: RepositoryRead | null;
}

export interface RepositoryRead {
    /** `null` for a task on a pull request's own branch. */
    branches: BranchesRead | null;
    environments: Environments;
    accounts: Account[];
    /** Its default account: `null` for the main one, `undefined` while that is read. */
    usualAccount: string | null | undefined;
}

/** One thing that can be chosen. */
export interface Setting {
    id: "model" | "effort" | "mode" | "role" | "branch" | "environment" | "account";
    label: string;
    /** What it comes to, on its row. */
    said: string;
    /** The choice it stands at, of `choices`. */
    value: string;
    choices: Choice[];
    /** Why it cannot be chosen; `null` where it can. */
    held: string | null;
    change(value: string): Partial<NewChoices>;
}

/** The mind a session gets: the model and the effort chosen, or what its role brings. */
export interface Mind {
    offered: ModelList;
    /** The model chosen, while the account offers it; empty for none. */
    model: string;
    /** The model it runs on; empty for the agent's default. */
    runs: string;
    /** That model's entry, whose efforts it takes; `null` where they are not known. */
    takes: ModelInfo | null;
    /** The effort chosen, where the model takes it. */
    effort: Effort | null;
    /** What the role brings of the two, where they are left open. */
    brought: { model: boolean; effort: Effort | null };
}

/** The mind of a session chosen as `choices` say, on what `read` holds. */
export function mindFor(
    { agent, model, effort, role }: NewChoices,
    { agents, account, roleDefaults }: Pick<NewRead, "agents" | "account" | "roleDefaults">,
): Mind {
    const offered = modelsFor(agentOf(agent, { agents }), account);
    const chosen = modelKept(offered, model);
    const brings = roleBrings(role, roleDefaults, offered);
    const runs = chosen || (brings.model ?? "");
    const takes = chosenModel(offered, runs || null);
    const wanted = effortTaken(takes, effort);
    return {
        offered,
        model: chosen,
        runs,
        takes,
        effort: wanted,
        brought: {
            model: chosen === "" && brings.model !== null,
            effort: wanted === null ? effortTaken(takes, brings.effort) : null,
        },
    };
}

/** What the session is made with. What is left open is left to the core, a role's own too. */
export function setupChosen(choices: NewChoices, read: NewRead): SessionSetup {
    const { model, effort, takes } = mindFor(choices, read);
    const setup = setupFor(
        { agents: read.agents, agentId: choices.agent, model },
        modeTaken(choices, read),
        effort,
        false,
        takes,
    );
    return { ...setup, role: choices.role };
}

/** The mode a start has unless its role holds one: the one chosen or the default, on its agent. */
function modeTaken({ agent, supervision }: NewChoices, read: NewRead): Supervision {
    return supervisionTaken(supervision ?? read.usualMode, agentOf(agent, read), read.elsewhere);
}

/** Agent `id` among those read; `undefined` until they are. */
function agentOf(id: string, { agents }: Pick<NewRead, "agents">): AgentInfo | undefined {
    return agents.find((agent) => agent.id === id);
}

/** Everything that can be chosen, in the order of the rows and of the line. */
export function settingsOf(choices: NewChoices, read: NewRead, words: Words): Setting[] {
    const mind = mindFor(choices, read);
    const { repository } = read;
    return [
        modelSetting(choices, read, mind, words),
        ...effortSetting(choices, read, mind, words),
        modeSetting(choices, read, words),
        roleSetting(choices, read, words),
        ...(repository === null
            ? []
            : [
                  ...branchSetting(choices, repository, words),
                  ...environmentSetting(choices, repository, words),
                  ...accountSetting(choices, repository),
              ]),
    ];
}

/**
 * All that is chosen in one line, as "Default model · Auto mode · No role · New branch from
 * origin/main". Of what is left open it leaves out the effort, which the window does not say either.
 */
export function settingsLine(choices: NewChoices, read: NewRead, words: Words): string {
    const { effort, brought } = mindFor(choices, read);
    const together = brought.model && brought.effort !== null;
    const said = settingsOf(choices, read, words).map((setting) => {
        switch (setting.id) {
            case "model":
                return together
                    ? `${modelSaid(choices, read)} and ${uncapitalized(effortSaid(brought.effort))}, ${byRole(choices, words)}`
                    : setting.said;
            case "effort":
                return together || (effort ?? brought.effort) === null ? null : setting.said;
            case "environment":
            case "account":
                return `${setting.label} ${setting.said}`;
            default:
                return setting.said;
        }
    });
    return said.filter((part) => part !== null).join(" · ");
}

/** The name of the model a session runs on. */
function modelSaid(choices: NewChoices, read: NewRead): string {
    const { offered, runs } = mindFor(choices, read);
    return modelName(offered, runs);
}

function effortSaid(effort: Effort | null): string {
    return EFFORT_CHOICES.find(([value]) => value === (effort ?? ""))?.[1] ?? "";
}

/** Where what was not chosen comes from. */
function byRole({ role }: NewChoices, words: Words): string {
    return `by the ${words.role(role ?? "")} ${uncapitalized(words.roleMenu)}`;
}

function modelSetting(choices: NewChoices, read: NewRead, mind: Mind, words: Words): Setting {
    const agent = agentOf(choices.agent, read);
    const [open, ...models] = modelChoices(agent, read.account, mind.model || null, words);
    // Left open, it is the role's where that brings one.
    const first: Choice = mind.brought.model
        ? { value: "", label: `${modelSaid(choices, read)}, ${byRole(choices, words)}` }
        : (open ?? { value: "", label: "" });
    const all = [first, ...models];
    return {
        id: "model",
        label: capitalized(words.terms.model),
        said: all.find(({ value }) => value === mind.model)?.label ?? mind.model,
        value: mind.model,
        choices: all,
        held: null,
        change: (model) => ({ model }),
    };
}

function effortSetting(
    choices: NewChoices,
    read: NewRead,
    { takes, effort, brought }: Mind,
    words: Words,
): Setting[] {
    const { usualEffort } = read;
    const agent = agentOf(choices.agent, read);
    const offered = takesEffort(agent) ? effortChoicesFor(takes, effort) : [];
    if (offered.length === 0) {
        return [];
    }
    const usual = usualEffort === null ? effortSaid(null) : `${effortSaid(null)} (${usualEffort})`;
    const open =
        brought.effort === null
            ? usual
            : `${effortSaid(brought.effort)}, ${byRole(choices, words)}`;
    const setting: Setting = {
        id: "effort",
        label: "Effort",
        said: effort === null ? open : effortSaid(effort),
        value: effort ?? "",
        choices: offered.map(([value, label]) => ({ value, label: value === "" ? open : label })),
        held: null,
        change: (value) => ({ effort: (value || null) as Effort | null }),
    };
    return [setting];
}

function modeSetting(choices: NewChoices, read: NewRead, words: Words): Setting {
    const { agent, role } = choices;
    const label = (mode: Supervision) => SUPERVISION_LABELS[mode];
    const held = roleHolds(role, read.roles, read.roleDefaults, agent);
    const mode = held ?? modeTaken(choices, read);
    const offered = supervisionChoices(mode, agentOf(agent, read), read.elsewhere);
    return {
        id: "mode",
        label: "Permissions",
        said: label(mode),
        value: mode,
        choices: offered.map(([value, name]) => ({ value, label: name })),
        held: heldSaid(role, held, words, label),
        change: (value) => ({ supervision: value as Supervision }),
    };
}

function roleSetting({ role }: NewChoices, { roles }: NewRead, words: Words): Setting {
    return {
        id: "role",
        label: words.roleMenu,
        said: role === null ? words.noRole : words.role(role),
        value: role ?? "",
        choices: roleOptions(roles, role, words).map(([value, label]) => {
            const about = value === "" ? label : roleAbout(value, roles, words);
            return about === label ? { value, label } : { value, label, hint: aboutAlone(about) };
        }),
        held: null,
        change: (value) => ({ role: value || null }),
    };
}

/** What a role is for without its name, which stands over it. */
function aboutAlone(about: string): string {
    return capitalized(about.slice(about.indexOf(": ") + 2));
}

function branchSetting(
    { branch: value }: NewChoices,
    { branches }: RepositoryRead,
    words: Words,
): Setting[] {
    if (branches === null) {
        return [];
    }
    const { choices, loading } = branches;
    const { branch } = words.terms;
    const base = choices?.base ?? `the default ${branch}`;
    const shown = branchShown(value, NEW_BRANCH, base, words);
    const setting: Setting = {
        id: "branch",
        label: capitalized(branch),
        // While they are read it says what it will be all the same, of a base not known yet.
        said: value === NEW_BRANCH && loading ? `New ${branch}` : `${shown.prefix} ${shown.name}`,
        value,
        choices: branchChoiceList(
            choices?.existing ?? [],
            NEW_BRANCH,
            loading ? `New ${branch}` : `New ${branch} from ${base}`,
        ),
        held: null,
        change: (picked) => ({ branch: picked }),
    };
    return [setting];
}

function environmentSetting(
    { environment }: NewChoices,
    { environments: { names, usual } }: RepositoryRead,
    words: Words,
): Setting[] {
    if (names.length === 0) {
        return [];
    }
    const value = environmentShown(names, usual, environment);
    const options: [string, string][] = [
        [OWN_SETUP, words.ownSetup],
        ...environmentOptions(names, usual),
    ];
    const setting = plain("environment", words.environmentShort, value, options);
    return [{ ...setting, change: (picked) => ({ environment: picked }) }];
}

function accountSetting(
    { agent, account }: NewChoices,
    { accounts, usualAccount }: RepositoryRead,
): Setting[] {
    if (!accountOffered(accounts, agent)) {
        return [];
    }
    if (usualAccount === undefined) {
        const reading = plain("account", "Account", "", []);
        return [{ ...reading, said: "…", held: "Reading the repository's default account…" }];
    }
    const names = accountNames(accounts, agent);
    const value = accountShown(names, usualAccount, account);
    const setting = plain("account", "Account", value, accountOptions(names, usualAccount));
    return [{ ...setting, change: (picked) => ({ account: picked }) }];
}

/** A setting that says the one of `options` it stands at. */
function plain(
    id: Setting["id"],
    label: string,
    value: string,
    options: [string, string][],
): Setting {
    return {
        id,
        label,
        said: options.find(([one]) => one === value)?.[1] ?? value,
        value,
        choices: options.map(([one, name]) => ({ value: one, label: name })),
        held: null,
        change: () => ({}),
    };
}
