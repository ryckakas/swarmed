import type { Api } from "./client";
import type {
    PairedDevice,
    PhoneConnection,
    PhonePairingEvent,
    PhonePairingStart,
    PhoneRelay,
    PhoneStatus,
    Settings,
} from "./types";

// The phone app in the sample, which shows nothing of it unless `?phone=` in the address asks for
// one of these (`PHONE_SAMPLES`). The words are the core's (`phone_words.rs`), as is what is told
// when (`phone_settings.rs`): no relay is only connecting for ten seconds, and one that refuses is
// said at once. The stages come faster than somebody scans a code.

/**
 * What `?phone=` can ask for: how this Mac's way in stands, and how a pairing started from Settings
 * then goes. With all but `off` the phone app is on; a phone is paired already with all but `asks`
 * and `expired`.
 *
 * - `off`: turned off, and shown since a phone is paired. Turned on, it is as `paired` is.
 * - `connecting`: no relay has answered yet, and none does.
 * - `norelay`: none has answered for a while.
 * - `refused`: the relay refuses this version of Swarmed.
 * - `asks`: a phone uses the code and asks to be paired; Pair adds it to the devices.
 * - `expired`: the code's time runs out after `CODE_ENDS`.
 * - `paired`: two phones beside the browsers, one connected directly and one through a relay. The
 *   code waits for its five minutes.
 * - `versions`: phones with apps of every age beside the browsers: the two that have to be updated in
 *   time, one of which is connected, the two that cannot connect, one that is as new as this Mac's
 *   Swarmed, and one that has not connected yet. All else is as with `paired`.
 * - `notices`: notices on a locked phone are on, and four phones are paired: one that gets them, one
 *   whose notices stopped, one whose notices stopped as this Mac's key for them cannot be used, and
 *   one that never turned them on. All else is as with `paired`.
 * - `own`: the user names relays of their own, as many as a phone takes and some with a long address.
 *   This Mac is still at a default one, and at the first of theirs after `MOVES_AFTER`. A pairing
 *   that is open then ends as it does when the list is changed, so that this can be seen too.
 * - `unusable`: the user names relays, and none can be used. No pairing can be started.
 */
export const PHONE_SAMPLES = [
    "off",
    "connecting",
    "norelay",
    "refused",
    "asks",
    "expired",
    "paired",
    "versions",
    "notices",
    "own",
    "unusable",
] as const;

export type PhoneSample = (typeof PHONE_SAMPLES)[number];

/** What the address asks the sample to show of the phone app: `null` for nothing, as by default. */
export function phoneAsked(search: string): PhoneSample | null {
    const asked = new URLSearchParams(search).get("phone");
    return PHONE_SAMPLES.find((sample) => sample === asked) ?? null;
}

/** What is different in the sample's settings for it: what is off is left out. */
export function phoneSettings(search: string): Pick<Settings, "remote_phone" | "remote_push"> {
    const asked = phoneAsked(search);
    if (asked === null || asked === "off") {
        return {};
    }
    return asked === "notices" ? { remote_phone: true, remote_push: true } : { remote_phone: true };
}

/** The phones that are paired from the start, `seconds` being now, with ids from 3 on. */
export function samplePhones(asked: PhoneSample | null, seconds: number): PairedDevice[] {
    if (asked === null || asked === "asks" || asked === "expired") {
        return [];
    }
    const phone: PairedDevice = {
        id: 3,
        name: "Pixel 9",
        kind: "phone_app",
        paired_at: seconds - 2 * 86_400,
        last_seen_at: seconds - 3 * 3600,
    };
    if (asked === "versions") {
        return phonesOfEveryAge(phone, seconds);
    }
    if (asked === "notices") {
        return phonesWithNotices(phone, seconds);
    }
    if (asked !== "paired") {
        return [phone];
    }
    return [
        { ...phone, connected: "direct" },
        { ...phone, id: 4, name: "Galaxy S26", last_seen_at: seconds, connected: "relay" },
    ];
}

