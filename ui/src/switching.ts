import type { Words } from "./wording";

/**
 * A usage limit stopped the session's work, and Swarmed carried it on in session `to` on
 * `account` (`null` for the main one), or found no other account free (`to` is `null`). The
 * session itself is left as it is.
 */
export interface SwitchedItem {
    kind: "switched";
    key: number;
    to: number | null;
    account: string | null;
}

/**
 * The session carries on the work of session `from`, which a usage limit stopped, on
 * `account` (`null` for the main one).
 */
export interface SwitchedFromItem {
    kind: "switched-from";
    key: number;
    from: number;
    account: string | null;
}

/**
 * A switch to another account did not take: session `to`, made for it, ended its first turn in
 * an error that was no usage limit, or the switch failed before that (`to` is `null`). `account`
 * is the one it was to go on on, `main` for the main one, empty where none was chosen.
 */
export interface SwitchFailedItem {
    kind: "switch-failed";
    key: number;
    to: number | null;
    account: string;
}

/** An account as a line names it: by its name, or as the main one. */
function accountNamed(account: string | null): string {
    return account === null ? "the main account" : `account ${account}`;
}

/**
 * What the conversation of a session a usage limit stopped says of going on on another
 * account: where the work went on, or that no other account was free, in which case it waits
 * for its reset if it is to, which its limit's line says.
 */
export function switchedSaid(item: SwitchedItem, words: Words): string {
    if (item.to === null) {
        return `No other account was free to go on on: each one is known to be at a limit, or there is none.`;
    }
    const there = `${words.session} ${item.to}`;
    return `The work went on in ${there}, on ${accountNamed(item.account)}. This ${words.session} is left as it is.`;
}

/**
 * What the conversation of a session a usage limit stopped says when its switch to another
 * account did not take: its work stays here, as it was, going on at its reset if it is to.
 */
export function switchFailedSaid(item: SwitchFailedItem, words: Words): string {
    const account = item.account === "main" ? null : item.account;
    const on = item.account === "" ? "" : `, on ${accountNamed(account)}`;
    const stays = `The work stays in this ${words.session}, as it was.`;
    if (item.to === null) {
        return `Going on with another account failed${on}. ${stays}`;
    }
    return `The work did not go on in ${words.session} ${item.to}${on}: its first turn there ended in an error that was no usage limit, as on an account not signed in. ${stays}`;
}

/** What the conversation of a session that carries on another's work on another account says. */
export function switchedFromSaid(item: SwitchedFromItem, words: Words): string {
    const first = `${words.session} ${item.from}`;
    return `A ${words.usage.toLowerCase()} limit stopped ${first}: its work goes on here, on ${accountNamed(item.account)}.`;
}

/**
 * Where a message Swarmed sent by itself came from: a switch to another account, or the reset
 * of the usage limit that stopped the session.
 */
export function sentBySelf(switched: boolean): string {
    return switched
        ? "Sent by itself to go on here where a usage limit stopped the work"
        : "Sent by itself when the usage limit reset";
}
