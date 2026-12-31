import { hasPhoneApp, typedCode } from "../remoteAccess";
import { type Api, ON_THE_MAC, type RemoteLink } from "./client";
import { AWAY, CallsUnderWay, overLimit, tooLargeSaid } from "./http";
import { toDevice } from "./mockDeviceRule";
import type { MockLink } from "./mockLink";
import { MockPhone, phoneApi, phoneAsked, samplePhones } from "./mockPhone";
import { servedWithViews } from "./mockViews";
import { type Says, Sought } from "./presses";
import type { AgentEvent, PairedDevice, PairingStart, RemoteStatus, Settings } from "./types";

// Remote access in the sample: where the Mac listens, a one-time code with its QR code, and the
// devices paired. With `?remote` in the address, the sample is a window in a browser elsewhere,
// paired with the Mac, and what the Mac does not serve over the network is refused as it is
// there; with `?remote=pair`, that window is not paired yet and asks for the code first; with
// `?remote=shell`, it is paired with a Mac that serves terminals and the task's browser too
// (`remote_shell`), so they are live there. `update ui`, sent in a session there, has the Mac
// serve a newer UI a moment after the turn ends, as an update of Swarmed does (`MockUi`). How such
// a window loses its link to the Mac is `mockLink.ts`'s. With `?phone=` there is a phone app too,
// as `mockPhone.ts` says: without it, nothing of one.

/** The port the sample listens on: the core's default for `remote_port`. */
export const SAMPLE_REMOTE_PORT = 24_287;

/** The most a call may hold, as the Mac says it: a message's images are the first to be more. */
const SAMPLE_MAX_BODY = 8 * 1024 * 1024;

/** The longest name a device may have, as the core takes it. */
const NAME_LONGEST = 60;

/** The Mac's address on the sample tailnet. */
const SAMPLE_TAILSCALE = "100.101.12.34";

/** The code the sample hands out, and the one it pairs with. */
export const SAMPLE_PAIRING_CODE = "K7PQ3MWX";

/** How long a code is good for, as the core keeps it. */
const CODE_SECONDS = 5 * 60;

/** The sample QR code's width in modules: a version 3 code's, as an address of this length takes. */
const QR_WIDTH = 29;

/**
 * The commands remote access serves (`swarmed-serve`'s table): the sidebar, transcripts,
 * sending and the queue, permission requests and questions, stopping a turn, starting a task or
 * a chat, tidying that can be undone (renaming, pinning, snoozing, closing and reopening a session,
 * putting a task away and bringing it back), agents' views, MCP apps and images, pasted ones too,
 * and reading what a task or one of its turns changed.
 */
export const SERVED: readonly string[] = [
    "overview",
    "agents",
    "roles",
    "accounts",
    "account_default",
    "settings",
    "config_problems",
    "custom_layout",
    "stylesheet",
    "terminal_config",
    "templates",
    "account_usages",
    "effort_default",
    "agent_setups",
    "environments",
    "environment_default",
    "branch_choices",
    "task_setup_log",
    "session_events",
    "session_queue",
    "session_reachable",
    "project_reachable",
    "slash_commands",
    "status_line",
    "sessions_search",
    "find",
    "sessions_closed",
    "session_descendants",
    "session_send",
    "session_enqueue",
    "session_queue_edit",
    "session_queue_hold",
    "session_queue_let_go",
    "session_send_queued",
    "session_send_now",
    "session_message_now",
    "session_tell_now",
    "session_mark_read",
    "session_allow",
    "session_deny",
    "session_answer",
    "session_command_answer",
    "config_answer",
    "browser_site_answer",
    "session_interrupt",
    "session_configure",
    "session_new",
    "task_name_for",
    "task_new",
    "task_start",
    "task_setup",
    "task_setup_stop",
    "task_start_anyway",
    "session_rename",
    "session_pin",
    "session_snooze",
    "session_close",
    "session_reopen",
    "task_descendants_elsewhere",
    "task_done",
    "task_undone",
    "view_put",
    "view_rule",
    "app_put",
    "session_app_call",
    "session_image",
    "session_images_keep",
    "task_changes",
    "task_diff",
    "session_turns",
    "session_turn_changes",
    "session_turn_diff",
    "attachments_root",
];

/**
 * What remote access serves besides while terminals and the task's browser are on
 * (`remote_shell`, `swarmed-serve`'s `SHELL`): the session's terminal, Claude Code opened in one,
 * interactive helpers' terminals, the task's browser and its Android emulator. Installing a
 * browser, raising its window, its sites and the emulators to choose from stay on the Mac.
 */