/** Phones like `phone` with an app of each age, `seconds` being now. */
function phonesOfEveryAge(phone: PairedDevice, seconds: number): PairedDevice[] {
    const now = { last_seen_at: seconds, connected: "direct" } as const;
    return [
        { ...phone, ...now, app: { version: "0.4.41" } },
        {
            ...phone,
            ...now,
            id: 4,
            name: "Galaxy S26",
            connected: "relay",
            app: { version: "0.4.29", mark: "app_behind" },
        },
        {
            ...phone,
            id: 5,
            name: "Fairphone 6",
            app: { version: "0.3.8", mark: "app_too_old" },
        },
        { ...phone, id: 6, name: "Pixel Fold", app: { version: "0.5.2", mark: "host_behind" } },
        { ...phone, id: 7, name: "Xperia 1", app: { version: "0.7.0", mark: "host_too_old" } },
        { ...phone, id: 8, name: "Tablet", last_seen_at: null },
    ];
}

/**
 * Phones like `phone` with each way that their notices can stand, `seconds` being now. On a Mac a key
 * that cannot be used stops the notices of all of them; here one alone has it, to show them all.
 */
function phonesWithNotices(phone: PairedDevice, seconds: number): PairedDevice[] {
    const app = { version: "0.4.41" };
    return [
        { ...phone, app, push: "on" },
        { ...phone, app, id: 4, name: "Galaxy S26", push: "lost" },
        { ...phone, app, id: 6, name: "Pixel Fold", push: "unusable_key" },
        {
            ...phone,
            app,
            id: 5,
            name: "Fairphone 6",
            last_seen_at: seconds,
            connected: "direct",
        },
    ];
}

const RELAY = "https://euc1-1.relay.n0.iroh.link./";

/** The default relays, as the core has them (`phone_relays.rs`). */
const DEFAULT_RELAYS = [
    "https://use1-1.relay.n0.iroh.link./",
    "https://usw1-1.relay.n0.iroh.link./",
    RELAY,
    "https://aps1-1.relay.n0.iroh.link./",
];

/** The first of the user's own relays, which this Mac moves to under `own`. */
export const OWN_RELAY = "https://relay.example.com/";

/** The user's own: as many as a phone takes, and one of them about as long as it takes. */
const OWN_RELAYS = [
    OWN_RELAY,
    "https://relay-2.example.com/",
    `https://${"a-relay-with-a-long-name-of-its-own.".repeat(5)}example/`,
    "https://eu.relay.example.org/",
    "https://us.relay.example.org/",
    "https://ap.relay.example.org/",
    "https://relay.example.net:8443/behind/a/path/",
    "https://192.0.2.17/",
];

/** The file the settings are in. */
const SETTINGS_FILE = "/Users/you/Library/Application Support/swarmed/settings.toml";

/** How long under `own` until a relay of the user's own has answered, in milliseconds. */
export const MOVES_AFTER = 15_000;

/** For how long no relay is nothing to speak of, in milliseconds, as in the core. */
export const PATIENCE = 10_000;

/** How long the sample takes to connect to a relay, in milliseconds. */
export const RELAY_AFTER = 1500;

/** How long its phone takes to scan the code. */
export const SCANNED_AFTER = 4000;

/** How long after that its number comes. */
export const NUMBER_AFTER = 2000;

/** How long the code of `expired` can be used. */
export const CODE_ENDS = 10_000;

/** How long the code can be used, and the question answered, in milliseconds. */
const FIVE_MINUTES = 5 * 60_000;

/** The number the sample's phone shows. */
export const SAMPLE_NUMBER = "0482";

const SAMPLE_PHONE = "Pixel 9 Pro";

/** The sample's code: as long as one that names four relays, and made up to be seen as such. */
export const SAMPLE_PHONE_CODE = `SWARMED1-${"SAMPLECODE".repeat(42)}`;

/** The sample QR code's width in modules: a version 11 code's, as a code of this length takes. */
const QR_WIDTH = 61;

const NO_RELAY_YET =
    "No relay has answered yet, so no phone can connect: this Mac may be offline, its network may block relays, or their addresses may be wrong. It is tried again by itself.";

