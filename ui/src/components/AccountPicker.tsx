import { useEffect, useState } from "react";
import {
    accountNames,
    accountOffered,
    accountOptions,
    accountRoom,
    accountShown,
    type DefaultRead,
    defaultFor,
} from "../accounts";
import { api } from "../api";
import type { Account } from "../api/types";
import { useStore } from "../store";
import { useLinkBack } from "../useLinkBack";
import { Picker, PickerFace } from "./Picker";
import { Skeleton } from "./Skeleton";

/** Claude Code's accounts, and the default a repository's new tasks run on, as last read. */
export interface Accounts {
    /** Every account; `null` until read. */
    list: Account[] | null;
    /** The repository default read last, with whose it is. */
    read: DefaultRead | null;
}

/**
 * The menu of accounts a new task of `project` runs on, on the repository's default until
 * another is picked (`accounts.ts`). Only for Claude Code, the one agent with accounts, and only
 * once there is one: everyone else is on the main account, and sees nothing of it. It draws the
 * account in one width whatever it is (`accountRoom`); while `project`'s default is read, a
 * placeholder holds that room, so no other repository's default shows and nothing moves.
 */
export function AccountPicker(props: {
    accounts: Accounts;
    project: string;
    agent: string;
    picked: string | undefined;
    onChange(value: string): void;
}) {
    const list = props.accounts.list ?? [];
    if (!accountOffered(list, props.agent)) {
        return null;
    }
    const names = accountNames(list, props.agent);
    const room = accountRoom(names);
    const usual = defaultFor(props.accounts.read, props.project, names);
    if (usual === undefined) {
        return (
            <span className="picker picker-faced" aria-busy={true}>
                <span className="unseen">Reading the repository's default account…</span>
                <PickerFace
                    icon={<AccountPaths />}
                    prefix="Account"
                    shown={<Skeleton width={room} />}
                    width={room}
                />
            </span>
        );
    }
    return (
        <Picker
            label="Account"
            value={accountShown(names, usual, props.picked)}
            onChange={props.onChange}
            options={accountOptions(names, usual)}
            prefix="Account"
            icon={<AccountPaths />}
            width={room}
        />
    );
}

/** An account: a person's head and shoulders. */
function AccountPaths() {
    return (
        <>
            <circle cx="8" cy="5.5" r="2.5" />
            <path d="M3 14c0-2.8 2.2-4.5 5-4.5s5 1.7 5 4.5" />
        </>
    );
}

/**
 * Claude Code's accounts, read once and again when the settings close, where they are added
 * and removed, and once a lost link is back; and `project`'s default, read again when it changes
 * too. What was read last stays while they are read again, with whose default it is
 * (`defaultFor` tells it apart); a task sent meanwhile on the default still runs on it, which the
 * core settles.
 */
export function useAccounts(project: string | undefined): Accounts {
    const [list, setList] = useState<Account[] | null>(null);
    const [read, setRead] = useState<DefaultRead | null>(null);
    const settingsOpen = useStore((state) => state.settingsOpen);
    const linkBack = useLinkBack();
    // biome-ignore lint/correctness/useExhaustiveDependencies: settingsOpen and linkBack exist to trigger a re-read
    useEffect(() => {
        let current = true;
        api.accounts()
            .then((accounts) => current && setList(accounts))
            // Without them the menu is left out, and the core still runs the task on the
            // repository's default.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [settingsOpen, linkBack]);
    // biome-ignore lint/correctness/useExhaustiveDependencies: settingsOpen and linkBack exist to trigger a re-read
    useEffect(() => {
        if (project === undefined) {
            return;
        }
        let current = true;
        api.accountDefault(project)
            .then((name) => current && setRead({ project, name }))
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [project, settingsOpen, linkBack]);
    return { list, read };
}
