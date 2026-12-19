// The models an agent offers, as menus list them and as what is shown names them. Models are
// shown by the name the agent gives them (Claude Code's `displayName`, "Fable 5.1") and stored
// and sent by their value (what `--model` takes): a name is never stored or sent. Claude Code's
// list is each account's own (`account_models`): a menu for a session lists what its account
// offers. Pure, so it can be tested.

import type { AgentInfo, Effort, ModelInfo, ModelList } from "./api/types";
import type { Choice } from "./autocomplete";
import { type Words, wordsFor } from "./wording";

/** The heading of the models that follow the newest of their kind: Claude Code's aliases. */
export const LATEST_MODELS = "Latest versions";

/** The heading of the models that stay one version, folded in a menu until it is opened. */
export const PINNED_MODELS = "Pinned versions";

const NO_MODELS: ModelList = { default: null, models: [] };

/**
 * The models `agent` offers on `account` (`null`: the main account): for Claude Code the
 * account's own list, else the main account's, which is also what an account not listed (or
 * any other agent) offers. None while the agents are not read.
 */
export function modelsFor(agent: AgentInfo | undefined, account: string | null): ModelList {
    if (!agent) {
        return NO_MODELS;
    }
    const own =
        account !== null && Object.hasOwn(agent.account_models, account)
            ? agent.account_models[account]
            : undefined;
    return own ?? { default: agent.model_default, models: agent.models };
}

/**
 * `lists` as one, each model once by its value, named as the first list that has it names it:
 * what Settings offers where no one account is meant, such as a naming model or a role's.
 */
export function modelsUnion(lists: ModelList[]): ModelList {
    const seen = new Map<string, ModelInfo>();
    for (const entry of lists.flatMap((list) => list.models)) {
        if (!seen.has(entry.value)) {
            seen.set(entry.value, entry);
        }
    }
    const first = lists.find((list) => list.default !== null)?.default ?? null;
    return { default: first, models: [...seen.values()] };
}

/** Every model `agent` offers on any of its accounts, the main account's first. */
export function everyModelOf(agent: AgentInfo | undefined): ModelList {
    return modelsUnion([modelsFor(agent, null), ...Object.values(agent?.account_models ?? {})]);
}

/**
 * The entry for `value` in `list`: by its value, else by the full id an alias stands for, as
 * an agent reports the model it runs on (`claude-fable-5-2` for `fable`). `null` for none.
 */
export function modelEntry(list: ModelList, value: string): ModelInfo | null {
    return (
        list.models.find((entry) => entry.value === value) ??
        list.models.find((entry) => entry.resolved === value) ??
        null
    );
}

/** A model as shown: by its entry's name in `list`, else the value as it is. */
export function modelName(list: ModelList, value: string): string {
    return modelEntry(list, value)?.name ?? value;
}

/**
 * The entry whose efforts a session on `value` takes: Claude Code's `default` entry for the
 * default model (the empty value), else the model's own; `null` where neither is known.
 */
export function chosenModel(list: ModelList, value: string | null): ModelInfo | null {
    return value ? modelEntry(list, value) : list.default;
}

/** One model as a menu choice, under `group` if given, its description as its hint. */
function modelChoice(entry: ModelInfo, group: string | null): Choice {
    return {
        value: entry.value,
        label: entry.name,
        ...(entry.description ? { hint: entry.description } : {}),
        ...(group === null ? {} : { group }),
    };
}

/**
 * The choices of a menu of models: `first` (no model chosen), then `current` as it is where it
 * is set and no entry has it, so that a stored value the list no longer holds is still shown as
 * chosen, then the aliases, then the pinned versions. Each group is under its heading only
 * where both have models: an agent with no pinned versions has a plain list.
 */
