import { type FormEvent, type ReactNode, useEffect, useState } from "react";
import { MAIN_ACCOUNT_LABEL } from "../accounts";
import { api } from "../api";
import type { AgentInfo, AgentSetup, Settings } from "../api/types";
import { guideModelFor } from "../guide";
import { modelsFor } from "../models";
import { namingModelChoices, sideModelChoices, withNamingModel } from "../namingModels";
import { iconForAgent } from "../providerIcons";
import {
    agentPart,
    agentUpdatesLabel,
    guidesLabel,
    type PartOf,
    type SettingsPart,
    settingsParts,
} from "../settingsMenu";
import { hookKey, reportUnasked, useStore } from "../store";
import { useLinkBack } from "../useLinkBack";
import { useWords } from "../useWords";
import { capitalized, type Words, withArticle } from "../wording";
import { AccountsSettings } from "./AccountsSettings";
import { AgentUpdates } from "./AgentUpdates";
import { ModelPicker } from "./ModelPicker";
import { CLAUDE, useAgents } from "./options";
import { Picker } from "./Picker";
import { ProviderMark } from "./ProviderMark";
import { PartsRead, SettingsParts } from "./SettingsParts";
import { Row } from "./SettingsRow";

/**
 * The agents sessions can run on, each a part of its own: whether it is installed, a button that
 * installs it, how to sign in to it, the models it offers, and the model it names tasks and
 * sessions on. What used to be commands in a terminal and a file edited by hand. Who writes pull
 * requests' guides is a part after them, and so is how the agents are kept up to date. An agent's
 * tab has its mark, and a tick once it is ready, so that one look says which are.
 */
export function AgentsSettings({ settings }: { settings: Settings }) {
    const words = useWords();
    const [setups, setSetups] = useSetups();
    const [installing, setInstalling] = useState<string[]>([]);
    const agents = useAgents();
    if (setups === null) {
        return <PartsRead count={USUAL_PARTS} said={`Reading the ${words.terms.agents}…`} />;
    }
    const listed = listedAgents(setups, agents);
    const replace = (changed: AgentSetup) => {
        setSetups((all) => (all ?? []).map((setup) => (setup.id === changed.id ? changed : setup)));
        // The agent and model menus elsewhere read the agents again.
        useStore.getState().agentsChanged();
    };
    // Kept here, as an agent's tab says that its install runs, whichever part is shown.
    const install = (id: string) => {
        setInstalling((all) => [...all, id]);
        useStore.getState().forgetHookLine(hookKey("", id));
        api.agentInstall(id)
            .then(replace)
            .catch(useStore.getState().report)
            .finally(() => setInstalling((all) => all.filter((one) => one !== id)));
    };
    const own: Record<PartOf<"agents">, ReactNode> = {
        guides: <GuideWriter agents={agents} settings={settings} />,
        updates: <AgentUpdates agents={listed} settings={settings} />,
    };
    const parts: SettingsPart[] = [
        ...listed.map(({ id, name }) => [agentPart(id), name] as const),
        ...settingsParts(words).agents,
    ];
    const ofPart = (part: string) => listed.find(({ id }) => agentPart(id) === part);
    return (
        <SettingsParts
            tab="agents"
            parts={parts}
            mark={(part) => {
                const one = ofPart(part);
                return one && <AgentMark listed={one} installing={installing.includes(one.id)} />;
            }}
        >
            {(part) => {
                const one = ofPart(part);
                return (
                    <section
                        className="settings-group"
                        aria-label={capitalized(words.terms.agents)}
                    >
                        {one === undefined ? (
                            own[part as PartOf<"agents">]
                        ) : (
                            <ListedPart
                                listed={one}
                                settings={settings}
                                installing={installing.includes(one.id)}
                                onInstall={() => install(one.id)}
                                onChange={replace}
                            />
                        )}
                    </section>
                );
            }}
        </SettingsParts>
    );
}

/**
 * How many tabs hold their room while the agents are read: those Swarmed knows, the guides and the
 * updates.
 */
const USUAL_PARTS = 8;

/**
 * The agents Swarmed can set up, `null` until they are read: until then none is known to lack a
 * setup. Read again whenever the agents change, here or by an update in the background, and once a
 * lost link is back. What was read stays until the new answer is in, or if none comes.
 */