export const SHELL: readonly string[] = [
    "terminal_open",
    "terminal_write",
    "terminal_resize",
    "claude_terminal_open",
    "claude_terminal_write",
    "claude_terminal_resize",
    "claude_terminal_close",
    "helper_terminal_open",
    "browser_setup",
    "browser_state",
    "browser_open",
    "browser_stop",
    "browser_show",
    "browser_hide",
    "browser_mouse",
    "browser_key",
    "browser_text",
    "browser_go",
    "browser_tab_new",
    "browser_tab_close",
    "browser_dialog",
    "browser_console",
    "browser_pick",
    "browser_pick_end",
    "session_elements",
    "device_state",
    "device_open",
    "device_stop",
    "device_show",
    "device_hide",
    "device_touch",
    "device_key",
    "device_text",
    "device_wheel",
];

/** Whether the address asks for a window elsewhere whose Mac serves terminals (`?remote=shell`). */
export function shellAsked(search: string): boolean {
    return new URLSearchParams(search).get("remote") === "shell";
}

/** The sample's paired devices and the code it hands out, shared by Settings and `?remote`. */
export class MockPairing {
    devices: PairedDevice[];
    private nextId = 5;
    /** Tells what belongs to no session, as the core does on session 0. */
    private readonly announce: (event: AgentEvent) => void;

    /** `search` is the page's address, whose `?phone=` says which phones are paired too. */
    constructor(
        now: number,
        announce: (event: AgentEvent) => void = () => undefined,
        readonly search = "",
    ) {
        this.announce = announce;
        const seconds = Math.floor(now / 1000);
        // Oldest first, as the core lists them.
        this.devices = [
            {
                id: 1,
                name: "iPad",
                kind: "browser",
                paired_at: seconds - 20 * 86_400,
                last_seen_at: seconds - 6 * 86_400,
            },
            {
                id: 2,
                name: "iPhone",
                kind: "browser",
                paired_at: seconds - 3 * 86_400,
                last_seen_at: seconds - 120,
            },
            ...samplePhones(phoneAsked(search), seconds),
        ];
    }

    /**
     * Pairs a device by the sample's code; any other is refused with the one message the core
     * gives for a wrong, used or expired code, which says none of them. A name is refused as the
     * core refuses it: empty, longer than 60 characters, or with a control character.
     */
    redeem(code: string, name: string, now: number): PairedDevice {
        if (typedCode(code) !== SAMPLE_PAIRING_CODE) {
            throw "That code is not valid: it may have expired or been used. Make a new one in Settings on the Mac.";
        }
        // biome-ignore lint/suspicious/noControlCharactersInRegex: control characters are what it refuses
        const refused = /[\u0000-\u001f\u007f]/.test(name);
        if (name.trim() === "" || [...name.trim()].length > NAME_LONGEST || refused) {
            throw `Give this device a name of at most ${NAME_LONGEST} characters, to know it by in Settings.`;
        }
        const seconds = Math.floor(now / 1000);
        return this.add({
            name: name.trim(),
            kind: "browser",
            paired_at: seconds,
            last_seen_at: seconds,
        });
    }

    /** Puts a device on the list, under an id none has had, and tells of it. */
    add(paired: Omit<PairedDevice, "id">): PairedDevice {
        const device = { id: this.nextId, ...paired };
        this.nextId += 1;
        this.devices = [...this.devices, device];
        this.devicesChanged();
        return device;
    }

    /** Tells that how remote access or the phone app's way in stands changed. */
    standsAnew() {
        this.announce({ type: "config_changed", kind: "remote_access" });
    }

    /**
     * Tells that how remote access stands changed when settings turn it on or off or move it, as
     * the core does when its server starts, stops or moves (`remote_access`); and that the devices
     * did when a phone is among them and a switch is turned that it or its notices count on, as the
     * list says how both stand.
     */
    settingsChanging(before: Settings, after: Settings) {
        if (
            before.remote_access !== after.remote_access ||
            before.remote_port !== after.remote_port
        ) {
            this.standsAnew();
        }
        const switches = ["remote_access", "remote_phone", "remote_push"] as const;
        if (hasPhoneApp(this.devices) && switches.some((one) => before[one] !== after[one])) {
            this.devicesChanged();
        }
    }

    private devicesChanged() {
        this.announce({ type: "config_changed", kind: "paired_devices" });
    }

    revoke(id: number): PairedDevice[] {
        if (!this.devices.some((device) => device.id === id)) {
            throw `no paired device ${id}`;
        }
        this.devices = this.devices.filter((device) => device.id !== id);
        this.devicesChanged();
        return structuredClone(this.devices);
    }
}

/** What has the sample's Mac serve a newer UI, typed in any session (`MockUi`). */
export const UPDATE_WORD = "update ui";

/** The UI the sample's Mac serves: the open page's, until an update brings a newer one. */
export class MockUi {
    private newer = false;
    private readonly listeners = new Set<() => void>();

