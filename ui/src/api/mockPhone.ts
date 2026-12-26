import type { Api } from "./client";
import type {
    PairedDevice,
    PhoneConnection,
    PhonePairingEvent,
    PhonePairingStart,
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
 */
export const PHONE_SAMPLES = [
    "off",
    "connecting",
    "norelay",
    "refused",
    "asks",
    "expired",
    "paired",
] as const;

export type PhoneSample = (typeof PHONE_SAMPLES)[number];

/** What the address asks the sample to show of the phone app: `null` for nothing, as by default. */
export function phoneAsked(search: string): PhoneSample | null {
    const asked = new URLSearchParams(search).get("phone");
    return PHONE_SAMPLES.find((sample) => sample === asked) ?? null;
}

/** What is different in the sample's settings for it: the phone app is left out while it is off. */
export function phoneSettings(search: string): Pick<Settings, "remote_phone"> {
    const asked = phoneAsked(search);
    return asked === null || asked === "off" ? {} : { remote_phone: true };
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
    if (asked !== "paired") {
        return [phone];
    }
    return [
        { ...phone, connected: "direct" },
        { ...phone, id: 4, name: "Galaxy S26", last_seen_at: seconds, connected: "relay" },
    ];
}

const RELAY = "https://euc1-1.relay.n0.iroh.link./";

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
    "No relay has answered yet, so no phone can connect: this Mac may be offline, or its network may block relays. It is tried again by itself.";

const SCANNED = "A phone has scanned the code. A number to compare appears here in a moment.";

/** What is said at each stage that says the same whatever came before. */
const SAID = {
    connecting: "Connecting to a relay. The code appears here once a relay answers.",
    waits: "The code is for your own phone alone: show it to nobody. A phone that is paired with this Mac already only takes over its relays by the code. Nothing is asked here then.",
    asks: "Anyone can choose that name, so go by the number alone. It has to be on your own phone right now. If your phone shows another number, or none, refuse: then somebody else has used the code.",
    paired: "The phone is paired. If you lose it, revoke it under Paired devices at once.",
    refused: "No phone was paired: you said no, so the phone was refused. The code is used up.",
    expired: "No phone was paired: no phone used the code in time.",
    unanswered: "No phone was paired: a phone scanned the code, and nobody said yes in time.",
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
            case "norelay": {
                const why = "no relay has answered: this machine may be offline";
                return { no_relay: { since, why } };
            }
            case "refused":
                return { relay_refuses: { since, relay: RELAY } };
            default:
                return { relay: { relay: RELAY } };
        }
    }

    status(): PhoneStatus {
        const shown = this.host.settings().remote_phone === true || this.hasPhone();
        return { shown, connection: this.connection(), said: this.said() };
    }

    private said(): string {
        if (!this.host.settings().remote_access) {
            return "Remote access is off, so no phone can reach this Mac.";
        }
        if (!this.on()) {
            return "The phone app is off, so no phone can reach this Mac.";
        }
        const stands = this.connection();
        if (stands === "off") {
            return "The phone app is on. Its way in is closed until a phone is paired or a pairing code waits.";
        }
        if (typeof stands === "object" && "relay" in stands) {
            return `Phones reach this Mac from any network, by the relay ${stands.relay.relay}`;
        }
        const opening = "The way in for the phone app is being opened: it connects to a relay.";
        return noWayIn(stands) ?? opening;
    }

    /** `devices` as they are now: no phone is connected while the phone app is off. */
    seen(devices: PairedDevice[]): PairedDevice[] {
        return this.on() ? devices : devices.map(({ connected: _, ...device }) => device);
    }

    /** Starts a pairing, ending one still open. It is told of at once, so before the reply. */
    async start(qr: (width: number) => string[]): Promise<PhonePairingStart> {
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