function useSetups() {
    const [setups, setSetups] = useState<AgentSetup[] | null>(null);
    const version = useStore((state) => state.agentsVersion);
    const linkBack = useLinkBack();
    // biome-ignore lint/correctness/useExhaustiveDependencies: version and linkBack exist to trigger a re-read
    useEffect(() => {
        let current = true;
        api.agentSetups().then(
            // One asked for before the last change can answer after it, with what was before.
            (read) => current && setSetups(read),
            (error: unknown) => {
                reportUnasked(error);
                if (current) {
                    setSetups((shown) => shown ?? []);
                }
            },
        );
        return () => {
            current = false;
        };
    }, [version, linkBack]);
    return [setups, setSetups] as const;
}

/**
 * An agent as Settings lists it: its setup, `null` for one set up by hand in `agents.toml`, and what
 * sessions run on, `null` until it is installed and set up.
 */
interface ListedAgent {
    id: string;
    name: string;
    setup: AgentSetup | null;
    agent: AgentInfo | null;
}

/** The agents Swarmed can set up, in their order, then those set up by hand. */
export function listedAgents(setups: AgentSetup[], agents: AgentInfo[]): ListedAgent[] {
    const known = setups.map((setup) => {
        const agent = agents.find((one) => one.id === setup.id) ?? null;
        return { id: setup.id, name: setup.name, setup, agent };
    });
    const byHand = agents
        .filter((agent) => setups.every((setup) => setup.id !== agent.id))
        .map((agent) => ({ id: agent.id, name: agent.name, setup: null, agent }));
    return [...known, ...byHand];
}

/** An agent's mark in its tab, with the tick of one that is ready, or a moving dot as it is installed. */
function AgentMark({ listed, installing }: { listed: ListedAgent; installing: boolean }) {
    return (
        <>
            {installing && <span className="running-dot" role="img" aria-label="Installing" />}
            {listed.setup !== null && isReady(listed.setup) && <ReadyMark />}
            <ProviderMark icon={iconForAgent(listed.id)} />
        </>
    );
}

/** What an agent's row does with its setup, and whether its installer runs. */
interface SetupProps {
    installing: boolean;
    onInstall(): void;
    onChange(setup: AgentSetup): void;
}

/** One agent's part: its state and setup, and the models it works on besides its sessions'. */
function ListedPart(props: SetupProps & { listed: ListedAgent; settings: Settings }) {
    const { listed, settings, ...does } = props;
    const { setup, agent } = listed;
    const models = agent && <AgentModels agent={agent} settings={settings} />;
    if (setup === null) {
        return (
            <div className="agent-row">
                <p className="settings-label agent-name">
                    <ProviderMark icon={iconForAgent(listed.id)} />
                    {listed.name}
                </p>
                {models}
            </div>
        );
    }
    return (
        <>
            <p className="settings-hint">
                Sessions run on Claude Code unless you choose another agent. Swarmed installs an
                agent when you ask it to; signing in stays between you and the agent.
            </p>
            <AgentRow
                setup={setup}
                naming={
                    <>
                        {agent && setup.model_source === "built_in" && (
                            <ClaudeModels agent={agent} updates={settings.agent_updates} />
                        )}
                        {models}
                        {/* Only Claude Code has accounts for now (`accounts.rs`). */}
                        {setup.id === CLAUDE && <AccountsSettings />}
                    </>
                }
                {...does}
            />
        </>
    );
}

/**
 * Who writes a pull request's guide: an agent and its model, whatever session is on screen. It
 * decides what a guide costs, so agents cannot change it. An agent chosen starts on the model
 * `guideModelFor` gives it: Sonnet for Claude Code, its own default for any other.
 */
