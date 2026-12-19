import { api } from "../api";
import type { Effort, Settings, Supervision } from "../api/types";
import {
    type RoleChoice,
    roleEffortChoices,
    roleModelChoice,
    roleModelChoices,
    roleStartsInChoices,
    startsInOffered,
    withRoleDefault,
} from "../roleDefaults";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { ModelPicker } from "./ModelPicker";
import { useAgents, useRoles } from "./options";
import { Picker } from "./Picker";
import { Row } from "./SettingsRow";

/** The name of the menu of the mode a role starts in, as the docs call it. */
const STARTS_IN = "Starts in";

/**
 * The model and effort each role's sessions start on, whoever starts them: the user, or an agent
 * with `spawn_session` or `start_task`, and the mode a role that changes no files starts them in
 * (Starts in), offered only on a role that holds one. A model or effort chosen for the session
 * wins; the mode is the role's whatever the session asked for. Agents cannot change these. The
 * models are every agent's on every account; the efforts those the model chosen takes, none
 * for a model that takes no effort.
 */
export function RoleDefaultsSettings({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const agents = useAgents();
    const roles = useRoles();
    const defaults = settings.role_defaults;
    const keep = (role: string, chosen: RoleChoice) =>
        void change(api, { role_defaults: withRoleDefault(defaults, role, chosen) });
    return (
        <section className="settings-group" aria-label="Role defaults">
            <h3>Role defaults</h3>
            <p className="settings-hint">
                The model and effort a new session with a role starts on, whether you start it or an{" "}
                {words.terms.agent} does, unless one is chosen for it. A model its{" "}
                {words.terms.agent} does not offer is passed over. Giving a session a role later
                changes neither. A role that changes no files also holds its sessions in a mode,
                from the start or once given the role: plan mode, or Auto, which counts only on
                Claude Code (on other {words.terms.agents} it is plan mode).{" "}
                {capitalized(words.terms.agents)} cannot change these.
            </p>
            {roles.map((role) => {
                const chosen = defaults?.[role.name];
                const name = words.role(role.name);
                const efforts = roleEffortChoices(agents, chosen?.model, chosen?.effort);
                return (
                    <Row key={role.name} label={name} hint={capitalized(role.description)}>
                        <span className="role-default">
                            <ModelPicker
                                label={`${name}: model`}
                                value={chosen?.model ?? ""}
                                onChange={(model) =>
                                    keep(role.name, roleModelChoice(agents, model, chosen?.effort))
                                }
                                choices={roleModelChoices(agents, chosen?.model)}
                            />
                            {efforts.length > 0 && (
                                <Picker
                                    label={`${name}: effort`}
                                    value={chosen?.effort ?? ""}
                                    onChange={(effort) =>
                                        keep(role.name, { effort: effort as Effort | "" })
                                    }
                                    options={efforts}
                                />
                            )}
                            {startsInOffered(role) && (
                                <Picker
                                    label={`${name}: ${STARTS_IN}`}
                                    prefix={STARTS_IN}
                                    value={chosen?.supervision ?? ""}
                                    onChange={(supervision) =>
                                        keep(role.name, {
                                            supervision: supervision as Supervision | "",
                                        })
                                    }
                                    options={roleStartsInChoices(role.supervision)}
                                />
                            )}
                        </span>
                    </Row>
                );
            })}
        </section>
    );
}