/** Why no relay may have answered, when nothing is known of it. */
const NOTHING_HEARD =
    "this Mac may be offline, its network may block relays, or their addresses may be wrong";

const SCANNED = "A phone has scanned the code. A number to compare appears here in a moment.";

/** Why there is no relay to go to under `unusable`. */
const NO_USABLE_RELAY =
    "none of the addresses in remote_relays can be used, and the default relays do not stand in for them";

/** What is said at each stage that says the same whatever came before. */
const SAID = {
    connecting: "Connecting to a relay. The code appears here once a relay answers.",
    waits: "The code is for your own phone alone: show it to nobody. A phone that is paired with this Mac already only takes over its relays by the code. Nothing is asked here then.",
    asks: "Anyone can choose that name, so go by the number alone. It has to be on your own phone right now. If your phone shows another number, or none, refuse: then somebody else has used the code.",
    paired: "The phone is paired. If you lose it, revoke it under Paired phones at once.",
    refused: "No phone was paired: you said no, so the phone was refused. The code is used up.",
    expired: "No phone was paired: no phone used the code in time.",
    unanswered: "No phone was paired: a phone scanned the code, and nobody said yes in time.",
    relays_changed:
        "No phone was paired: the list of relays was changed, and the code names the old ones. Start again for a new code.",
    stopped: "The pairing was ended before a new phone was paired. The code pairs nobody any more.",
};

/** A moment as the core writes it: "Sat 26 Dec 14:05". */
function clock(seconds: number): string {
    const at = new Date(seconds * 1000);
    const part = (options: Intl.DateTimeFormatOptions) => at.toLocaleString("en-GB", options);
    const day = `${part({ weekday: "short" })} ${part({ day: "2-digit" })} ${part({ month: "short" })}`;
    return `${day} ${part({ hour: "2-digit", minute: "2-digit" })}`;
}

/** Why no phone can connect while the way in stands like this; `null` if one can, or may soon. */
function noWayIn(stands: PhoneConnection): string | null {
    if (typeof stands === "string" || "relay" in stands) {
        return null;
    }
    if ("no_relay" in stands) {
        const { since, why } = stands.no_relay;
        return `No relay has answered since ${clock(since)}, so no phone can connect: ${why}. It is tried again by itself.`;
    }
    if ("relay_refuses" in stands) {
        const { since, relay } = stands.relay_refuses;
        return `The relay ${relay} has refused this version of Swarmed since ${clock(since)}, so no phone can connect: update Swarmed. It is tried again by itself.`;
    }
    return "host_key" in stands
        ? `No phone can connect: ${stands.host_key}.`
        : `No phone can connect: ${stands.could_not_open}. It is tried again every few seconds.`;
}

/** What the sample's phone app needs of the rest of it. */
interface Host {
    settings(): Settings;
    devices(): PairedDevice[];
    /** Puts a phone that calls itself `name` on the list of devices. */
    pair(name: string): void;
    /** Tells that how the way in stands changed, as the core does on `remote_access`. */
    changed(): void;
}

type Stage = PhonePairingEvent extends infer Event
    ? Event extends PhonePairingEvent
        ? Omit<Event, "id">
        : never
    : never;

/** The sample's way in for phones and its pairings, one at a time, as `asked` says they go. */
export class MockPhone {
    /** Since when the relay is away, or refuses. */
    private readonly since: number;
    private readonly listeners = new Set<(event: PhonePairingEvent) => void>();
    private pairings = 0;
    /** The relay this Mac is at. */
    private relay = RELAY;
    /** The pairing that is open, and what is still to come of it. */
    private open: {
        id: number;
        stage: Stage["stage"];
        next: ReturnType<typeof setTimeout>[];
    } | null = null;

    constructor(
        private readonly asked: PhoneSample | null,
        private readonly host: Host,
        now: number,
    ) {
        this.since = Math.floor(now / 1000) - 25 * 60;
        if (asked === "own") {
            setTimeout(() => this.moves(), MOVES_AFTER);
        }
    }