function GuideWriter({ agents, settings }: { agents: AgentInfo[]; settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const { guide_agent: agentId, guide_model: model } = settings;
    const agent = agents.find((one) => one.id === agentId);
    const agentChoices = agents.map((one): [string, string] => [one.id, one.name]);
    // One no longer set up is still shown, as chosen, until another is picked.
    const choices: [string, string][] = agent
        ? agentChoices
        : [...agentChoices, [agentId, agentId]];
    return (
        <Row
            label={guidesLabel(words)}
            hint={`Who writes a guided reading of a ${words.terms.pullRequest}, from its diff and its own text alone, with no tools. A larger ${words.terms.model} reads a large diff better, and costs more.`}
        >
            <div className="guide-writer">
                <Picker
                    label="Guide writer"
                    value={agentId}
                    onChange={(id) =>
                        void change(api, { guide_agent: id, guide_model: guideModelFor(id) })
                    }
                    options={choices}
                />
                <ModelPicker
                    label="Guide writer's model"
                    value={model}
                    onChange={(chosen) => void change(api, { guide_model: chosen })}
                    choices={
                        agent
                            ? namingModelChoices(agent, model || undefined)
                            : [{ value: "", label: "Its default" }]
                    }
                />
            </div>
        </Row>
    );
}

/**
 * The model `agent` names on, among its own settings: a task or session is named by the agent
 * it runs on, with that agent's own login, so naming never needs another agent's account.
 * Agents cannot change it.
 */
function NamingModel({ agent, settings }: { agent: AgentInfo; settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const chosen = settings.naming_models;
    return (
        <Row
            label={`Naming ${words.terms.model}`}
            hint={`What it names a new ${words.terms.task} or session on. A smaller one is quicker and costs less.`}
        >
            <ModelPicker
                label={`${agent.name}: naming model`}
                value={chosen?.[agent.id] ?? ""}
                onChange={(model) =>
                    void change(api, { naming_models: withNamingModel(chosen, agent.id, model) })
                }
                choices={namingModelChoices(agent, chosen?.[agent.id])}
            />
        </Row>
    );
}

/** The models `agent` works on besides its sessions': naming them, and side questions on them. */
function AgentModels({ agent, settings }: { agent: AgentInfo; settings: Settings }) {
    return (
        <>
            <NamingModel agent={agent} settings={settings} />
            <SideModel agent={agent} settings={settings} />
        </>
    );
}

/**
 * The model `agent` answers a side question about one of its sessions on (`/btw`), among its own
 * settings: the session's own model when none is chosen. Agents cannot change it.
 */
function SideModel({ agent, settings }: { agent: AgentInfo; settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const chosen = settings.side_models;
    return (
        <Row
            label={`Side question ${words.terms.model}`}
            hint={`What a side question about a session on this ${words.terms.agent} is answered on. The session's own ${words.terms.model} understands it best; a smaller one is quicker and costs less.`}
        >
            <ModelPicker
                label={`${agent.name}: side question model`}
                value={chosen?.[agent.id] ?? ""}
                onChange={(model) =>
                    void change(api, { side_models: withNamingModel(chosen, agent.id, model) })
                }
                choices={sideModelChoices(agent, chosen?.[agent.id])}
            />
        </Row>
    );
}

/**
 * Claude Code's models, which it lists itself for each account, as its own `/model` does: per
 * account, the main one first, how many it offers, and a button that asks Claude Code again (it
 * is started briefly and sends no message, so no model is called). Each list is also read again
 * by itself while agents are kept up to date (`updates`), and only by hand otherwise.
 */
function ClaudeModels({ agent, updates }: { agent: AgentInfo; updates: boolean }) {
    const words = useWords();
    const accounts = [null, ...Object.keys(agent.account_models)];
    return (
        <div className="agent-models">
            <p className="settings-hint">
                {capitalized(words.terms.models)} {agent.name} offers on each account, as its own
                /model lists them. {readAgainSaid(agent.name, updates, words)}
            </p>
            <ul className="account-models">
                {accounts.map((account) => (
                    <AccountModels key={account ?? ""} agent={agent} account={account} />
                ))}
            </ul>
        </div>
    );
}

/** When an agent's models are read again, with the switch for its updates on and off. */
export function readAgainSaid(name: string, updates: boolean, words: Words): string {
    return updates
        ? `Read again by itself once a day, and when ${name} changes.`
        : `Read again only when you ask for it here, as ${agentUpdatesLabel(words)} is off.`;
}

/**
 * One account's line in `ClaudeModels`. Asking keeps the line as it is and the button as wide
 * as before, its dot moving while Claude Code is asked; the menus read the list again once it
 * is in.
 */
function AccountModels({ agent, account }: { agent: AgentInfo; account: string | null }) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const [asking, setAsking] = useState(false);
    const count = modelsFor(agent, account).models.length;
    const ask = () => {
        setAsking(true);
        api.modelsRefresh(agent.id, account)
            .then(() => useStore.getState().agentsChanged())
            .catch(report)
            .finally(() => setAsking(false));
    };
    return (
        <li className="account-models-row">
            <span className="settings-hint">{accountModelsLine(account, count, words.terms)}</span>
            <button
                type="button"
                className="button account-models-ask"
                disabled={asking}
                onClick={ask}
            >
                <span className="account-models-label" aria-hidden={asking}>
                    Read the {words.terms.models} again
                </span>
                <span className="account-models-label" aria-hidden={!asking}>
                    <span className="account-models-mark" aria-hidden="true" />
                    Asking…
                </span>
            </button>
        </li>
    );
}

/** What Settings says of one account's models: whose they are, and how many it offers. */
export function accountModelsLine(
    account: string | null,
    count: number,
    terms: Pick<Words["terms"], "model" | "models">,
): string {
    return `${account ?? MAIN_ACCOUNT_LABEL}: ${count} ${count === 1 ? terms.model : terms.models}`;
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

function AgentRow({
    setup,
    naming,
    installing,
    onInstall,
    onChange,
}: SetupProps & {
    setup: AgentSetup;
    /**
     * The agent's naming and side question models, once sessions can run on it, and Claude
     * Code's accounts.
     */
    naming: ReactNode;
}) {
    const report = useStore((state) => state.report);
    // Asked before anything is installed: the command is shown and has to be agreed to.
    const [asking, setAsking] = useState(false);
    // An installer's output comes as a hook's does, under no repository and the agent's id.
    const printedFor = hookKey("", setup.id);
    const printed = useStore((state) => state.hookLines[printedFor] ?? null);

    const install = () => {
        setAsking(false);
        onInstall();
    };
    const configure = (models: string[] | null) =>
        api.agentConfigure(setup.id, models).then(onChange).catch(report);
    const chooseDefault = (model: string) =>
        void api.agentDefaultModel(setup.id, model).then(onChange).catch(report);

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
                <OwnModels setup={setup} onChange={onChange} onDefault={chooseDefault} />
            )}
            {setup.configured && setup.model_source === "openrouter" && (
                <Models
                    setup={setup}
                    onChange={(models) => void configure(models)}
                    onDefault={chooseDefault}
                />
            )}
            {naming}
        </div>
    );
}

