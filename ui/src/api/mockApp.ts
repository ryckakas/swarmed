import { type Look, lookText } from "../look";
import type { Api, AppClock, AppDraft, AppHost, AppLook, AppOffer, PhoneApp } from "./client";

// The sample inside the phone app, where the address of a window elsewhere asks for that. The app is
// one that brings photos, which this browser's own window for files gives, and no views. It calls its
// host "Studio". It shows its own screen where the page asks for that, which only `pressBack()` tells
// here. What the page hands it of unsent text it keeps in its memory, which goes with the page:
// `keptDrafts()` in the console shows it.
//
// - `?remote&app`: the listing is there at once.
// - `?remote&app=slow`: the app's first word takes a second, before which nothing is drawn, and the
//   listing a few more, to look at the screens without it. With `&link=offline` the link is gone
//   before the listing came.
// - `?remote&app&look`: the app kept a look of its host, dark and in plum with large text, in which
//   the screens stand until the host says its own. With `app=slow` that takes as long as the listing.
// - `?remote&app&drafts`: the app kept unsent text of a page before (`unsent`).
// - `?remote&app&clock=12` or `=24`: the phone is set to write its times so. Without it the app says
//   nothing of that, as an older one, and the times are written as the browser's language does.
//
// The phone's Back is `pressBack()` in the console. It says how many layers were open, and closes the
// one on top; with none the app itself would close. The app's own screen lies over them all.

const HOST: AppHost = { name: "Studio", colour: "blue" };

/** A look that nobody takes for the sample's own. */
const KEPT: Look = {
    theme: "dark",
    palette: "plum",
    style: "plain",
    layout: "senior",
    text_scale: 120,
    custom_layout: null,
    stylesheet: ".phone { letter-spacing: 0.02em; }",
};

/**
 * What a page before this one had not sent, in the form it writes that in (`keptDrafts.ts`): a
 * message and its photos, one that was sent and may have arrived, New's words and two comments.
 */
function unsent(): AppDraft[] {
    const press = { command: "session_send", key: "5a".repeat(16), run: "sample", at: Date.now() };
    const texts = {
        "1/message/3": { text: "Could you also look at the rounding, as in", photos: 2 },
        "1/message/6": {
            text: "And what is a comonad, then?",
            sent: [{ press, before: 0, shown: true, inBox: true }],
        },
        "1/new-task/storefront": { text: "Show the price without tax\nto business customers" },
        "1/comments/1": {
            comments: [
                {
                    path: "src/auth/login.ts",
                    line: 12,
                    side: "new",
                    code: "    const session = await readSession(request);",
                    text: "Is this still needed?",
                },
                {
                    path: "src/auth/safe-next.ts",
                    line: 3,
                    side: "new",
                    text: "Say why it is safe.",
                    unquoted: true,
                },
            ],
        },
    };
    return Object.entries(texts).map(([place, text]) => ({ place, text: JSON.stringify(text) }));
}

/** What the phone can be set to, by the word in the address. */
const CLOCKS: ReadonlyMap<string | null, AppClock> = new Map([
    ["12", 12],
    ["24", 24],
]);

/** What the app brings whatever the address asks for. */
const BRINGS: ReadonlySet<AppOffer> = new Set<AppOffer>(["own-screen", "photos", "drafts"]);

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
    private readonly unsent: Map<string, string>;

    /**
     * One that keeps looks has the one it `kept`, or `null`; one that keeps none has nothing. The
     * `drafts` are those a page before this one handed it, and `hours` what the phone is set to.
     */
    constructor(
        saidIn = 0,
        private kept?: AppLook | null,
        drafts: readonly AppDraft[] = [],
        private readonly hours: AppClock | null = null,
    ) {
        this.unsent = new Map(drafts.map(({ place, text }) => [place, text]));
        this.greeted = saidIn === 0;
        if (!this.greeted) {
            setTimeout(() => this.sayFirst(), saidIn);
        }
    }

    offers = (offer: AppOffer) => {
        const brings = offer === "look" ? this.kept !== undefined : BRINGS.has(offer);
        return this.greeted && brings;
    };

    said = () => this.greeted;

    host = () => (this.greeted ? HOST : null);

    clock = () => (this.greeted ? this.hours : null);

    look = () => (this.greeted ? (this.kept ?? null) : null);

    keepLook = (look: AppLook) => {
        if (this.offers("look")) {
            this.kept = look;
        }
    };

    drafts = () => (this.greeted ? this.keptDrafts() : []);

    takeDrafts = () => undefined;

    keepDraft = (place: string, text: string | null) => {
        if (text === null) {
            this.unsent.delete(place);
        } else {
            this.unsent.set(place, text);
        }
    };

    /** Nothing waits here for what the page says before a press. */
    onPress = () => () => undefined;

    keptDrafts = (): AppDraft[] => Array.from(this.unsent, ([place, text]) => ({ place, text }));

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
    const words = new URLSearchParams(search);
    const asked = words.get("app");
    if (asked === null || api.remote === undefined) {
        return api;
    }
    const slow = asked === "slow";
    const kept = words.has("look") ? { text: lookText(KEPT), background: null } : undefined;
    const drafts = words.has("drafts") ? unsent() : [];
    const app = new MockApp(slow ? FIRST_WORD : 0, kept, drafts, CLOCKS.get(words.get("clock")));
    Object.assign(globalThis, { pressBack: app.pressBack, keptDrafts: app.keptDrafts });
    const inApp = { ...api, remote: { ...api.remote, app } };
    if (!slow) {
        return inApp;
    }
    const answers = new Promise((done) => setTimeout(done, LISTED));
    const late =
        <Read>(read: () => Promise<Read>) =>
        () =>
            answers.then(read);
    return {
        ...inApp,
        overview: late(api.overview),
        settings: late(api.settings),
        customLayout: late(api.customLayout),
        stylesheet: late(api.stylesheet),
    };
}