    /**
     * A relay of the user's own has answered. A Mac ends an open pairing before that, as soon as it
     * sees that the list was changed: the sample has no such moment, and shows it here.
     */
    private moves() {
        this.relay = OWN_RELAY;
        if (this.open !== null) {
            this.over(SAID.relays_changed);
        } else {
            this.host.changed();
        }
    }

    /** Whether the phone app is on, which counts only with remote access. */
    private on(): boolean {
        const { remote_access, remote_phone } = this.host.settings();
        return remote_access && remote_phone === true;
    }

    private hasPhone(): boolean {
        return this.host.devices().some((device) => device.kind === "phone_app");
    }

    /** How the way in stands: it is open only while a phone is paired, or being paired. */
    private connection(): PhoneConnection {
        if (!(this.on() && (this.hasPhone() || this.open !== null))) {
            return "off";
        }
        return this.reached();
    }

    /** How it stands while it is open. */
    private reached(): PhoneConnection {
        const { since } = this;
        switch (this.asked) {
            case "connecting":
                return "connecting";
            case "norelay":
                return { no_relay: { since, why: NOTHING_HEARD } };
            case "refused":
                return { relay_refuses: { since, relay: this.relay } };
            case "unusable":
                return { could_not_open: NO_USABLE_RELAY };
            default:
                return { relay: { relay: this.relay } };
        }
    }

    /** The relays phones look for this Mac at, with the one it is at. */
    private relays(stands: PhoneConnection): PhoneRelay[] {
        const at = typeof stands === "object" && "relay" in stands ? stands.relay.relay : null;
        const own = this.asked === "unusable" ? [] : OWN_RELAYS;
        const relays = this.named() ? own : DEFAULT_RELAYS;
        return relays.map((address) => ({ address, in_use: address === at }));
    }

    private named(): boolean {
        return this.asked === "own" || this.asked === "unusable";
    }

    status(): PhoneStatus {
        const shown = this.host.settings().remote_phone === true || this.hasPhone();
        const connection = this.connection();
        return {
            shown,
            connection,
            said: this.said(),
            relays: this.relays(connection),
            relays_named: this.named(),
            settings_file: SETTINGS_FILE,
        };
    }

    private said(): string {
        if (!this.host.settings().remote_access) {
            return "Remote access is off, so no phone can reach this Mac.";
        }
        if (!this.on()) {
            return "The phone app is off, so no phone can reach this Mac.";
        }
        if (this.asked === "unusable") {
            return "No phone can connect: none of the addresses in remote_relays can be used, and the default relays do not stand in for them.";
        }
        const stands = this.connection();
        if (stands === "off") {
            return "The phone app is on. Its way in is closed until a phone is paired or a pairing code waits.";
        }
        if (typeof stands === "object" && "relay" in stands) {
            const { relay } = stands.relay;
            return this.relays(stands).some(({ in_use }) => in_use)
                ? `Phones reach this Mac from any network, by the relay ${relay}`
                : `This Mac is still at the relay ${relay}, which is not in the list. It goes over once a relay in the list answers. Until then, keep Swarmed running and the phone app on, or your phones may not find this Mac.`;
        }
        const opening = "The way in for the phone app is being opened: it connects to a relay.";
        return noWayIn(stands) ?? opening;
    }

    /**
     * `devices` as they are now: no phone is connected while the phone app is off, and nothing is
     * said of notices while no phone gets any.
     */
    seen(devices: PairedDevice[]): PairedDevice[] {
        const on = this.on();
        const notices = on && this.host.settings().remote_push === true;
        return devices.map(({ connected, push, ...device }) => ({
            ...device,
            ...(on && connected !== undefined && { connected }),
            ...(notices && push !== undefined && { push }),
        }));
    }

    /** Starts a pairing, ending one still open. It is told of at once, so before the reply. */
    async start(qr: (width: number) => string[]): Promise<PhonePairingStart> {
        if (this.asked === "unusable") {
            throw `no phone can be paired: none of the addresses in remote_relays can be used, and the code would lead nowhere. Correct them in ${SETTINGS_FILE}, or take the list out to use the default relays`;
        }
        this.end(null);
        this.pairings += 1;
        const id = this.pairings;
        this.open = { id, stage: "connecting", next: [] };
        this.host.changed();
        this.goesOn();
        await new Promise((done) => setTimeout(done, 100));
        return { id, code: SAMPLE_PHONE_CODE, qr: qr(QR_WIDTH) };
    }

