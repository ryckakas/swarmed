import { useSyncExternalStore } from "react";
import { eachLinkUp } from "../tries";
import { failedStyles } from "./failedStyles";

// Code of the window that is fetched only once it is needed, which may fail. Either the link to the
// Mac was lost: then it is fetched again as soon as the link is back, or when the user says so
// (`ReloadOffer`). Or Swarmed was updated under an open page, and the file is no longer served: then
// only loading the page again helps, as it does in a browser that takes code that failed once for
// failed as long as the page is open.

/** How far some code loaded on demand is. */
export interface Loading<T> {
    /** The code once it is loaded, which it then stays. */
    code: T | null;
    /** Whether it could not be loaded, which it stays until it is. */
    missing: boolean;
    trying: boolean;
}

/** One piece of code, loaded once for all who show it. */
export class OnDemand<T> {
    private now: Loading<T> = { code: null, missing: false, trying: false };
    private under: Promise<void> | null = null;
    private readonly shown = new Set<() => void>();
    private unfollow: () => void = () => undefined;

    constructor(private readonly load: () => Promise<T>) {}

    /** How far it is; the same object until that changes. */
    readonly read = (): Loading<T> => this.now;

    /** Loads it, unless it is loaded or that is under way. Resolves once that is over, well or not. */
    readonly tryNow = (): Promise<void> => {
        if (this.now.code === null) {
            this.under ??= this.tried();
        }
        return this.under ?? Promise.resolve();
    };

    /**
     * Calls `changed` whenever `read` answers otherwise, until what it returns is called. While
     * anyone follows it, it is tried again by itself each time the link to the Mac comes up.
     */
    readonly follow = (changed: () => void): (() => void) => {
        if (this.shown.size === 0) {
            this.unfollow = eachLinkUp(() => {
                if (this.now.missing) {
                    void this.tryNow();
                }
            });
        }
        this.shown.add(changed);
        return () => {
            this.shown.delete(changed);
            if (this.shown.size === 0) {
                this.unfollow();
            }
        };
    };

    private async tried(): Promise<void> {
        this.say({ ...this.now, trying: true });
        let upMeanwhile = false;
        const stop = eachLinkUp(() => {
            upMeanwhile = true;
        });
        const code = await this.fetched();
        stop();
        this.under = null;
        this.say({ code, missing: code === null, trying: false });
        // It was begun over the link that was lost, and tells nothing of the one that came up.
        if (code === null && upMeanwhile) {
            await this.tryNow();
        }
    }

    private async fetched(): Promise<T | null> {
        try {
            await failedStyles.loadAgain();
            return await this.load();
        } catch {
            return null;
        }
    }

    private say(now: Loading<T>) {
        this.now = now;
        for (const changed of this.shown) {
            changed();
        }
    }
}

/** How far `code` is, for a component that shows it, or that it is missing. */
export function useOnDemand<T>(code: OnDemand<T>): Loading<T> {
    return useSyncExternalStore(code.follow, code.read, code.read);
}
