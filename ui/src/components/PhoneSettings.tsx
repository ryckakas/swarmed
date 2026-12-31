import { useState } from "react";
import { api } from "../api";
import type { PhoneRelay, Settings } from "../api/types";
import { type Awake, awakeOf } from "../awake";
import {
    PHONE_LABELS,
    phonePairLocked,
    phoneSwitchLocked,
    reachLines,
    relaysSaid,
    withPhonesLocked,
} from "../remoteAccess";
import { placeLabel } from "../settingsMenu";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { AWAKE_LABEL, LID_CLOSED } from "./AwakeSettings";
import { PhonePairingDialog } from "./PhonePairingDialog";
import { ChangesRow, Row } from "./SettingsRow";
import { Switch } from "./Switch";

// The phone app's rows, in a part of Remote access of their own. It is not released: `RemoteSettings`
// has that part only once it is on or a phone is paired. What they say of the network is what SECURITY.md says under
// "The phone app (not released)": a change there is made here too.

/**
 * The switch for the phone app (`remote_phone`), with all it opens listed beside it. It counts only
 * while remote access is on, and is turned on only then, but off at any time.
 */
export function PhoneSwitch({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const locked = phoneSwitchLocked(settings);
    return (
        <ChangesRow
            label={PHONE_LABELS.app}
            said="Lets Swarmed's own app on your phone reach this Mac from any network, without Tailscale, once paired with a code from here and while remote access is on."
            changes={[
                "While a phone is paired or being paired, and for two minutes after a pairing has ended, this Mac connects out to the relays listed below: n0's four public ones, unless you name others. n0 make iroh, which this is built on. A relay cannot read what it passes on, but sees IP addresses, and when and how much is sent. Where the network allows it, the phone and this Mac also connect directly.",
                "After you change that list, this Mac opens a second, short connection to the new relays, with a key made for that alone, to see whether one of them answers. Only then are your phones told of them.",
                "Meanwhile it listens on two UDP ports, one for IPv4 and one for IPv6, on every network interface, the local network's among them. Only a phone you paired gets in.",
                "A paired phone reads and searches every conversation, sends messages, starts tasks, answers what agents ask and changes how much they may do without asking.",
                "It never gets a shell itself, but can have an agent run commands on this Mac, as you: treat a paired phone as you would this Mac's unlocked screen.",
                "Turning it off cuts every phone off and revokes none: they stay paired.",
            ]}
            after="Agents cannot turn it on, change its relays, nor pair or revoke a phone."
        >
            <Switch
                label={PHONE_LABELS.app}
                checked={settings.remote_phone === true}
                disabled={locked !== null}
                title={locked ?? undefined}
                onChange={(remote_phone) => void change(api, { remote_phone })}
            />
        </ChangesRow>
    );
}

/**
 * How phones reach this Mac now, or since when none can and why, in the app's words. Said here
 * alone: no notice and no icon tells of it. Under it the relays they look for it at, with a mark at
 * the one it is at. The words and the mark come and go by themselves, so the room of both is kept.
 */
export function PhoneReach() {
    const phone = useStore((state) => state.phone);
    const lines = useMostSoFar(phone === null ? 0 : reachLines(phone));
    return (
        <Row
            label={PHONE_LABELS.reach}
            hint="By a relay on the internet, where every connection begins, and directly from then on where the network allows it."
        >
            <div className="phone-reach">
                <p
                    className="settings-hint phone-reach-said"
                    style={{ minHeight: `${lines}lh` }}
                    role="status"
                    aria-busy={phone?.connection === "connecting"}
                >
                    {phone?.said}
                </p>
                {phone !== null && phone.relays.length > 0 && <Relays relays={phone.relays} />}
                {phone !== null && <p className="settings-hint">{relaysSaid(phone)}</p>}
            </div>
        </Row>
    );
}

/** The largest `count` since this was first drawn: room once taken is not given back by itself. */
function useMostSoFar(count: number): number {
    const [most, setMost] = useState(count);
    if (count > most) {
        setMost(count);
    }
    return Math.max(count, most);
}

/** The relays in the user's order. The mark's room is there at each, so that no address moves. */
function Relays({ relays }: { relays: PhoneRelay[] }) {
    return (
        <ul className="phone-relays">
            {relays.map(({ address, in_use }) => (
                <li key={address} className="phone-relay">
                    <span className="phone-relay-mark" data-in-use={in_use}>
                        In use
                    </span>
                    <span className="mono phone-relay-address">{address}</span>
                </li>
            ))}
        </ul>
    );
}

/** Pairing the phone app, in a dialog of its own (`PhonePairingDialog.tsx`). */
export function PhonePairRow({ settings }: { settings: Settings }) {
    const [open, setOpen] = useState(false);
    const locked = phonePairLocked(settings);
    return (
        <>
            <Row
                label={PHONE_LABELS.pair}
                hint="A one-time code, good for five minutes. Once the app has scanned it, you compare a number here with the one on your phone, and say whether to pair it."
            >
                <button
                    type="button"
                    className="button"
                    disabled={locked !== null}
                    title={locked ?? undefined}
                    onClick={() => setOpen(true)}
                >
                    {PHONE_LABELS.pair}
                </button>
            </Row>
            {open && <PhonePairingDialog onClose={() => setOpen(false)} />}
        </>
    );
}

/**
 * The switch for telling a phone that sessions wait while its app is closed or locked
 * (`remote_push`), with what goes to Google for that. Turned on only where it counts, but off at any
 * time (`withPhonesLocked`).
 */
export function NoticesSwitch({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const locked = withPhonesLocked(settings, "remote_push");
    return (
        <ChangesRow
            label={PHONE_LABELS.push}
            said="Tells a paired phone that sessions wait for you, also while the app is closed or locked: one that needs you, stopped with an error, or finished. Each phone turns it on in the app too."
            changes={[
                "Notices go to Google's push service, fcm.googleapis.com, and nowhere else.",
                "Google cannot read them. It learns that the phone has the app, this Mac's IP address, a key that stands for this Mac, when a notice is sent, and whether it is urgent.",
                "A notice names the session, its repository and its task. An agent may have chosen such a name. Nothing else that an agent said is in it, nor which tool it asks about. A session without a name of its own is called by the beginning of your first message.",
                "The phone may show those names while it is locked, as its own settings say.",
                "What is quiet, off, muted or snoozed here is not sent, and nothing goes to a phone that has the app open and unlocked.",
                "While you use this Mac, they wait.",
                "While this Mac sleeps, nothing is sent.",
            ]}
            after="Agents cannot turn it on."
        >
            <Switch
                label={PHONE_LABELS.push}
                checked={settings.remote_push === true}
                disabled={locked !== null}
                title={locked ?? undefined}
                onChange={(remote_push) => void change(api, { remote_push })}
            />
        </ChangesRow>
    );
}

/** When the Mac is awake whatever the switch below is, by what is chosen under Sessions. */
const AWAKE_MEANWHILE: Record<Exclude<Awake, "off">, string> = {
    working: "While there is work, and for an hour after,",
    running: "For as long as Swarmed runs",
};

/**
 * The switch that has notices go to the phone also while the user is at this Mac
 * (`remote_push_always`). It counts only with the notices themselves, but is there and can be set
 * without them too, so that nothing moves as they are turned on.
 */
export function NoticesAlwaysSwitch({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    return (
        <Row
            label={PHONE_LABELS.pushAlways}
            hint="Off, a notice waits until this Mac is locked or untouched for two minutes, as long as Swarmed is open here. On, each goes about five seconds after something changed. Agents cannot turn it on."
        >
            <Switch
                label={PHONE_LABELS.pushAlways}
                checked={settings.remote_push_always === true}
                onChange={(remote_push_always) => void change(api, { remote_push_always })}
            />
        </Row>
    );
}

/**
 * The switch that keeps this Mac awake for the phone app (`remote_keep_awake`). Like the phone app's
 * own it is turned on only where it counts, but off at any time (`withPhonesLocked`). While the Mac
 * is kept awake anyway, for as long as Swarmed runs or while there is work (`awake.ts`), it says
 * so: that holds on battery too, and whatever this one is.
 */
export function KeepAwakeSwitch({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const general = placeLabel({ tab: "sessions", part: "general" }, words);
    const awake = awakeOf(settings);
    const anyway =
        awake === "off"
            ? ""
            : ` ${AWAKE_MEANWHILE[awake]} it stays awake whatever this is, on battery too: see ${AWAKE_LABEL} under ${general}.`;
    const locked = withPhonesLocked(settings, "remote_keep_awake");
    return (
        <ChangesRow
            label={PHONE_LABELS.awake}
            said="No phone reaches a Mac that sleeps, and its agents stop. This keeps it from going to sleep by itself while remote access and the phone app are on, a phone is paired and the Mac is on its power adapter."
            changes={[
                "The Mac stays on day and night then, and uses power. Its display still goes to sleep.",
                "On battery it sleeps as ever.",
                LID_CLOSED,
                "It ends when Swarmed quits, and your energy settings stay as they are.",
            ]}
            after={`Agents cannot turn it on.${anyway}`}
        >
            <Switch
                label={PHONE_LABELS.awake}
                checked={settings.remote_keep_awake === true}
                disabled={locked !== null}
                title={locked ?? undefined}
                onChange={(remote_keep_awake) => void change(api, { remote_keep_awake })}
            />
        </ChangesRow>
    );
}
