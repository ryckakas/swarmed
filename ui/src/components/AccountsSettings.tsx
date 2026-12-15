import { type FormEvent, useEffect, useState } from "react";
import { type DefaultRead, defaultFor, MAIN_ACCOUNT, MAIN_ACCOUNT_LABEL } from "../accounts";
import { api } from "../api";
import type { Account } from "../api/types";
import { problemOf } from "../branchPrefix";
import { repositoriesOf } from "../chats";
import { CLAUDE } from "../claude";
import { useStore } from "../store";
import { Picker } from "./Picker";
import { Skeleton } from "./Skeleton";

/**
 * Claude Code's accounts, under Claude Code in Settings → Agents (`accounts.rs`): each with its
 * directory and the command that signs it in, a way to add one and to remove one, and the one
 * each repository's new tasks run on. Nothing of a sign-in passes through Swarmed: the user signs
 * each account in, in a terminal. Read once when the settings open, and again after each change
 * here; a removal refused while something runs on the account says why under its row.
 */
export function AccountsSettings() {
    // `null` until read, so that their room is held meanwhile.
    const [accounts, setAccounts] = useState<Account[] | null>(null);
    const read = () => api.accounts().then(setAccounts).catch(useStore.getState().report);
    // biome-ignore lint/correctness/useExhaustiveDependencies: read once, when the settings open
    useEffect(() => {
        void read();
    }, []);
    const names = (accounts ?? [])
        .filter((account) => account.agent === CLAUDE)
        .map((account) => account.name);
    return (
        <section className="accounts" aria-label="Claude Code accounts">
            <p className="settings-label">Accounts</p>
            <p className="settings-hint">
                Sign-ins of Claude Code's besides its own, such as a work subscription beside a
                personal one, chosen per repository below or per task in New task. Each keeps its
                settings, skills, plugins, conversations and login in its own directory. A new
                account's directory starts empty, and Swarmed writes nothing into it: sign it in
                once in a terminal with its command, then <code>/login</code> there.
            </p>
            <AccountList accounts={accounts} onChange={read} />
            <AddAccount onAdded={read} />
            {names.length > 0 && <RepositoryDefault names={names} />}
        </section>
    );
}

/** The accounts, each with its row; skeleton rows while they are read. */
function AccountList(props: { accounts: Account[] | null; onChange(): void }) {
    const { accounts, onChange } = props;
    if (accounts === null) {
        return (
            <div className="account-row" aria-busy={true}>
                <p className="unseen">Reading the accounts…</p>
                <div className="account-about" aria-hidden="true">
                    <Skeleton width="10ch" />
                    <Skeleton width="28ch" />
                    <Skeleton width="44ch" />
                </div>
            </div>
        );
    }
    if (accounts.length === 0) {
        return (
            <p className="settings-hint">
                None yet: every session runs on Claude Code's own sign-in, the main account.
            </p>
        );
    }
    return accounts.map((account) => (
        <AccountRow key={account.name} account={account} onRemoved={onChange} />
    ));
}

function AccountRow({ account, onRemoved }: { account: Account; onRemoved(): void }) {
    // Why it could not be removed, in the core's words: what still runs on it.
    const [refused, setRefused] = useState<string | null>(null);
    const remove = () => {
        setRefused(null);
        api.accountRemove(account.name)
            .then(onRemoved)
            .catch((error: unknown) => setRefused(problemOf(error)));
    };
    return (
        <div className="account-row">
            <div className="account-about">
                <p className="settings-label mono">{account.name}</p>
                <p className="settings-hint mono">{account.dir}</p>
                <p className="settings-hint">
                    Sign in with <code className="account-sign-in">{account.sign_in}</code>, then{" "}
                    <code>/login</code>.
                </p>
                {refused && (
                    <p className="account-problem" role="alert">
                        {refused}
                    </p>
                )}
            </div>
            <button
                type="button"
                className="button"
                aria-label={`Remove the account ${account.name}`}
                onClick={remove}
            >
                Remove
            </button>
        </div>
    );
}

