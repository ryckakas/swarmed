import { type FormEvent, useEffect, useId, useState } from "react";
import { api } from "../api";
import type { AgentInfo, AgentSetup, Settings } from "../api/types";
import { iconForAgent } from "../providerIcons";
import { hookKey, useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, withArticle } from "../wording";
import { useAgents } from "./options";
import { ProviderMark } from "./ProviderMark";

/**
 * The agents sessions can run on: whether each is installed, a button that installs it, how to
 * sign in to it, and the models it offers. What used to be commands in a terminal and a file
 * edited by hand.
 */
export function AgentsSettings({ settings }: { settings: Settings }) {
    const configured = useAgents("configured");
    const modelsByAgent = new Map(Object.entries(settings.naming_models ?? {}));
    const change = useStore((state) => state.changeSettings);
    const words = useWords();
    const report = useStore((state) => state.report);
    const [setups, setSetups] = useState<AgentSetup[]>([]);
    // biome-ignore lint/correctness/useExhaustiveDependencies: read once, when the settings open
    useEffect(() => {
        api.agentSetups().then(setSetups).catch(report);
    }, []);
    const replace = (changed: AgentSetup) => {
        setSetups((all) => all.map((setup) => (setup.id === changed.id ? changed : setup)));
        // The agent and model menus elsewhere read the agents again.
        useStore.getState().agentsChanged();
    };

    return (
        <section className="settings-group" aria-label={capitalized(words.terms.agents)}>
            <h3>{capitalized(words.terms.agents)}</h3>
            <p className="settings-hint">
                Sessions run on Claude Code unless you choose another agent. Swarmed installs an
                agent when you ask it to; signing in stays between you and the agent.
            </p>
            {setups.map((setup) => (
                <AgentRow key={setup.id} setup={setup} onChange={replace} />
            ))}
            <h3>Naming model</h3>
            <p className="settings-hint">
                Save a model ID for any configured agent, or clear the field to use its default.
                Claude Code and supported installations of Codex and OpenCode can generate titles.
                For other adapters, Swarmed uses the opening words of your message.
            </p>
            {configured.map((agent) => {
                const saved = modelsByAgent.get(agent.id) ?? "";
                return (
                    <NamingModel
                        key={JSON.stringify([agent.id, saved])}
                        agent={agent}
                        saved={saved}
                        onSave={(model) => {
                            const models = { ...settings.naming_models, [agent.id]: model };
                            if (!model) {
                                delete models[agent.id];
                            }
                            void change(api, { naming_models: models });
                        }}
                    />
                );
            })}
        </section>
    );
}

/** An agent can accept a model ID even when it has supplied no list of models. */
function NamingModel({
    agent,
    saved,
    onSave,
}: {
    agent: AgentInfo;
    saved: string;
    onSave(model: string): void;
}) {
    const [typed, setTyped] = useState(saved);
    const list = useId();
    const model = typed.trim();
    return (
        <form
            className="settings-row"
            onSubmit={(event) => {
                event.preventDefault();
                onSave(model);
            }}
        >
            <label className="settings-label" htmlFor={`${list}-model`}>
                {agent.name}
            </label>
            <div className="key-row">
                <input
                    id={`${list}-model`}
                    className="key-input"
                    aria-label={`${agent.name} naming model`}
                    placeholder="Agent default"
                    list={list}
                    spellCheck={false}
                    value={typed}
                    onChange={(event) => setTyped(event.target.value)}
                />
                <datalist id={list}>
                    {agent.models.map((offered) => (
                        <option key={offered} value={offered} />
                    ))}
                </datalist>
                <button className="button" type="submit" disabled={saved === model}>
                    Save
                </button>
            </div>
        </form>
    );
}

/** Whether sessions can run on the agent as things are: it is installed and set up. */
export function isReady(setup: AgentSetup): boolean {
    return setup.installed !== null && setup.configured;
}

/** The green tick in front of an agent that is ready to use. */
function ReadyMark() {
    return (
        <svg className="agent-ready" viewBox="0 0 16 16" role="img" aria-label="Ready to use">
            <rect x="1.5" y="1.5" width="13" height="13" rx="3.5" />
            <path d="M4.6 8.3l2.3 2.3 4.5-5" />
        </svg>
    );
}

/** What is to be said about an agent's state, and what the user can do next. */
function stateOf(setup: AgentSetup): string {
    if (setup.installed === null) {
        return "Not installed";
    }
    return setup.configured ? `Ready, at ${setup.installed}` : `Installed at ${setup.installed}`;
}

