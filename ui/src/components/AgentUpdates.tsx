import { useState } from "react";
import { api } from "../api";
import type { AgentSetup, Settings } from "../api/types";
import { iconForAgent } from "../providerIcons";
import { agentUpdatesLabel } from "../settingsMenu";
import { useStore } from "../store";
import { roomiest, type UpkeepSeen, upkeepLine } from "../upkeep";
import { useNow } from "../useNow";
import { useWords } from "../useWords";
import { ProviderMark } from "./ProviderMark";
import { Row } from "./SettingsRow";
import { Switch } from "./Switch";

/** How often the lines read the clock again, for their "today" and "yesterday". */
const CLOCK_MS = 60_000;

/** An agent as it is listed here: its setup, `null` for one set up by hand in `agents.toml`. */
interface Listed {
    id: string;
    name: string;
    setup: AgentSetup | null;
}

/**
 * Agents being kept up to date, a part of Settings → Agents: the switch for all of it, then how
 * each installed agent stands (`upkeepLine`). The buttons that read an agent's models by hand are
 * in its own part and work either way. Agents cannot change the switch.
 */
export function AgentUpdates({ agents, settings }: { agents: Listed[]; settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const now = new Date(useNow(true, CLOCK_MS));
    const on = settings.agent_updates;
    const label = agentUpdatesLabel(words);
    const { agents: many, models } = words.terms;
    const installed = agents.filter(({ setup }) => setup === null || setup.installed !== null);
    return (
        <>
            <Row
                label={label}
                hint={`Once a day Swarmed updates the ${many}' CLIs that it can update. It also reads again which ${models} and options they offer, once a day and when one of them changes. Off stops both; the buttons that read ${models} by hand stay.`}
            >
                <Switch
                    label={label}
                    checked={on}
                    onChange={(agent_updates) => void change(api, { agent_updates })}
                />
            </Row>
            <ul className="agent-updates">
                {installed.map((agent) => (
                    <AgentUpdate key={agent.id} agent={agent} seen={{ on, now, words }} />
                ))}
            </ul>
        </>
    );
}

/** One agent's line, with a moving dot beside its name while something of it runs. */
function AgentUpdate({ agent, seen }: { agent: Listed; seen: UpkeepSeen }) {
    const line = upkeepLine(agent.setup, seen);
    return (
        <li className="agent-update" aria-busy={line.running}>
            <p className="settings-label agent-name">
                <ProviderMark icon={iconForAgent(agent.id)} />
                {agent.name}
                {line.running && <span className="running-dot" aria-hidden="true" />}
            </p>
            <Said text={line.said} />
            <Said text={line.models ?? ""} />
        </li>
    );
}

/**
 * What a line says, as plain text, whatever a program printed into it. It keeps the room of the
 * longest it said while the settings are open, which lies unseen under it: an update says one
 * word as it runs, and the lines under it stay where they are.
 */
function Said({ text }: { text: string }) {
    const [kept, setKept] = useState(text);
    const room = roomiest(kept, text);
    if (room !== kept) {
        setKept(room);
    }
    if (room === "") {
        return null;
    }
    return (
        <p className="settings-hint agent-update-said">
            <span className="agent-update-room" aria-hidden="true">
                {room}
            </span>
            <span>{text}</span>
        </p>
    );
}
