import { type FormEvent, useEffect, useState } from "react";
import { api } from "../api";
import type { ApiKeyInfo } from "../api/types";
import { repositoriesOf } from "../chats";
import { iconForKey } from "../providerIcons";
import { useStore } from "../store";
import { Picker } from "./Picker";
import { ProviderMark } from "./ProviderMark";
import { Skeleton } from "./Skeleton";

/**
 * Keys for the providers that agents other than Claude Code talk to, and each repository's own
 * secrets. Write-only by design: a value is never read back, only replaced or removed.
 */
export function ApiKeys() {
    const report = useStore((state) => state.report);
    const [keys, setKeys] = useState<ApiKeyInfo[]>([]);
    const read = () => api.apiKeys().then(setKeys).catch(report);
    // biome-ignore lint/correctness/useExhaustiveDependencies: read once, when the settings open
    useEffect(() => {
        void read();
    }, []);

    return (
        <>
            <section className="settings-group" aria-label="API keys">
                <h3>API keys</h3>
                <p className="settings-hint">
                    Kept in the macOS Keychain and given to agents other than Claude Code when a
                    session starts. Claude Code keeps using your Claude login. A stored key cannot
                    be shown again, only replaced or removed.
                </p>
                {keys.map((key) => (
                    <KeyRow key={key.name} info={key} onChange={read} />
                ))}
            </section>
            <RepositorySecrets />
        </>
    );
}

function KeyRow({ info, onChange }: { info: ApiKeyInfo; onChange(): void }) {
    const report = useStore((state) => state.report);
    const [value, setValue] = useState("");
    const save = (event: FormEvent) => {
        event.preventDefault();
        api.setApiKey(info.name, value)
            .then(() => setValue(""))
            .then(onChange)
            .catch(report);
    };
    const remove = () => api.deleteApiKey(info.name).then(onChange).catch(report);
    return (
        <form className="key-row" onSubmit={save}>
            <div className="key-name">
                <p className="settings-label agent-name">
                    <ProviderMark icon={iconForKey(info.name)} />
                    {info.provider}
                </p>
                <p className="settings-hint">{info.stored ? "A key is stored" : "No key"}</p>
            </div>
            <input
                type="password"
                className="key-input"
                aria-label={`${info.provider} API key`}
                placeholder={info.stored ? "Paste a new key to replace it" : "Paste the key"}
                autoComplete="off"
                spellCheck={false}
                value={value}
                onChange={(event) => setValue(event.target.value)}
            />
            <button type="submit" className="button" disabled={value.trim() === ""}>
                Save
            </button>
            <button type="button" className="button" disabled={!info.stored} onClick={remove}>
                Remove
            </button>
        </form>
    );
}

/**
 * The secrets of one repository at a time, by name: what an agent asked for and the user typed
 * into its card, or what was set with `swarmed key set NAME --project REPO`. Each reaches every
 * agent of the repository's tasks as a variable of its name, from the agent's next start. Read
 * again whenever they change (`secretsChanged`): here, or by a secret kept in a card.
 */
function RepositorySecrets() {
    const projects = useStore((state) => state.projects);
    const repositories = repositoriesOf(projects);
    const [picked, setPicked] = useState<string | null>(null);
    // The one picked while it is there, else the first: a repository removed meanwhile is gone.
    const project = repositories.some((one) => one.name === picked)
        ? picked
        : (repositories[0]?.name ?? null);
    // The names last read, with whose they are: another repository's are not shown while its
    // own are read, and a list read again stays on screen until the new one comes.
    const [listed, setListed] = useState<{ project: string; names: string[] } | null>(null);
    const names = listed !== null && listed.project === project ? listed.names : null;
    const changed = useStore((state) => state.secretsChanged);
    const noteChanged = useStore((state) => state.noteSecretsChanged);

    // biome-ignore lint/correctness/useExhaustiveDependencies: `changed` asks for them again
    useEffect(() => {
        if (project === null) {
            return;
        }
        let current = true;
        api.projectSecrets(project)
            .then((read) => current && setListed({ project, names: read }))
            .catch(useStore.getState().report);
        return () => {
            current = false;
        };
    }, [project, changed]);

    return (
        <section className="settings-group" aria-label="Repository secrets">
            <h3>Repository secrets</h3>
            <p className="settings-hint">
                Kept in the macOS Keychain and given to every agent of a repository's tasks, as a
                variable of its name, when the agent starts. Every command an agent runs there can
                read them. A stored value cannot be shown again, only replaced or removed.
            </p>
            {project === null ? (
                <p className="settings-hint">Add a repository to keep secrets for it.</p>
            ) : (
                <>
                    <div className="settings-row">
                        <p className="settings-label">Repository</p>
                        <Picker
                            label="Whose secrets are shown"
                            value={project}
                            onChange={setPicked}
                            options={repositories.map((one): [string, string] => [
                                one.name,
                                one.name,
                            ])}
                        />
                    </div>
                    <SecretList project={project} names={names} onChange={noteChanged} />
                </>
            )}
        </section>
    );
}

function SecretList(props: { project: string; names: string[] | null; onChange(): void }) {
    const { project, names, onChange } = props;
    if (names === null) {
        return (
            <div className="key-row" aria-busy={true}>
                <p className="unseen">Reading the secrets…</p>
                <span className="key-name secret-name" aria-hidden="true">
                    <Skeleton width="16ch" />
                </span>
                <Skeleton className="secret-skeleton-field" />
            </div>
        );
    }
    if (names.length === 0) {
        return (
            <p className="settings-hint">
                None yet. An agent asks for one by name when it needs it, and you type its value
                into the card it shows; or set one yourself with{" "}
                <code>swarmed key set NAME --project {project}</code>.
            </p>
        );
    }
    return names.map((name) => (
        <SecretRow key={name} project={project} name={name} onChange={onChange} />
    ));
}

function SecretRow(props: { project: string; name: string; onChange(): void }) {
    const { project, name, onChange } = props;
    const report = useStore((state) => state.report);
    // The value typed to replace it lives in this row alone, and is cleared once saved.
    const [value, setValue] = useState("");
    const save = (event: FormEvent) => {
        event.preventDefault();
        api.setProjectSecret(project, name, value)
            .then(() => setValue(""))
            .then(onChange)
            .catch(report);
    };
    const remove = () => api.deleteProjectSecret(project, name).then(onChange).catch(report);
    return (
        <form className="key-row" onSubmit={save}>
            <p className="key-name secret-name settings-label mono">{name}</p>
            <input
                type="password"
                className="key-input"
                aria-label={`New value of ${name}`}
                placeholder="Paste a new value to replace it"
                autoComplete="off"
                spellCheck={false}
                value={value}
                onChange={(event) => setValue(event.target.value)}
            />
            <button type="submit" className="button" disabled={value.trim() === ""}>
                Replace
            </button>
            <button type="button" className="button" onClick={remove}>
                Remove
            </button>
        </form>
    );
}