export function listedChoices(
    first: Choice,
    models: ModelInfo[],
    current: string | null | undefined,
): Choice[] {
    const latest = models.filter((entry) => !entry.pinned);
    const pinned = models.filter((entry) => entry.pinned);
    const grouped = latest.length > 0 && pinned.length > 0;
    const unknown = current && !models.some((entry) => entry.value === current);
    return [
        first,
        ...(unknown ? [{ value: current, label: current }] : []),
        ...latest.map((entry) => modelChoice(entry, grouped ? LATEST_MODELS : null)),
        ...pinned.map((entry) => modelChoice(entry, grouped ? PINNED_MODELS : null)),
    ];
}

/** A choice of the empty value, with the description of what it runs on, if known, as its hint. */
export function noModelChoice(label: string, runsOn: ModelInfo | null): Choice {
    return runsOn?.description
        ? { value: "", label, hint: runsOn.description }
        : { value: "", label };
}

/**
 * The default model as a menu option names: the model itself where Swarmed chooses it, since
 * a session left on it runs on that one; else whatever the agent runs on by itself.
 */
function defaultModelLabel(agent: AgentInfo | undefined, list: ModelList, words: Words): string {
    const name = `Default ${words.terms.model}`;
    const chosen = agent?.default_model;
    return chosen ? `${name} (${modelName(list, chosen)})` : name;
}

/**
 * The models a session on `agent` and `account` can run on, as a menu's choices in the
 * style's words (`listedChoices`): its default first, with what Claude Code says of its
 * `default` entry as the hint.
 */
export function modelChoices(
    agent: AgentInfo | undefined,
    account: string | null = null,
    current: string | null = null,
    words: Words = wordsFor("plain"),
): Choice[] {
    const list = modelsFor(agent, account);
    const first = noModelChoice(defaultModelLabel(agent, list, words), list.default);
    return listedChoices(first, list.models, current);
}

/** The efforts a model can be asked for, as menu options. The empty one is the agent's default. */
export const EFFORT_CHOICES: [value: Effort | "", label: string][] = [
    ["", "Default effort"],
    ["low", "Low effort"],
    ["medium", "Medium effort"],
    ["high", "High effort"],
    ["xhigh", "Extra high effort"],
    ["max", "Maximum effort"],
];

/**
 * The efforts offered on the model `entry` (`chosenModel`), as menu options: every one where
 * what it takes is not known, else its own and the agent's default, with `current` too where
 * it takes that no longer, so that it is still shown as chosen. None for a model that takes no
 * effort, whose menu is then not shown.
 */
export function effortChoicesFor(
    entry: ModelInfo | null,
    current: Effort | null,
): [value: Effort | "", label: string][] {
    const takes = entry?.efforts ?? null;
    if (takes === null) {
        return EFFORT_CHOICES;
    }
    if (takes.length === 0) {
        return [];
    }
    return EFFORT_CHOICES.filter(
        ([effort]) => effort === "" || effort === current || takes.includes(effort),
    );
}

/** `effort` if the model `entry` takes it, or it is not known what it takes; else none. */
export function effortTaken(entry: ModelInfo | null, effort: Effort | null): Effort | null {
    const takes = entry?.efforts ?? null;
    return effort === null || takes === null || takes.includes(effort) ? effort : null;
}

/**
 * `model` if `list` offers it (by its value, or the id an alias stands for), or `list` holds
 * none, so that what it offers is not known; else the empty value, its default. What a task
 * picked on one account is sent with once another, which does not offer that model, is chosen:
 * a menu shows it, and the task runs on, the account's default instead.
 */
export function modelKept(list: ModelList, model: string): string {
    return list.models.length === 0 || modelEntry(list, model) !== null ? model : "";
}

/**
 * What a session of `agent` on `account` runs on for the `model` chosen: that model while the
 * account offers it (`modelKept`), else its default, with the entry whose efforts it takes
 * (`chosenModel`).
 */
export function mindOn(
    agent: AgentInfo | undefined,
    account: string | null,
    model: string,
): { model: string; takes: ModelInfo | null } {
    const list = modelsFor(agent, account);
    const kept = modelKept(list, model);
    return { model: kept, takes: chosenModel(list, kept || null) };
}