/** A name and a directory for a new account; what the core refuses is said under them. */
function AddAccount({ onAdded }: { onAdded(): void }) {
    const [name, setName] = useState("");
    const [dir, setDir] = useState("");
    const [refused, setRefused] = useState<string | null>(null);
    const add = (event: FormEvent) => {
        event.preventDefault();
        setRefused(null);
        api.accountAdd(name.trim(), CLAUDE, dir.trim())
            .then(() => {
                setName("");
                setDir("");
                onAdded();
            })
            .catch((error: unknown) => setRefused(problemOf(error)));
    };
    return (
        <form className="account-add" onSubmit={add}>
            <div className="key-row">
                <input
                    className="key-input account-name-input"
                    aria-label="New account's name"
                    placeholder="Name, such as work"
                    autoComplete="off"
                    spellCheck={false}
                    value={name}
                    onChange={(event) => setName(event.target.value)}
                />
                <input
                    className="key-input mono"
                    aria-label="New account's directory"
                    placeholder="Its directory, in full, such as /Users/you/.claude-work"
                    autoComplete="off"
                    spellCheck={false}
                    value={dir}
                    onChange={(event) => setDir(event.target.value)}
                />
                <button
                    type="submit"
                    className="button"
                    disabled={name.trim() === "" || dir.trim() === ""}
                >
                    Add account
                </button>
            </div>
            {refused && (
                <p className="account-problem" role="alert">
                    {refused}
                </p>
            )}
        </form>
    );
}

/**
 * The account a repository's new tasks run on unless another is chosen for them: a repository
 * picked, then its account. Until the one picked has its own read (`defaultFor`), a bar holds
 * the menu's room, which is the same whatever it shows: another repository's default is never
 * shown under this one's name.
 */
function RepositoryDefault({ names }: { names: string[] }) {
    const projects = useStore((state) => state.projects);
    const report = useStore((state) => state.report);
    const repositories = repositoriesOf(projects);
    const [picked, setPicked] = useState<string | null>(null);
    // The one picked while it is there, else the first: a repository removed meanwhile is gone.
    const project = repositories.some((one) => one.name === picked)
        ? picked
        : (repositories[0]?.name ?? null);
    const [usual, setUsual] = useState<DefaultRead | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: `names` changes when one is removed, which may clear a default
    useEffect(() => {
        if (project === null) {
            return;
        }
        let current = true;
        api.accountDefault(project)
            .then((name) => current && setUsual({ project, name }))
            .catch(report);
        return () => {
            current = false;
        };
    }, [project, names.join("\n")]);
    if (project === null) {
        return null;
    }
    const choose = (value: string) => {
        const name = value === MAIN_ACCOUNT ? null : value;
        api.accountSetDefault(project, name)
            .then(() => setUsual({ project, name }))
            .catch(report);
    };
    const label = `Default account of ${project}`;
    // Only this repository's default, read for it: another's is never shown under its name.
    const shown = defaultFor(usual, project, names);
    return (
        <div className="settings-row account-default">
            <div>
                <p className="settings-label">Repository default</p>
                <p className="settings-hint">
                    What a new task of the repository runs on unless another is chosen for it. Tasks
                    already made keep theirs.
                </p>
            </div>
            <div className="guide-writer">
                <Picker
                    label="Repository whose default account is shown"
                    value={project}
                    onChange={setPicked}
                    options={repositories.map((one): [string, string] => [one.name, one.name])}
                />
                {shown === undefined ? (
                    <span className="account-default-reading" aria-busy={true}>
                        <span className="unseen">Reading the default account of {project}…</span>
                        <Skeleton className="account-skeleton-picker" />
                    </span>
                ) : (
                    <Picker
                        label={label}
                        value={shown ?? MAIN_ACCOUNT}
                        onChange={choose}
                        className="account-default-picker"
                        options={[
                            [MAIN_ACCOUNT, MAIN_ACCOUNT_LABEL],
                            ...names.map((name): [string, string] => [name, name]),
                        ]}
                    />
                )}
            </div>
        </div>
    );
}
