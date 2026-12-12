// The model and effort each role's sessions start on, and the mode a role that changes no files
// starts them in, as the settings choose them: the menus' choices and what a change keeps. Pure,
// so it can be tested; the core checks what is saved.

import type { AgentInfo, Effort, RoleDefault, RoleInfo, Supervision } from "./api/types";
import { modelLabel, SUPERVISION_LABELS } from "./components/options";

/** The role defaults as kept, by role. */
export type RoleDefaults = Record<string, RoleDefault>;

/**
 * The models a role's sessions can be given, as `[value, label]`: none first, which leaves it to
 * the agent, then every model an agent offers, each once, and the one chosen now where no agent
 * offers it any longer, so that the menu still shows it.
 */
export function roleModelChoices(
    agents: AgentInfo[],
    current: string | null | undefined,
): [value: string, label: string][] {
    const models = new Set(agents.flatMap((agent) => agent.models));
    if (current) {
        models.add(current);
    }
    return [
        ["", "Agent's model"],
        ...[...models].map((model): [string, string] => [model, modelLabel(model)]),
    ];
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