/** How many models a list may hold and still be shown open at first. */
const OPEN_UP_TO = 8;

/** What a folded list of models says: how many there are, and which is the default. */
export function modelsSummary(
    models: string[],
    defaultModel: string | null,
    terms: Pick<Words["terms"], "model" | "models">,
): string {
    const count = `${models.length} ${models.length === 1 ? terms.model : terms.models}`;
    return defaultModel === null ? count : `${count} · default ${defaultModel}`;
}

/** Whether a list of `count` models is folded until the user opens it. */
export function foldedAtFirst(count: number): boolean {
    return count > OPEN_UP_TO;
}

/**
 * An agent's model chips, folded under a line that says how many there are and which is the
 * default, so that a long list (Cursor offers some fifty) takes one line until it is opened.
 * A short one is open at first. Opened or closed by the user, it stays so while the settings
 * are open; what reads or adds models stays outside it, usable either way.
 */
function ModelFold({
    models,
    defaultModel,
    children,
}: {
    models: string[];
    defaultModel: string | null;
    children: ReactNode;
}) {
    const words = useWords();
    // `null` until the user opens or closes it: until then its length decides.
    const [chosen, setChosen] = useState<boolean | null>(null);
    if (models.length === 0) {
        return null;
    }
    return (
        <details
            className="model-fold"
            open={chosen ?? !foldedAtFirst(models.length)}
            onToggle={(event) => setChosen(event.currentTarget.open)}
        >
            <summary>
                <span className="mcp-group-fold" aria-hidden="true">
                    ›
                </span>
                {modelsSummary(models, defaultModel, words.terms)}
            </summary>
            <ul className="model-chips">{children}</ul>
        </details>
    );
}

/**
 * One of an agent's models. Where Swarmed decides the agent's default, `defaultModel` names it:
 * its chip says so, and any other is a button that makes its model the default, moving it to
 * the front. Pointing at one changes only its colour.
 */
