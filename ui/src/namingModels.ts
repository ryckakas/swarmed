// The model each agent names tasks and sessions on, and the one it answers side questions on
// (`/btw`), as the settings choose them: the menus' choices and what a change keeps. Pure, so it
// can be tested.

import type { AgentInfo } from "./api/types";
import type { Choice } from "./autocomplete";
import { everyModelOf, listedChoices, modelName, noModelChoice } from "./models";

/** The naming models as kept, by agent id. */
export type NamingModels = Record<string, string>;

/**
 * The models `agent` can name on, as a menu's choices (`listedChoices`): its default first,
 * which is what a session that leaves the model open runs on, then every model it offers on any
 * of its accounts, since naming is not tied to one, and the one chosen now where it offers that
 * no longer, so that the menu still shows it.
 */
export function namingModelChoices(agent: AgentInfo, current: string | undefined): Choice[] {
    const list = everyModelOf(agent);
    const own = agent.default_model
        ? `Its default (${modelName(list, agent.default_model)})`
        : "Its default";
    return listedChoices(noModelChoice(own, list.default), list.models, current);
}

/**
 * The models `agent` can answer a side question about one of its sessions on, as a menu's
 * choices: the session's own model first, which is what no choice means, then every model it
 * offers, and the one chosen now where it offers that no longer.
 */
export function sideModelChoices(agent: AgentInfo, current: string | undefined): Choice[] {
    const list = everyModelOf(agent);
    return listedChoices({ value: "", label: "The session's model" }, list.models, current);
}

/**
 * The naming models once `agent` names on `model`; an empty choice is its default again. The
 * side question models change the same way, an empty choice being the session's model.
 */
export function withNamingModel(
    models: NamingModels | undefined,
    agent: string,
    model: string,
): NamingModels {
    const { [agent]: _before, ...others } = models ?? {};
    return model === "" ? others : { ...others, [agent]: model };
}
