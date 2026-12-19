// Sending one prompt to several agents at once, each in a task of its own, and comparing what
// two tasks changed. Pure, so it can be tested.

import type { AgentInfo, FileChange } from "./api/types";
import type { Choice } from "./autocomplete";
import { modelKept, modelName, modelsFor } from "./models";
import { uniqueTaskName } from "./tree";
import type { Words } from "./wording";

/** One more agent to run the same prompt on, and the model to run it with. */
export interface Variant {
    agent: string;
    /** A model name, or the empty string for the agent's default. */
    model: string;
}

/** What tells one variant from another, and what a menu holds it as. */
export function variantKey(variant: Variant): string {
    return `${variant.agent}\n${variant.model}`;
}

/** The variant a menu value stands for. */
export function variantFrom(key: string): Variant {
    const [agent = "", model = ""] = key.split("\n");
    return { agent, model };
}

/**
 * `variant` as it runs on `account`: its model while that account offers it, else its agent's
 * default (`modelKept`), as for one chosen before the task was put on another account.
 */
export function variantOn(
    variant: Variant,
    agents: AgentInfo[],
    account: string | null = null,
): Variant {
    const agent = agents.find((candidate) => candidate.id === variant.agent);
    return { ...variant, model: modelKept(modelsFor(agent, account), variant.model) };
}

/**
 * A variant as it is shown: "Codex, gpt-6.2-sol", the model by the name its agent gives it on
 * `account` where it has one ("Claude Code, Opus 4.8"), or the agent's name alone for its
 * default. A model no list names is shown as it is: New task shows its variants as they run
 * (`variantOn`) before naming them.
 */
export function variantLabel(
    variant: Variant,
    agents: AgentInfo[],
    account: string | null = null,
): string {
    const agent = agents.find((candidate) => candidate.id === variant.agent);
    const name = agent?.name ?? variant.agent;
    const models = modelsFor(agent, account);
    return variant.model ? `${name}, ${modelName(models, variant.model)}` : name;
}

/**
 * A variant as the list to add one from names it: always with its agent, since two agents may
 * offer a model of the same name, so that typing either finds it; an agent's default said to
 * be its default, with the model Swarmed runs it on where Swarmed chooses one.
 */
export function variantChoiceLabel(
    variant: Variant,
    agents: AgentInfo[],
    words: Words,
    account: string | null = null,
): string {
    if (variant.model) {
        return variantLabel(variant, agents, account);
    }
    const agent = agents.find((candidate) => candidate.id === variant.agent);
    const own = `${agent?.name ?? variant.agent}, default ${words.terms.model}`;
    const chosen = agent?.default_model;
    return chosen ? `${own} (${modelName(modelsFor(agent, account), chosen)})` : own;
}

/**
 * Every agent with each of its models on `account` (the task's, which each variant runs on
 * too), and with its default, to choose more variants from: without the ones chosen already
 * and the one the task runs on anyway, each as it runs on `account` (`variantOn`).
 */
export function variantChoices(
    agents: AgentInfo[],
    taken: Variant[],
    account: string | null = null,
): Variant[] {
    const used = new Set(taken.map((variant) => variantKey(variantOn(variant, agents, account))));
    return agents
        .flatMap((agent) =>
            ["", ...modelsFor(agent, account).models.map((entry) => entry.value)].map((model) => ({
                agent: agent.id,
                model,
            })),
        )
        .filter((variant) => !used.has(variantKey(variant)));
}

/**
 * `variantChoices` as an autocomplete's choices: each variant by its key, which `variantFrom`
 * reads back, and named as `variantChoiceLabel` names it.
 */
export function variantChoiceList(
    agents: AgentInfo[],
    taken: Variant[],
    words: Words,
    account: string | null = null,
): Choice[] {
    return variantChoices(agents, taken, account).map((variant) => ({
        value: variantKey(variant),
        label: variantChoiceLabel(variant, agents, words, account),
    }));
}

/**
 * The names of the tasks the variants run in: the first task's name with the agent's id after
 * it, numbered where that is taken, by another task or by an earlier variant.
 */
export function variantNames(base: string, variants: Variant[], taken: string[]): string[] {
    const used = [...taken, base];
    return variants.map((variant) => {
        const name = uniqueTaskName(`${base}-${variant.agent}`, used);
        used.push(name);
        return name;
    });
}

/** One file in a comparison of two tasks: what each of them did to it, if anything. */
export interface ComparedFile {
    path: string;
    left: FileChange | null;
    right: FileChange | null;
}

/** Every file either task changed, by path, with what each did to it. */
export function compared(left: FileChange[], right: FileChange[]): ComparedFile[] {
    const paths = [...new Set([...left, ...right].map((change) => change.path))].sort((a, b) =>
        a.localeCompare(b),
    );
    const find = (changes: FileChange[], path: string) =>
        changes.find((change) => change.path === path) ?? null;
    return paths.map((path) => ({ path, left: find(left, path), right: find(right, path) }));
}

/** How many lines a task added and removed in all, and in how many files. */
export function totals(changes: FileChange[]): { files: number; added: number; removed: number } {
    return {
        files: changes.length,
        added: changes.reduce((sum, change) => sum + (change.added ?? 0), 0),
        removed: changes.reduce((sum, change) => sum + (change.removed ?? 0), 0),
    };
}