function ModelChip({
    model,
    defaultModel,
    onDefault,
    children,
}: {
    model: string;
    defaultModel: string | null;
    onDefault(model: string): void;
    /** What else the chip holds: the button that takes its model out, say. */
    children?: ReactNode;
}) {
    const words = useWords();
    const isDefault = model === defaultModel;
    const pickable = defaultModel !== null && !isDefault;
    return (
        <li className={isDefault ? "model-chip model-chip-default mono" : "model-chip mono"}>
            {pickable ? (
                <button
                    type="button"
                    className="model-pick"
                    aria-label={`Make ${model} the default ${words.terms.model}`}
                    title={`Make this the default ${words.terms.model}`}
                    onClick={() => onDefault(model)}
                >
                    {model}
                </button>
            ) : (
                <span>{model}</span>
            )}
            {isDefault && <span className="model-default-mark">default</span>}
            {children}
        </li>
    );
}

/**
 * `setup` once its agent was asked for its models again: read anew, as it also says which of them
 * is the default.
 */
async function askedAgain(setup: AgentSetup): Promise<AgentSetup> {
    await api.modelsRefresh(setup.id, null);
    const setups = await api.agentSetups();
    return setups.find((one) => one.id === setup.id) ?? setup;
}

/**
 * The models of an agent that knows them itself: read from the agent, not typed in. Asked
 * for by itself the first time, and again whenever the user wants the list brought up to date.
 * Where Swarmed decides its default, any of them can be made the default.
 */
export function OwnModels({
    setup,
    onChange,
    onDefault,
}: {
    setup: AgentSetup;
    onChange(setup: AgentSetup): void;
    onDefault(model: string): void;
}) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const [asking, setAsking] = useState(false);
    const ask = () => {
        setAsking(true);
        askedAgain(setup)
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
            <ModelFold models={setup.models} defaultModel={setup.default_model}>
                {setup.models.map((model) => (
                    <ModelChip
                        key={model}
                        model={model}
                        defaultModel={setup.default_model}
                        onDefault={onDefault}
                    />
                ))}
            </ModelFold>
            <button type="button" className="button" disabled={asking} onClick={ask}>
                {asking ? "Asking…" : `Read the ${words.terms.models} again`}
            </button>
        </div>
    );
}

/**
 * What stands above the models an agent told Swarmed about: which one a session left on the
 * default model runs on, the agent's own or the one chosen here.
 */
export function ownModelsLine(setup: AgentSetup, asking: boolean): string {
    if (setup.models.length === 0) {
        return asking
            ? `Asking ${setup.name} which models it offers…`
            : `${setup.name} has not said which models it offers. Its own default is used.`;
    }
    const offered = `Models ${setup.name} offers on your account.`;
    return setup.default_model === null
        ? `${offered} Its own default is used unless you pick one:`
        : `${offered} ${choosingDefault}`;
}

/** How the default is chosen, for an agent whose default Swarmed decides. */
const choosingDefault =
    "Sessions left on the default model run on the one marked default; click another to change it:";

/** What stands above the models picked for an agent from OpenRouter's list. */
export function pickedModelsLine(setup: AgentSetup): string {
    const offered = "Models offered when a session runs on it.";
    return setup.default_model === null
        ? `${offered} Its own default is used unless you pick one:`
        : `${offered} ${choosingDefault}`;
}

/**
 * The models an agent's menu offers: taken out one by one, added from OpenRouter's own list,
 * and, where Swarmed decides the default, any of them made the default.
 */
function Models({
    setup,
    onChange,
    onDefault,
}: {
    setup: AgentSetup;
    onChange(models: string[]): void;
    onDefault(model: string): void;
}) {
    const { models } = setup;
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
            <p className="settings-hint">{pickedModelsLine(setup)}</p>
            <ModelFold models={models} defaultModel={setup.default_model}>
                {models.map((model) => (
                    <ModelChip
                        key={model}
                        model={model}
                        defaultModel={setup.default_model}
                        onDefault={onDefault}
                    >
                        <button
                            type="button"
                            className="model-remove"
                            aria-label={`Stop offering ${model}`}
                            title={`Stop offering this ${words.terms.model}`}
                            onClick={() => onChange(models.filter((other) => other !== model))}
                        >
                            ×
                        </button>
                    </ModelChip>
                ))}
            </ModelFold>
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
