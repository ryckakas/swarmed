// Accounts as New task, Settings and the usage figures show and take them (`accounts.rs`).
// Pure, so it can be tested.

import type { Account, AccountChoice, AccountUsage, UsageOfAccount } from "./api/types";
import { CLAUDE } from "./claude";

/** Stands, in a menu of accounts, for the main account: the agent's own sign-in. */
export const MAIN_ACCOUNT = "";

/** What the main account is called where accounts are listed. */
export const MAIN_ACCOUNT_LABEL = "Main account";

/** What marks the repository's default in a menu of accounts. */
const DEFAULT_MARK = " (default)";

/** A repository's default account as it was read: whose it is, and its name (`null`: main). */
export interface DefaultRead {
    project: string;
    name: string | null;
}

/** The names of the accounts of `agent`, in the order they came (by name, from the core). */
export function accountNames(accounts: Account[], agent: string): string[] {
    return accounts.filter((account) => account.agent === agent).map((account) => account.name);
}

/**
 * Whether New task offers a choice of account for a task whose first session runs on `agent`:
 * only for Claude Code, the one agent with accounts, and only once there is one.
 */
export function accountOffered(accounts: Account[], agent: string): boolean {
    return agent === CLAUDE && accountNames(accounts, agent).length > 0;
}

/**
 * What the new-task menu of accounts stands at: what was picked for this repository, as long as
 * it is still there, else its default; `MAIN_ACCOUNT` when there is neither.
 */
export function accountShown(
    names: string[],
    usual: string | null,
    picked: string | undefined,
): string {
    if (picked === MAIN_ACCOUNT || (picked !== undefined && names.includes(picked))) {
        return picked;
    }
    return usual !== null && names.includes(usual) ? usual : MAIN_ACCOUNT;
}

/**
 * What a new task is created with for what was picked. Nothing picked, or a name that is gone,
 * is the repository's default, which the core settles as the task is made: a task sent before
 * the accounts were read still runs on it.
 */
export function accountChoice(names: string[], picked: string | undefined): AccountChoice {
    if (picked === MAIN_ACCOUNT) {
        return "main";
    }
    return picked !== undefined && names.includes(picked) ? { named: picked } : "default";
}

/**
 * The entries of a menu of accounts: the main account, then each by name, the repository's
 * default said to be so. With no default, the main account is it.
 */
export function accountOptions(names: string[], usual: string | null): [string, string][] {
    const marked = (value: string, label: string): [string, string] => [
        value,
        value === (usual !== null && names.includes(usual) ? usual : MAIN_ACCOUNT)
            ? `${label}${DEFAULT_MARK}`
            : label,
    ];
    return [marked(MAIN_ACCOUNT, MAIN_ACCOUNT_LABEL), ...names.map((name) => marked(name, name))];
}

/**
 * How wide a menu of accounts draws the one chosen, whichever it is and whichever is the
 * default: the longest label it can have, the default's mark included, in `ch`. The menu then
 * keeps its width while the default is read and once it is, and as the choice changes.
 */
export function accountRoom(names: string[]): string {
    const longest = Math.max(MAIN_ACCOUNT_LABEL.length, ...names.map((name) => name.length));
    return `${longest + DEFAULT_MARK.length}ch`;
}

/**
 * The default account to show for `project`, from what was read last: its name, or `null` for
 * the main account. `undefined` while it is not known: nothing read yet, what was read is
 * another repository's, or it names an account no longer among `names`. A menu shows a
 * placeholder in its room then, never another repository's default.
 */
export function defaultFor(
    read: DefaultRead | null,
    project: string,
    names: string[],
): string | null | undefined {
    if (read === null || read.project !== project) {
        return undefined;
    }
    return read.name === null || names.includes(read.name) ? read.name : undefined;
}

/**
 * The key one account's figures are kept under: the agent's id alone for its main account, as
 * before there were accounts, else `agent/name` (no account's name holds a `/`).
 */
export function usageKey(agent: string, account: string | null): string {
    return account === null ? agent : `${agent}/${account}`;
}

/** Each account's figures, by `usageKey`. */
export function usagesByKey(entries: UsageOfAccount[]): Record<string, AccountUsage> {
    return Object.fromEntries(
        entries.map((entry) => [usageKey(entry.agent, entry.account), entry.usage]),
    );
}

/**
 * The figures last heard for one account of `agent`'s; `null` while they are unread or it has
 * no reader. Whether it has one is the agent's to say (`useUsageShown`), not the figures'.
 */
export function usageOf(
    usages: Record<string, AccountUsage> | null,
    agent: string,
    account: string | null,
): AccountUsage | null {
    const key = usageKey(agent, account);
    return usages && Object.hasOwn(usages, key) ? (usages[key] ?? null) : null;
}

/**
 * A line said before an account's usage figures and its limit notice: which account they are
 * of, when it is not the main one. Empty for the main one, which says nothing new.
 */
export function accountSaid(account: string | null): string {
    return account === null ? "" : `Account ${account}: `;
}

/**
 * The account a new task sent with `choice` runs on, by name (`null`: the main account), for
 * the models it offers: the one named, the main account, or for the repository's default
 * `usual` (`defaultFor`) that one, the main account's while it is not known.
 */
export function accountRunOn(
    choice: AccountChoice,
    usual: string | null | undefined,
): string | null {
    if (choice === "main") {
        return null;
    }
    return choice === "default" ? (usual ?? null) : choice.named;
}

/**
 * What a new task is created with for the account picked, when its first session runs on
 * `agent`: the pick where the menu is offered, else the repository's default, which a pick made
 * for another agent before the menu went away does not override.
 */
export function accountSent(
    accounts: Account[],
    agent: string,
    picked: string | undefined,
): AccountChoice {
    return accountOffered(accounts, agent)
        ? accountChoice(accountNames(accounts, agent), picked)
        : "default";
}
