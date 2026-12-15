// The sample agent's sessions going on on another account when a usage limit stops them, as the
// core does it (`switching.rs`): with the setting on, once the refused turn has ended, a fork on
// the first account in name order, the main one among them, that is not the session's own and
// was not heard refusing with its reset still to come, sent the continuation's message; or,
// with none free, a line that says so. The first session's continuation goes once the fork's
// first turn ended well. A message to the session first takes the switch off. Unlike the core,
// the sample's fork takes no parent's place: its sessions that are switched work for nobody.

/** How the main account is written where accounts are put in order: the core's word. */
export const MAIN_ACCOUNT_NAME = "main";

/** The sessions marked to go on on another account, and the refusals heard of each account. */
export class MockSwitching {
    /** When the latest refusal heard of each account resets, by its name. */
    private readonly refused = new Map<string, number>();
    private readonly marked = new Set<number>();
    /** The session each fork carries the work of, until the fork's first turn has ended. */
    private readonly carried = new Map<number, number>();

    /**
     * Takes in a refusal session `id` heard on `account` (`null` for the main one), which resets
     * at `reset`, in seconds since 1970; marks the session to switch if `on`.
     */
    heard(id: number, account: string | null, reset: number, on: boolean) {
        const name = account ?? MAIN_ACCOUNT_NAME;
        this.refused.set(name, Math.max(reset, this.refused.get(name) ?? 0));
        if (on) {
            this.marked.add(id);
        }
    }

    /** Notes that fork `fork` carries on session `source`'s work, until its first turn ends. */
    carriedOn(fork: number, source: number) {
        this.carried.set(fork, source);
    }

    /** The session whose work fork `fork` carries on, if this ended its first turn; once. */
    firstTurnOver(fork: number): number | undefined {
        const source = this.carried.get(fork);
        this.carried.delete(fork);
        return source;
    }

    /** Takes session `id`'s mark off, and says whether it had one. */
    take(id: number): boolean {
        return this.marked.delete(id);
    }

    /**
     * The first account a session on `own` (`null` for the main one) may go on on at `now`, of
     * `accounts` and the main one, by name, the main one as [`MAIN_ACCOUNT_NAME`]; `null` when
     * none is free.
     */
    freeAccount(own: string | null, accounts: string[], now: number): string | null {
        const names = [...accounts, MAIN_ACCOUNT_NAME].sort();
        const free = (name: string) =>
            name !== (own ?? MAIN_ACCOUNT_NAME) && (this.refused.get(name) ?? 0) <= now;
        return names.find(free) ?? null;
    }
}

/** The title of the session `title`'s work goes on in on `account`, as the core gives it. */
export function switchTitle(title: string, own: string | null, account: string): string {
    const suffix = ` (on ${own ?? MAIN_ACCOUNT_NAME})`;
    const base = title.endsWith(suffix) ? title.slice(0, -suffix.length) : title;
    return base === "" ? `On ${account}` : `${base} (on ${account})`;
}
