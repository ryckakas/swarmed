// The model each agent names tasks and sessions on, as the settings choose it: the menu's
// choices and what a change keeps. Pure, so it can be tested.

import type { AgentInfo } from "./api/types";
import { modelLabel } from "./components/options";

/** The naming models as kept, by agent id. */
export type NamingModels = Record<string, string>;

/**
 * The models `agent` can name on, as `[value, label]`: its default first, which is what a
 * session that leaves the model open runs on, then every model it offers, and the one chosen
 * now where it offers that no longer, so that the menu still shows it.
 */
export function namingModelChoices(
    agent: AgentInfo,
    current: string | undefined,
): [value: string, label: string][] {
    const models = new Set(agent.models);
    if (current) {
        models.add(current);
    }
    const own = agent.default_model
        ? `Its default (${modelLabel(agent.default_model)})`
        : "Its default";
    return [["", own], ...[...models].map((model): [string, string] => [model, modelLabel(model)])];
}

/** The naming models once `agent` names on `model`; an empty choice is its default again. */
export function withNamingModel(
    models: NamingModels | undefined,
    agent: string,
    model: string,
): NamingModels {
    const { [agent]: _before, ...others } = models ?? {};
    return model === "" ? others : { ...others, [agent]: model };
}