    /** Swarmed was updated on the Mac: the page open elsewhere hears of it once. */
    update() {
        this.newer = true;
        for (const listener of this.listeners) {
            listener();
        }
        this.listeners.clear();
    }

    /** `RemoteLink.onUiChanged`: at once where it was updated already. */
    onChanged(listener: () => void): () => void {
        if (this.newer) {
            listener();
            return () => undefined;
        }
        this.listeners.add(listener);
        return () => this.listeners.delete(listener);
    }
}

/**
 * Remote access's commands on the sample: where it listens, a code, and the devices; and the phone
 * app's.
 */
export function pairingApi(pairing: MockPairing, settings: () => Settings) {
    const now = Date.now();
    const pair = (name: string) => {
        const seconds = Math.floor(Date.now() / 1000);
        const seen = { paired_at: seconds, last_seen_at: seconds };
        pairing.add({ name, kind: "phone_app", ...seen, connected: "direct" });
    };
    const devices = () => pairing.devices;
    const host = { settings, devices, pair, changed: () => pairing.standsAnew() };
    const phone = new MockPhone(phoneAsked(pairing.search), host, now);
    return {
        remoteStatus: async () => sampleStatus(settings()),
        pairingStart: async () => sampleCode(Date.now()),
        pairingDevices: async () => structuredClone(phone.seen(pairing.devices)),
        pairingRevoke: async (id: number) => phone.seen(pairing.revoke(id)),
        ...phoneApi(phone, sampleQr),
    } satisfies Partial<Api>;
}

/** How remote access stands in the sample: on loopback and the tailnet while it is on. */
function sampleStatus(settings: Settings): RemoteStatus {
    const port = settings.remote_port;
    const on = settings.remote_access;
    return {
        on,
        port,
        views_port: port < 65_535 ? port + 1 : null,
        addresses: on ? [`http://127.0.0.1:${port}`, `http://${SAMPLE_TAILSCALE}:${port}`] : [],
        tailscale: "found",
        elsewhere: false,
        problem: null,
    };
}

/** A code as the core makes one, good for five minutes from `now`, with its QR code. */
function sampleCode(now: number): PairingStart {
    return {
        code: SAMPLE_PAIRING_CODE,
        url: `http://${SAMPLE_TAILSCALE}:${SAMPLE_REMOTE_PORT}/#pair=${SAMPLE_PAIRING_CODE}`,
        expires_at: Math.floor(now / 1000) + CODE_SECONDS,
        qr: sampleQr(QR_WIDTH),
    };
}

/**
 * A QR code's look, `width` modules wide, row by row: its three finders, its timing lines and
 * an alignment square in their places, and made-up modules elsewhere. It reads as a QR code;
 * no scanner would take it.
 */
export function sampleQr(width: number): string[] {
    let seed = 714;
    const noise = () => {
        seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
        return seed % 7 < 3;
    };
    return Array.from({ length: width }, (_, y) =>
        Array.from({ length: width }, (_, x) => {
            const fixed = fixedModule(x, y, width);
            return (fixed ?? noise()) ? "1" : "0";
        }).join(""),
    );
}

/** A module a QR code always has where it is, dark or light; `null` where data goes. */
function fixedModule(x: number, y: number, width: number): boolean | null {
    const corners = [
        [0, 0],
        [width - 7, 0],
        [0, width - 7],
    ] as const;
    for (const [left, top] of corners) {
        // Each finder, with the light line around it that sets it apart.
        if (x >= left - 1 && x <= left + 7 && y >= top - 1 && y <= top + 7) {
            return ringed(x - left, y - top, 7);
        }
    }
    const align = width - 7;
    if (Math.abs(x - align) <= 2 && Math.abs(y - align) <= 2) {
        return ringed(x - align + 2, y - align + 2, 5);
    }
    if (x === 6 || y === 6) {
        return (x + y) % 2 === 0;
    }
    return null;
}

/** Whether a square `size` wide of rings, at `x`, `y` within it, is dark there. */
function ringed(x: number, y: number, size: number): boolean {
    if (x < 0 || y < 0 || x >= size || y >= size) {
        return false;
    }
    const ring = Math.min(x, y, size - 1 - x, size - 1 - y);
    return ring !== 1;
}

/**
 * The command a method of `Api` calls, by the app's naming: its name in snake case, but for the
 * two that hand over a document first.
 */
