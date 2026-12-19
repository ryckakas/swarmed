// The model and effort each role's sessions start on, and the mode a role that changes no files
// starts them in, as the settings choose them: the menus' choices and what a change keeps. Pure,
// so it can be tested; the core checks what is saved.

import type { AgentInfo, Effort, ModelInfo, RoleDefault, RoleInfo, Supervision } from "./api/types";
import type { Choice } from "./autocomplete";
import { SUPERVISION_LABELS } from "./components/options";
import {
    EFFORT_CHOICES,
    effortChoicesFor,
    effortTaken,
    everyModelOf,
    listedChoices,
    modelEntry,
    modelsUnion,
} from "./models";

/** The role defaults as kept, by role. */
export type RoleDefaults = Record<string, RoleDefault>;

/**
 * The models a role's sessions can be given, as a menu's choices (`listedChoices`): none first,
 * which leaves it to the agent, then every model an agent offers on any account, each once by
 * its value, named as the first agent to offer it names it, and the one chosen now where no
 * agent offers it any longer, so that the menu still shows it.
 */
export function roleModelChoices(
    agents: AgentInfo[],
    current: string | null | undefined,
): Choice[] {
    const every = modelsUnion(agents.map(everyModelOf));
    return listedChoices({ value: "", label: "Agent's model" }, every.models, current);
}

/**
 * The efforts a role's sessions can be given on `model` (none: the agent's), as menu options:
 * those the model takes where an agent says (`effortChoicesFor`), with `current` kept; none for
 * a model that takes no effort; every one where the model is the agent's or not known.
 */
export function roleEffortChoices(
    agents: AgentInfo[],
    model: string | null | undefined,
    current: Effort | null | undefined,
): [value: Effort | "", label: string][] {
    if (!model) {
        return EFFORT_CHOICES;
    }
    return effortChoicesFor(roleModel(agents, model), current ?? null);
}

/** The entry of `model` among every agent's models on any account; `null` for none. */
function roleModel(agents: AgentInfo[], model: string): ModelInfo | null {
    return modelEntry(modelsUnion(agents.map(everyModelOf)), model);
}

/**
 * What choosing `model` for a role changes: the model, and the effort chosen, `effort`, which
 * is left to the agent where the model does not take it.
 */
export function roleModelChoice(
    agents: AgentInfo[],
    model: string,
    effort: Effort | null | undefined,
): RoleChoice {
    const entry = model ? roleModel(agents, model) : null;
    return { model, effort: effortTaken(entry, effort ?? null) ?? "" };
}

/**
 * The modes a role that changes no files can be set to start in, as `[value, label]`: none
 * first, which leaves it to the role's own (`own`), then plan mode and Auto (`STARTS_IN` in
 * `roles.rs`).
 */
export function roleStartsInChoices(own: Supervision): [value: Supervision | "", label: string][] {
    return [
        ["", `Default (${SUPERVISION_LABELS[own]})`],
        ["plan", SUPERVISION_LABELS.plan],
        ["auto", SUPERVISION_LABELS.auto],
    ];
}

/** Whether Role defaults offer `role` a mode to start in: only a role that holds one does. */
export function startsInOffered(role: RoleInfo): role is RoleInfo & { supervision: Supervision } {
    return role.supervision !== null;
}

/** What a change in Role defaults chooses for a role: each one left out stays as it was. */
export interface RoleChoice {
    model?: string;
    effort?: Effort | "";
    supervision?: Supervision | "";
}

/**
 * The role defaults once `role`'s model, effort or mode is changed to `chosen`: an empty choice
 * is none, and a role left with none of them is taken out, as the core keeps them.
 */
export function withRoleDefault(
    defaults: RoleDefaults | undefined,
    role: string,
    chosen: RoleChoice,
): RoleDefaults {
    const before = defaults?.[role] ?? {};
    const now: RoleDefault = {};
    const model = "model" in chosen ? chosen.model : before.model;
    const effort = "effort" in chosen ? chosen.effort : before.effort;
    const supervision = "supervision" in chosen ? chosen.supervision : before.supervision;
    if (model) {
        now.model = model;
    }
    if (effort) {
        now.effort = effort;
    }
    if (supervision) {
        now.supervision = supervision;
    }
    const others = Object.entries(defaults ?? {}).filter(([name]) => name !== role);
    const kept = Object.keys(now).length > 0 ? [[role, now] as const] : [];
    return Object.fromEntries([...others, ...kept]);
}