function AgentRow({ setup, onChange }: { setup: AgentSetup; onChange(setup: AgentSetup): void }) {
    const report = useStore((state) => state.report);
    // Asked before anything is installed: the command is shown and has to be agreed to.
    const [asking, setAsking] = useState(false);
    const [installing, setInstalling] = useState(false);
    // An installer's output comes as a hook's does, under no repository and the agent's id.
    const printedFor = hookKey("", setup.id);
    const printed = useStore((state) => state.hookLines[printedFor] ?? null);
    const forgetHookLine = useStore((state) => state.forgetHookLine);

    const install = () => {
        setAsking(false);
        setInstalling(true);
        forgetHookLine(printedFor);
        api.agentInstall(setup.id)
            .then(onChange)
            .catch(report)
            .finally(() => setInstalling(false));
    };
    const configure = (models: string[] | null) =>
        api.agentConfigure(setup.id, models).then(onChange).catch(report);

    return (
        <div className="agent-row">
            <div className="settings-row">
                <div>
                    <p className="settings-label agent-name">
                        {isReady(setup) && <ReadyMark />}
                        <ProviderMark icon={iconForAgent(setup.id)} />
                        {setup.name}
                    </p>
                    <p className="settings-hint">{setup.about}</p>
                    <p className="settings-hint">{stateOf(setup)}</p>
                    {setup.installed !== null && <p className="settings-hint">{setup.sign_in}</p>}
                </div>
                {setup.installed === null && !asking && (
                    <button
                        type="button"
                        className="button"
                        disabled={installing}
                        onClick={() => setAsking(true)}
                    >
                        {installing ? "Installing…" : "Install"}
                    </button>
                )}
                {setup.installed !== null && !setup.configured && (
                    <button type="button" className="button" onClick={() => void configure(null)}>
                        Set up
                    </button>
                )}
            </div>
            {asking && (
                <div className="agent-ask">
                    <p>
                        This runs <code>{setup.install_command}</code> on this Mac.
                    </p>
                    <button type="button" className="button" onClick={() => setAsking(false)}>
                        Not now
                    </button>
                    <button type="button" className="button button-primary" onClick={install}>
                        Install
                    </button>
                </div>
            )}
            {installing && <p className="agent-output mono">{printed ?? "Starting…"}</p>}
            {setup.configured && setup.model_source === "agent" && (
                <OwnModels setup={setup} onChange={onChange} />
            )}
            {setup.configured && setup.model_source === "openrouter" && (
                <Models models={setup.models} onChange={(models) => void configure(models)} />
            )}
        </div>
    );
}

/**
 * The models of an agent that knows them itself: read from the agent, not typed in. Asked
 * for by itself the first time, and again whenever the user wants the list brought up to date.
 */
function OwnModels({ setup, onChange }: { setup: AgentSetup; onChange(setup: AgentSetup): void }) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const [asking, setAsking] = useState(false);
    const ask = () => {
        setAsking(true);
        api.agentModelsRefresh(setup.id)
            .then(onChange)
            .catch(report)
            .finally(() => setAsking(false));
    };
    const unknown = setup.models.length === 0;
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked once, when nothing is known yet
    useEffect(() => {
        if (unknown) {
            ask();
        }
    }, []);
    return (
        <div className="agent-models">
            <p className="settings-hint">{ownModelsLine(setup, asking)}</p>
            <ul className="model-chips">
                {setup.models.map((model) => (
                    <li key={model} className="model-chip mono">
                        {model}
                    </li>
                ))}
            </ul>
            <button type="button" className="button" disabled={asking} onClick={ask}>
                {asking ? "Asking…" : `Read the ${words.terms.models} again`}
            </button>
        </div>
    );
}

/** What stands above the models an agent told Swarmed about. */
export function ownModelsLine(setup: AgentSetup, asking: boolean): string {
    if (setup.models.length > 0) {
        return `Models ${setup.name} offers on your account. Its own default is used unless you pick one:`;
    }
    return asking
        ? `Asking ${setup.name} which models it offers…`
        : `${setup.name} has not said which models it offers. Its own default is used.`;
}

/** The models an agent's menu offers: taken out one by one, added from OpenRouter's own list. */
function Models({ models, onChange }: { models: string[]; onChange(models: string[]): void }) {
    const words = useWords();
    const [typed, setTyped] = useState("");
    // Every model OpenRouter has, fetched when the box is first used; typing narrows them down.
    const [known, setKnown] = useState<string[] | null>(null);
    const fetchKnown = () => {
        if (known === null) {
            setKnown([]);
            // Without the list the box still takes any id typed into it.
            api.openrouterModels()
                .then(setKnown)
                .catch(() => undefined);
        }
    };
    const add = (event: FormEvent) => {
        event.preventDefault();
        const model = typed.trim();
        if (model !== "" && !models.includes(model)) {
            onChange([...models, model]);
        }
        setTyped("");
    };
    return (
        <div className="agent-models">
            <p className="settings-hint">Models offered when a session runs on it:</p>
            <ul className="model-chips">
                {models.map((model) => (
                    <li key={model} className="model-chip mono">
                        {model}
                        <button
                            type="button"
                            aria-label={`Stop offering ${model}`}
                            title={`Stop offering this ${words.terms.model}`}
                            onClick={() => onChange(models.filter((other) => other !== model))}
                        >
                            ×
                        </button>
                    </li>
                ))}
            </ul>
            <form className="key-row" onSubmit={add}>
                <input
                    className="key-input"
                    aria-label={`${capitalized(withArticle(words.terms.model))} to offer`}
                    placeholder={`Add ${withArticle(words.terms.model)}, such as openrouter/openai/…`}
                    list="openrouter-models"
                    spellCheck={false}
                    value={typed}
                    onFocus={fetchKnown}
                    onChange={(event) => setTyped(event.target.value)}
                />
                <datalist id="openrouter-models">
                    {(known ?? []).map((model) => (
                        <option key={model} value={model} />
                    ))}
                </datalist>
                <button type="submit" className="button" disabled={typed.trim() === ""}>
                    Add
                </button>
            </form>
        </div>
    );
}