export function commandOf(method: string): string {
    const named: Record<string, string> = { viewUrl: "view_put", appUrl: "app_put" };
    return named[method] ?? method.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`);
}

/** What the sample's events reach a window elsewhere by: the Mac's events, not its screen's. */
const HEARD = new Set(["onSessionEvent", "onHookOutput"]);

/** What a window elsewhere hears of terminals, browsers and emulators, while the Mac serves them. */
const SHELL_HEARD = new Set([
    "onTerminalOutput",
    "onClaudeTerminalOutput",
    "onBrowserEvent",
    "onDeviceEvent",
]);

/** Listens until stopped, hearing nothing: what a Mac that serves no terminals streams of them. */
async function nothingHeard(): Promise<() => void> {
    return () => undefined;
}

/** What a window elsewhere does itself: it reads the version from the listing, opens links in its own tabs. */
const OWN = new Set(["version", "openLink"]);

type Answer = (...args: unknown[]) => Promise<unknown>;

/** `answer`, for calls the Mac takes at once: a larger one is refused as over the network. */
function withinLimit(answer: Answer): Answer {
    return async (...args) => {
        if (overLimit(JSON.stringify(args), SAMPLE_MAX_BODY)) {
            throw tooLargeSaid(SAMPLE_MAX_BODY);
        }
        return answer(...args);
    };
}

/**
 * The sample as a window in a browser elsewhere when the address asks for it (`?remote`,
 * `?remote=pair` to start unpaired, or `?remote=shell` for a Mac that serves terminals and the
 * task's browser too): `remote` is set, what the Mac does not serve over the network is refused
 * with the words a window elsewhere says, as is never asking (`mockDeviceRule.ts`), and what only
 * the Mac's own window does answers as it does there (`AWAY`). Its Mac serves the UI of `ui`, and
 * is reached over `link`. Otherwise the sample as it is.
 */
export function asRemote(
    api: Api,
    search: string,
    pairing: MockPairing,
    { ui, link }: { ui: MockUi; link: MockLink },
): Api {
    const asked = new URLSearchParams(search).get("remote");
    if (asked === null) {
        return api;
    }
    const shell = asked === "shell";
    const served = servedWithViews(search, shell ? [...SERVED, ...SHELL] : SERVED);
    const calls = new CallsUnderWay();
    const sought = new Sought();
    const remote: RemoteLink = {
        ...sampleLink(pairing, asked !== "pair", served),
        ...link.standing,
        onUiChanged: (listener) => ui.onChanged(listener),
        settled: () => calls.settled(),
        whenSought: (call, told) => sought.when(call, told),
        whenNamed: (call, told) => sought.whenNamed(call, told),
        askAfter: link.askAfter,
    };
    link.opened(search);
    const away: Partial<Record<string, unknown>> = { ...AWAY, onEventsLagged: link.onLagged };
    const entries = Object.entries(toDevice(api)).map(([method, call]): [string, unknown] => {
        if (method in away) {
            return [method, away[method]];
        }
        if (SHELL_HEARD.has(method)) {
            return [method, shell ? call : nothingHeard];
        }
        if (HEARD.has(method)) {
            const hear = call as (listener: (said: unknown) => void) => unknown;
            return [method, (listener: (said: unknown) => void) => hear(link.heard(listener))];
        }
        if (OWN.has(method)) {
            return [method, call];
        }
        if (served.includes(commandOf(method))) {
            const answer = withinLimit(call as Answer);
            const over = (args: unknown[], says: Says) =>
                calls.run(() => link.call(commandOf(method), () => answer(...args), says));
            // The promise the caller gets is the one it is told of its lost answer by.
            const made = (...args: unknown[]) =>
                sought.run((lost, named) => over(args, { sought: lost, named }));
            return [method, made];
        }
        return [method, () => Promise.reject(ON_THE_MAC)];
    });
    return { ...(Object.fromEntries(entries) as unknown as Api), remote };
}

/**
 * The sample's link to the Mac, which serves `served`: paired from the start unless asked not
 * to be. What it serves never changes, so it never tells of offers changed.
 */
function sampleLink(
    pairing: MockPairing,
    paired: boolean,
    served: readonly string[],
): Omit<
    RemoteLink,
    | "onUiChanged"
    | "settled"
    | "standing"
    | "onStanding"
    | "retry"
    | "whenSought"
    | "whenNamed"
    | "askAfter"
> {
    let holds = paired;
    const listeners = new Set<(paired: boolean) => void>();
    return {
        paired: () => holds,
        connect: async () => undefined,
        pair: async (code, name) => {
            // As long as the Mac takes to answer.
            await new Promise((done) => setTimeout(done, 400));
            pairing.redeem(code, name, Date.now());
            holds = true;
            for (const listener of listeners) {
                listener(true);
            }
        },
        offers: (command) => served.includes(command),
        maxBody: () => SAMPLE_MAX_BODY,
        onPaired: (listener) => {
            listeners.add(listener);
            return () => listeners.delete(listener);
        },
        onOffersChanged: () => () => undefined,
    };
}
