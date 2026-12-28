import type { Api, AppHost, AppOffer, PhoneApp } from "./client";

// The sample inside the phone app, where the address of a window elsewhere asks for that. The app is
// one that brings nothing beyond the link to its host, which it calls "Studio": no photos, no views.
// It does show its own screen where the page asks for that, which only `pressBack()` tells here.
//
// - `?remote&app`: the listing is there at once.
// - `?remote&app=slow`: the app's first word takes a second, before which nothing is drawn, and the
//   listing a few more, to look at the screens without it. With `&link=offline` the link is gone
//   before the listing came.
//
// The phone's Back is `pressBack()` in the console. It says how many layers were open, and closes the
// one on top; with none the app itself would close. The app's own screen lies over them all.

const HOST: AppHost = { name: "Studio", colour: "blue" };

/** How long after the page was opened a slow app says its first word, and its host lists anything. */
const FIRST_WORD = 1000;
const LISTED = 6000;

/** The app around the sample's page, which says its first word after `saidIn` milliseconds. */
export class MockApp implements PhoneApp {
    private greeted: boolean;
    private open = 0;
    /** Whether its own screen would be over the page. */
    private own = false;
    private readonly saidTo = new Set<() => void>();
    private readonly backs = new Set<() => void>();

    constructor(saidIn = 0) {
        this.greeted = saidIn === 0;
        if (!this.greeted) {
            setTimeout(() => this.sayFirst(), saidIn);
        }
    }

    offers = (offer: AppOffer) => offer === "own-screen" && this.greeted;

    said = () => this.greeted;

    host = () => (this.greeted ? HOST : null);

    onSaid = (listener: () => void) => {
        this.saidTo.add(listener);
        return () => this.saidTo.delete(listener);
    };

    layers = (open: number) => {
        this.open = open;
    };

    onBack = (listener: () => void) => {
        this.backs.add(listener);
        return () => this.backs.delete(listener);
    };

    showOwnScreen = () => {
        this.own = true;
    };

    /** The phone's Back, which the app keeps to itself while no layer is open. */
    pressBack = (): string => {
        const { open, own } = this;
        if (own) {
            this.own = false;
            return "The app's own screen was over the page: it closes.";
        }
        if (open === 0) {
            return "Nothing is open: the app closes.";
        }
        for (const listener of this.backs) {
            listener();
        }
        return `${open} open: the one on top was asked to close.`;
    };

    private sayFirst() {
        this.greeted = true;
        for (const listener of this.saidTo) {
            listener();
        }
    }
}

/** `api` inside the phone app where the address `search` asks for that, else as it is. */
export function inMockApp(api: Api, search: string): Api {
    const asked = new URLSearchParams(search).get("app");
    if (asked === null || api.remote === undefined) {
        return api;
    }
    const slow = asked === "slow";
    const app = new MockApp(slow ? FIRST_WORD : 0);
    Object.assign(globalThis, { pressBack: app.pressBack });
    const listed = new Promise((done) => setTimeout(done, slow ? LISTED : 0));
    return {
        ...api,
        overview: slow ? () => listed.then(() => api.overview()) : api.overview,
        remote: { ...api.remote, app },
    };
}