    /** What comes of a pairing once it was started. */
    private goesOn() {
        const stands = this.reached();
        const why = noWayIn(stands);
        if (typeof stands === "object" && "relay_refuses" in stands && why !== null) {
            this.tell({ stage: "no_way_in", said: why });
            return;
        }
        this.tell({ stage: "connecting", said: SAID.connecting });
        if (typeof stands === "object" && "relay" in stands) {
            this.later(RELAY_AFTER, () => this.waits());
        } else {
            const told: Stage = { stage: "no_way_in", said: why ?? NO_RELAY_YET };
            this.later(PATIENCE, () => this.tell(told));
        }
    }

    private waits() {
        const lasts = this.asked === "expired" ? CODE_ENDS : FIVE_MINUTES;
        this.tell({ stage: "waits", until: inSeconds(lasts), said: SAID.waits });
        if (this.asked === "asks") {
            this.later(SCANNED_AFTER, () => this.scanned());
        } else {
            this.later(lasts, () => this.over(SAID.expired));
        }
    }

    private scanned() {
        const phone = { name: SAMPLE_PHONE, until: inSeconds(FIVE_MINUTES) };
        this.tell({ stage: "scanned", ...phone, said: SCANNED });
        const asks: Stage = { stage: "asks", ...phone, number: SAMPLE_NUMBER, said: SAID.asks };
        this.later(NUMBER_AFTER, () => this.tell(asks));
        this.later(FIVE_MINUTES, () => this.over(SAID.unanswered));
    }

    /** The user's answer, which takes a moment to be taken. */
    async answer(id: number, yes: boolean): Promise<string | null> {
        await new Promise((done) => setTimeout(done, 300));
        if (this.open?.id !== id) {
            return "Your answer did not count: this pairing is not open here any more.";
        }
        if (!yes) {
            this.over(SAID.refused);
            return null;
        }
        if (this.open.stage !== "asks") {
            return "Your yes did not count: no phone shows a number to compare yet.";
        }
        this.host.pair(SAMPLE_PHONE);
        this.tell({ stage: "paired", name: SAMPLE_PHONE, said: SAID.paired });
        this.ended();
        return null;
    }

    /** Ends pairing `id`, or whichever is open; nothing for another. */
    end(id: number | null) {
        if (this.open !== null && (id === null || this.open.id === id)) {
            this.over(SAID.stopped);
        }
    }

    hear(listener: (event: PhonePairingEvent) => void): () => void {
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }

    private over(said: string) {
        this.tell({ stage: "over", said });
        this.ended();
    }

    private ended() {
        for (const timer of this.open?.next ?? []) {
            clearTimeout(timer);
        }
        this.open = null;
        this.host.changed();
    }

    private later(after: number, then: () => void) {
        this.open?.next.push(setTimeout(then, after));
    }

    private tell(stage: Stage) {
        if (this.open === null) {
            return;
        }
        this.open.stage = stage.stage;
        const event = { id: this.open.id, ...stage } as PhonePairingEvent;
        for (const listener of this.listeners) {
            listener(event);
        }
    }
}

/** The moment `after` milliseconds from now, in seconds since 1970. */
function inSeconds(after: number): number {
    return Math.floor((Date.now() + after) / 1000);
}

/** The phone app's commands on the sample, whose QR codes `qr` draws. */
export function phoneApi(
    phone: MockPhone,
    qr: (width: number) => string[],
): Pick<
    Api,
    | "phoneStatus"
    | "phonePairingStart"
    | "phonePairingAnswer"
    | "phonePairingEnd"
    | "onPhonePairing"
> {
    return {
        phoneStatus: async () => phone.status(),
        phonePairingStart: () => phone.start(qr),
        phonePairingAnswer: (id, yes) => phone.answer(id, yes),
        phonePairingEnd: async (id) => phone.end(id),
        onPhonePairing: async (listener) => phone.hear(listener),
    };
}
