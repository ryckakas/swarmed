import type { RemoteLink } from "./api/client";
import type {
    PairedDevice,
    PhoneAppMark,
    PhonePush,
    PhoneStatus,
    RemoteStatus,
    Settings,
} from "./api/types";
import { whenSaid } from "./schedules";

// Remote access as the window shows it: pairing a browser elsewhere with a one-time code, the
// devices paired, where the Mac listens, and what a window elsewhere leaves to the Mac. Pure,
// so it can be tested.

/**
 * What a control that the Mac alone does says in a window elsewhere, under the pointer: never
 * "open Swarmed there", since `swarmed serve` serves with no window to open.
 */
export const ON_THE_MAC_TITLE = "Only on the Mac itself";

/** The letters a pairing code is made of: none that reads as another, such as 0 and O. */
const CODE_LETTERS = /[^23456789ABCDEFGHJKLMNPQRSTUVWXYZ]/g;

/**
 * The pairing code an address carries in its fragment, `#pair=<code>`, which is never sent in a
 * request; `null` when it carries none.
 */
export function pairCodeIn(hash: string): string | null {
    const found = /(?:^#|&)pair=([^&]*)/.exec(hash);
    if (!found?.[1]) {
        return null;
    }
    const code = typedCode(decodeURIComponent(found[1]));
    return code === "" ? null : code;
}

/** A pairing code as typed, as the Mac reads it: capitals, with spaces and dashes left out. */
export function typedCode(typed: string): string {
    return typed.toUpperCase().replace(CODE_LETTERS, "");
}

/**
 * A name to offer for this device, from what the browser says it runs on; the user can give
 * any other.
 */
export function deviceNameGuess(userAgent: string): string {
    const known: [RegExp, string][] = [
        [/iPhone/, "iPhone"],
        [/iPad/, "iPad"],
        [/Android.*Mobile/, "Android phone"],
        [/Android/, "Android tablet"],
        [/Macintosh/, "Mac"],
        [/Windows/, "Windows PC"],
        [/Linux|CrOS/, "Computer"],
    ];
    return known.find(([pattern]) => pattern.test(userAgent))?.[1] ?? "Browser";
}

/** Whole seconds left before `expiresAt`, in seconds since 1970, at `now` in milliseconds. */
export function secondsLeft(expiresAt: number, now: number): number {
    return Math.max(0, Math.ceil(expiresAt - now / 1000));
}

/** Time left as a countdown shows it: "4:59", "0:07". */
export function countdown(seconds: number): string {
    const whole = Math.max(0, Math.floor(seconds));
    return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** The dark modules of a QR code given row by row in `1`s and `0`s, as squares to draw. */
export function qrModules(rows: readonly string[]): { x: number; y: number }[] {
    return rows.flatMap((row, y) =>
        [...row].flatMap((module, x) => (module === "1" ? [{ x, y }] : [])),
    );
}

/** How wide a QR code given row by row is, in modules: its widest row. */
export function qrWidth(rows: readonly string[]): number {
    return rows.reduce((widest, row) => Math.max(widest, row.length), 0);
}

/**
 * What the Remote access section says of where remote access reaches, beside its addresses:
 * why it serves nothing, or why only this Mac can reach it; `null` when other devices can.
 */
export function reachSaid(status: RemoteStatus): string | null {
    if (status.problem !== null) {
        return status.problem;
    }
    if (status.elsewhere) {
        return "Another Swarmed on this Mac keeps house, and serves in this one's place while it runs.";
    }
    if (!status.on) {
        return null;
    }
    switch (status.tailscale) {
        case "found":
            return null;
        case "not_running":
            return "Tailscale is not running, so only this Mac can reach it. Start Tailscale to reach it from your other devices.";
        case "no_command":
            return "Tailscale is not installed, so only this Mac can reach it. Remote access reaches other devices on your tailnet only, never the local network.";
    }
}

/** The last port there is, which has no next for agents' views and apps. */
const LAST_PORT = 65_535;

/**
 * The port agents' views and MCP apps are served at beside remote access's `port`: as the core
 * says it, or by its rule until it has said so for this port: the next one, none after the last.
 */
export function viewsPortOf(status: RemoteStatus | null, port: number): number | null {
    if (status !== null && status.port === port) {
        return status.views_port;
    }
    return port < LAST_PORT ? port + 1 : null;
}

/** Where the switch's list says Swarmed listens: the UI's port, and the next for agents' views. */
export function listensSaid(port: number, viewsPort: number | null): string {
    const views = viewsPort === null ? "" : `, and on port ${viewsPort} for agents' views and apps`;
    return `Swarmed listens on this Mac (127.0.0.1) and on its Tailscale address, on port ${port}${views}: only devices on your tailnet reach it, never the local network.`;
}

/** How a phone app is connected now, in the words `swarmed device list` has for it too. */
const CONNECTED = { direct: "Connected directly", relay: "Connected through a relay" } as const;

/**
 * Which of a phone app and this Swarmed has to be updated, in the words `swarmed device list` has for
 * it too.
 */
const TO_UPDATE: Record<PhoneAppMark, string> = {
    app_too_old: "Too old for this Swarmed, so it cannot connect. Install a newer phone app on it.",
    app_behind:
        "Works now, but will stop working with a later update of Swarmed. Install a newer phone app on it in time.",
    host_too_old: "Newer than this Swarmed, so it cannot connect. Update Swarmed here.",
    host_behind:
        "Works now, but a later phone app will not work with this Swarmed. Update Swarmed here in time.",
};

/**
 * Said after it while the phone is not connected: it may have a newer app by now. One that is too old
 * or too new never gets in, so it only tried to.
 */
function whenLastHeard(mark: PhoneAppMark): string {
    return mark === "app_behind" || mark === "host_behind"
        ? "As of its last connection."
        : "As of its last try to connect.";
}

/** The same in the few words that a phone app's own line has room for. */
const TO_UPDATE_IN_SHORT: Record<PhoneAppMark, string> = {
    app_too_old: "Too old",
    app_behind: "Update in time",
    host_too_old: "Swarmed too old",
    host_behind: "Update Swarmed in time",
};

/** What has to be updated for a device to connect, now or later; `null` where nothing has. */
export function toUpdateSaid({ app, connected }: PairedDevice): string | null {
    if (app?.mark === undefined) {
        return null;
    }
    const said = TO_UPDATE[app.mark];
    return connected === undefined ? `${said} ${whenLastHeard(app.mark)}` : said;
}

/** How a phone's notices stand, in the words `swarmed device list` has for it too. */
const NOTICES: Record<PhonePush, string> = {
    on: "Notices on",
    lost: "Notices stopped: open the app on this phone once",
    unusable_key:
        "Notices stopped: phone-push.key cannot be used. Delete it in the data directory, then open the app on this phone once",
};

/** The same in the few words that a phone app's own line has room for. */
const NOTICES_IN_SHORT: Record<PhonePush, DevicePart> = {
    on: { said: NOTICES.on },
    lost: { said: "Notices stopped", mark: "notices_stopped" },
    unusable_key: { said: "Notices stopped", mark: "notices_stopped" },
};

/** All that the user is to do about a device, in full sentences; `null` where that is nothing. */
export function toDoSaid(device: PairedDevice): string | null {
    const update = toUpdateSaid(device);
    const { push = "on" } = device;
    const said = [
        ...(update === null ? [] : [update]),
        ...(push === "on" ? [] : [`${NOTICES[push]}.`]),
    ];
    return said.length === 0 ? null : said.join(" ");
}

/** What each kind of device is called in the list. */
const KINDS: Record<PairedDevice["kind"], string> = { browser: "Browser", phone_app: "Phone app" };

/** Whether a phone app is among `devices`: only then the list says what each one is. */
export function hasPhoneApp(devices: readonly PairedDevice[] | null): boolean {
    return devices?.some((device) => device.kind === "phone_app") ?? false;
}

/** One thing that a device's line says; with `mark` what the user is to do something about. */
export interface DevicePart {
    said: string;
    mark?: PhoneAppMark | "notices_stopped";
}

/**
 * What a device's line says, in this order: what it is where the list says that (`kinds`), a phone
 * app with its version; what has to be updated; how its notices stand; when it was paired; and when
 * it last reached the Mac, or how it is connected now. The line is cut at its end, so what matters
 * most comes first.
 */
export function deviceParts(device: PairedDevice, now: Date, kinds: boolean): DevicePart[] {
    const mark = device.app?.mark;
    return [
        ...(kinds ? [{ said: kindSaid(device) }] : []),
        ...(mark === undefined ? [] : [{ said: TO_UPDATE_IN_SHORT[mark], mark }]),
        ...(device.push === undefined ? [] : [NOTICES_IN_SHORT[device.push]]),
        { said: `Paired ${whenSaid(device.paired_at, now)}` },
        { said: seenSaid(device, now) },
    ];
}

function kindSaid({ kind, app }: PairedDevice): string {
    return app === undefined || app.version === "" ? KINDS[kind] : `${KINDS[kind]} ${app.version}`;
}

function seenSaid({ connected, last_seen_at }: PairedDevice, now: Date): string {
    if (connected !== undefined) {
        return CONNECTED[connected];
    }
    return last_seen_at === null ? "never seen since" : `last seen ${whenSaid(last_seen_at, now)}`;
}

/** Which devices a list in Settings holds: all, or with a part for the phone app those of a kind. */
export type DevicesListed = "all" | "browsers" | "phones";

export const DEVICES_LABELS: Record<DevicesListed, string> = {
    all: "Paired devices",
    browsers: "Paired browsers",
    phones: "Paired phones",
};

/** What such a list says while it is empty. */
export const NONE_PAIRED: Record<DevicesListed, string> = {
    all: "No device is paired.",
    browsers: "No browser is paired.",
    phones: "No phone is paired.",
};

/** The devices of `devices` that such a list holds; `null` while they are not read. */
export function devicesListed(
    devices: PairedDevice[] | null,
    listed: DevicesListed,
): PairedDevice[] | null {
    if (listed === "all") {
        return devices;
    }
    const kind: PairedDevice["kind"] = listed === "phones" ? "phone_app" : "browser";
    return devices?.filter((device) => device.kind === kind) ?? null;
}

/**
 * How a phone's `app` comes to forget this Mac once it is revoked. With notices on, a last message has
 * it do so while it is closed or locked, but only usually: that waits until a Swarmed runs that sends
 * it, and the phone may never get it.
 */
function forgetting(app: string): string {
    return `${app} forgets this Mac when it is next open. With notices on, Swarmed also sends it a last message, so that it usually does so while it is closed or locked too.`;
}

/** What a revoke does to the devices of a list, `mixed` where all are in one with a phone app. */
export function revokingSaid(listed: DevicesListed, mixed: boolean): string {
    if (listed === "phones") {
        return `Revoking a phone shuts it out at once. ${forgetting("The app")}`;
    }
    return mixed
        ? `Revoking a device shuts it out at once: a browser's open page asks to be paired again. ${forgetting("A phone app")}`
        : "Revoking a device shuts it out at once: its open page asks to be paired again.";
}

/**
 * The names of the phone app's rows. "Find a setting" lists them by these, and only while
 * Settings shows them.
 */
export const PHONE_LABELS = {
    app: "Phone app",
    reach: "How phones reach this Mac",
    pair: "Pair the phone app",
    push: "Notices on a locked phone",
    pushAlways: "Notices also while you use this Mac",
    awake: "Keep this Mac awake for the phone app",
} as const;

/**
 * What to do as the relays are changed, so that no phone has to scan a new code. An old relay that
 * is left in the list helps no phone that is away, as this Mac is at one at a time.
 */
const FOR_A_CHANGE =
    "Have the app open on your phones as you change them: only phones that are connected are told. Leave Swarmed open until a new relay is marked as in use. If it was started anew with a wrong list, put an old relay in place of the new ones, and your phones find this Mac there again.";

/** Whose the relays listed are, and how they are changed, which is in that file alone. */
export function relaysSaid(phone: PhoneStatus): string {
    return `${whoseRelays(phone)} ${FOR_A_CHANGE}`;
}

function whoseRelays(phone: PhoneStatus): string {
    const where = `under remote_relays in ${phone.settings_file}`;
    if (phone.relays.length === 0) {
        return `Relays of your own are named ${where}.`;
    }
    return phone.relays_named
        ? `You named these relays, ${where}.`
        : `These are the default relays, run by n0. To use others, name them ${where}.`;
}

/** The lines that how phones reach this Mac takes at most with a relay's address as long as n0's. */
const REACH_LINES = 4;

/** How long such an address is, and how much of a longer one fits a line, in characters. */
const SHORT_ADDRESS = 40;
const ADDRESS_LINE = 70;

/**
 * How many lines to keep for the words on how phones reach this Mac, which name whichever relay it
 * is at: as many as the longest address needs, so that nothing moves as it goes to another.
 */
export function reachLines({ connection, relays }: PhoneStatus): number {
    const at =
        typeof connection === "object" && "relay" in connection ? connection.relay.relay : "";
    const longest = Math.max(at.length, ...relays.map(({ address }) => address.length));
    return REACH_LINES + Math.ceil(Math.max(0, longest - SHORT_ADDRESS) / ADDRESS_LINE);
}

/** What pairing a browser is called: beside "Pair the phone app" it says which of the two it is. */
export function pairBrowserLabel(phoneApp: boolean): string {
    return phoneApp ? "Pair a browser" : "Pair a device";
}

/**
 * Whether the window must leave what needs `command` to the Mac: in a window elsewhere, for a
 * command the Mac does not serve over the network. Never in the app's own windows.
 */
export function leftToMac(link: RemoteLink | undefined, command: string): boolean {
    return link !== undefined && !link.offers(command);
}

/**
 * Whether the window shows terminals and Claude Code's screens: the app's own windows always,
 * one elsewhere while the Mac serves them (`remote_shell`), as its offering a terminal says.
 */
export function shellsServed(link: RemoteLink | undefined): boolean {
    return !leftToMac(link, "terminal_open");
}

/**
 * Whether a pane that shows a picture of the task's browser or emulator (`showing`: on screen,
 * in a visible window) asks for it again as the window hears it may have missed what was said
 * (`onEventsLagged`), which each new link to the Mac says: the Mac hides a device's browser and
 * emulator once that device's last link ends, and the `state` or `hidden` saying so went by
 * while there was none. Only where the Mac serves showing it (`command`).
 */
export function showsAgainOnLink(
    link: RemoteLink | undefined,
    command: string,
    showing: boolean,
): boolean {
    return showing && !leftToMac(link, command);
}

/**
 * Whether the switch for terminals and the task's browser (`remote_shell`) is inert: only for
 * turning them on while remote access is off. Once on, it can always be turned off, so that
 * turning remote access on again need not serve them at once.
 */
export function shellSwitchLocked(
    settings: Pick<Settings, "remote_access" | "remote_shell">,
): boolean {
    return !(settings.remote_access || settings.remote_shell);
}

/** What the setting to be turned on first is, as the row that waits for it says. */
const REMOTE_FIRST = "Turn remote access on first";

/** What of the settings says whether a phone app may reach this Mac. */
type PhoneSwitches = Pick<Settings, "remote_access" | "remote_phone">;

/**
 * Why the phone app's switch is inert, `null` when it is not: as the one for terminals, only for
 * turning it on while remote access is off. Once on, it can always be turned off.
 */
export function phoneSwitchLocked(settings: PhoneSwitches): string | null {
    return settings.remote_access || settings.remote_phone ? null : REMOTE_FIRST;
}

/** Why no phone app can be paired now, `null` when one can: which of its two switches is off. */
export function phonePairLocked(settings: PhoneSwitches): string | null {
    if (!settings.remote_access) {
        return REMOTE_FIRST;
    }
    return settings.remote_phone ? null : "Turn the phone app on first";
}

/** The switches that count only while a phone app may reach this Mac. */
type WithPhones = "remote_push" | "remote_keep_awake";

/**
 * Why such a switch (`which`) is inert, `null` when it is not: only for turning it on while no phone
 * could reach the Mac anyway. Once on, it can always be turned off.
 */
export function withPhonesLocked(
    settings: PhoneSwitches & Pick<Settings, WithPhones>,
    which: WithPhones,
): string | null {
    return settings[which] ? null : phonePairLocked(settings);
}

/**
 * What makes a control that needs `command` inert where the Mac does not serve it: disabled,
 * saying under the pointer that it is on the Mac. Nothing in the app's own windows.
 */
export function inertProps(
    link: RemoteLink | undefined,
    command: string,
): { disabled?: true; title?: string } {
    return leftToMac(link, command) ? { disabled: true, title: ON_THE_MAC_TITLE } : {};
}
