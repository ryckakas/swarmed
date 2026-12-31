import { describe, expect, it } from "vitest";
import { LINK_UP, ON_THE_MAC, type RemoteLink } from "./api/client";
import type { PairedDevice, PhoneAppMark, PhoneStatus, RemoteStatus } from "./api/types";
import {
    countdown,
    deviceNameGuess,
    deviceParts,
    devicesListed,
    hasPhoneApp,
    inertProps,
    leftToMac,
    listensSaid,
    ON_THE_MAC_TITLE,
    pairBrowserLabel,
    pairCodeIn,
    phonePairLocked,
    phoneSwitchLocked,
    qrModules,
    qrWidth,
    reachLines,
    reachSaid,
    relaysSaid,
    revokingSaid,
    secondsLeft,
    shellSwitchLocked,
    shellsServed,
    showsAgainOnLink,
    toDoSaid,
    toUpdateSaid,
    typedCode,
    viewsPortOf,
    withPhonesLocked,
} from "./remoteAccess";

/** A link to the Mac that serves `served` alone. */
function linkServing(...served: string[]): RemoteLink {
    return {
        paired: () => true,
        pair: async () => undefined,
        connect: async () => undefined,
        offers: (command) => served.includes(command),
        maxBody: () => null,
        onPaired: () => () => undefined,
        onOffersChanged: () => () => undefined,
        onUiChanged: () => () => undefined,
        settled: async () => undefined,
        standing: () => LINK_UP,
        onStanding: () => () => undefined,
        retry: () => undefined,
        whenSought: () => undefined,
        whenNamed: () => undefined,
        askAfter: async () => undefined,
    };
}

const ON: RemoteStatus = {
    on: true,
    port: 24_287,
    views_port: 24_288,
    addresses: ["http://127.0.0.1:24287", "http://100.101.12.34:24287"],
    tailscale: "found",
    elsewhere: false,
    problem: null,
};

describe("pairing codes", () => {
    it("reads the code an address carries in its fragment", () => {
        expect(pairCodeIn("#pair=K7PQ3MWX")).toBe("K7PQ3MWX");
        expect(pairCodeIn("#view=1&pair=k7pq-3mwx")).toBe("K7PQ3MWX");
    });

    it("finds none in a fragment without one, or with an empty one", () => {
        expect(pairCodeIn("")).toBeNull();
        expect(pairCodeIn("#pair=")).toBeNull();
        expect(pairCodeIn("#paired=K7PQ3MWX")).toBeNull();
        expect(pairCodeIn("#pair=----")).toBeNull();
    });

    it("reads a typed code as the Mac does: capitals, without spaces or dashes", () => {
        expect(typedCode(" k7pq 3mwx ")).toBe("K7PQ3MWX");
        expect(typedCode("K7PQ-3MWX")).toBe("K7PQ3MWX");
    });

    it("leaves out letters no code holds, which read as others", () => {
        expect(typedCode("O0I1")).toBe("");
    });
});

describe("deviceNameGuess", () => {
    it("names a device by what its browser runs on", () => {
        expect(deviceNameGuess("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)")).toBe(
            "iPhone",
        );
        expect(deviceNameGuess("Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X)")).toBe("iPad");
        expect(deviceNameGuess("Mozilla/5.0 (Linux; Android 15; Pixel 9) Mobile")).toBe(
            "Android phone",
        );
        expect(deviceNameGuess("Mozilla/5.0 (Linux; Android 15; Tab)")).toBe("Android tablet");
        expect(deviceNameGuess("Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0)")).toBe("Mac");
    });

    it("says Browser for one it does not know", () => {
        expect(deviceNameGuess("curl/8.0")).toBe("Browser");
    });
});

describe("the code's countdown", () => {
    it("counts whole seconds left, never fewer than none", () => {
        expect(secondsLeft(1_000_300, 1_000_000_000)).toBe(300);
        expect(secondsLeft(1_000_300, 1_000_000_500)).toBe(300);
        expect(secondsLeft(1_000_300, 1_000_400_000)).toBe(0);
    });

    it("shows minutes and seconds", () => {
        expect(countdown(299)).toBe("4:59");
        expect(countdown(7)).toBe("0:07");
        expect(countdown(-3)).toBe("0:00");
    });
});

describe("the QR code", () => {
    it("draws a square for each dark module, where it is", () => {
        expect(qrModules(["101", "010"])).toEqual([
            { x: 0, y: 0 },
            { x: 2, y: 0 },
            { x: 1, y: 1 },
        ]);
    });

    it("is as wide as its widest row", () => {
        expect(qrWidth(["1", "101", "10"])).toBe(3);
        expect(qrWidth([])).toBe(0);
    });
});

describe("reachSaid", () => {
    it("says nothing while other devices on the tailnet reach it", () => {
        expect(reachSaid(ON)).toBeNull();
    });

    it("says nothing while it is off", () => {
        expect(reachSaid({ ...ON, on: false, addresses: [] })).toBeNull();
    });

    it("says why only this Mac reaches it without Tailscale", () => {
        expect(reachSaid({ ...ON, tailscale: "not_running" })).toMatch(/not running/);
        expect(reachSaid({ ...ON, tailscale: "no_command" })).toMatch(/never the local network/);
    });

    it("says another Swarmed serves in its place", () => {
        expect(reachSaid({ ...ON, elsewhere: true })).toMatch(/Another Swarmed/);
    });

    it("says why a Tailscale address found is not used", () => {
        const outside =
            "The Tailscale address 192.0.2.7 is outside 100.64.0.0/10, so it is not used.";
        expect(reachSaid({ ...ON, problem: outside })).toBe(outside);
    });

    it("says what went wrong before anything else", () => {
        expect(reachSaid({ ...ON, elsewhere: true, problem: "port 24287 is taken" })).toBe(
            "port 24287 is taken",
        );
    });
});

describe("the port for agents' views", () => {
    it("is the one the core says, for the port it said it of", () => {
        expect(viewsPortOf({ ...ON, views_port: 30_000 }, 24_287)).toBe(30_000);
        expect(viewsPortOf({ ...ON, port: 65_535, views_port: null }, 65_535)).toBeNull();
    });

    it("is the next port until the core has said, none after the last", () => {
        expect(viewsPortOf(null, 24_287)).toBe(24_288);
        // Read for the port before it moved.
        expect(viewsPortOf(ON, 24_300)).toBe(24_301);
        expect(viewsPortOf(null, 65_535)).toBeNull();
    });

    it("is named beside the UI's port where Swarmed listens", () => {
        expect(listensSaid(24_287, 24_288)).toMatch(
            /on port 24287, and on port 24288 for agents' views and apps:/,
        );
        expect(listensSaid(65_535, null)).toMatch(/on port 65535: only devices/);
    });
});

describe("a device's line", () => {
    const deviceSaid = (...given: Parameters<typeof deviceParts>) =>
        deviceParts(...given)
            .map(({ said }) => said)
            .join(" · ");
    const now = new Date(2026, 11, 22, 12, 0);
    const at = (date: Date) => Math.floor(date.getTime() / 1000);
    const device: PairedDevice = {
        id: 1,
        name: "iPhone",
        kind: "browser",
        paired_at: at(new Date(2026, 11, 22, 9, 30)),
        last_seen_at: null,
    };

    it("says when a device was paired and that it was never seen since", () => {
        expect(deviceSaid(device, now, false)).toMatch(/^Paired .* · never seen since$/);
    });

    it("says when it last reached the Mac", () => {
        const seen = { ...device, last_seen_at: at(new Date(2026, 11, 22, 11, 45)) };
        expect(deviceSaid(seen, now, false)).toMatch(/^Paired .* · last seen .+$/);
    });

    it("says what each is once a phone app is listed, and how a phone is connected now", () => {
        const phone: PairedDevice = { ...device, id: 2, kind: "phone_app" };
        expect(deviceSaid(device, now, true)).toMatch(/^Browser · Paired .* · never seen since$/);
        expect(deviceSaid(phone, now, true)).toMatch(/^Phone app · Paired .* · never seen since$/);
        const seen = { ...phone, last_seen_at: at(new Date(2026, 11, 22, 11, 45)) };
        expect(deviceSaid({ ...seen, connected: "direct" }, now, true)).toMatch(
            /^Phone app · Paired .* · Connected directly$/,
        );
        expect(deviceSaid({ ...seen, connected: "relay" }, now, true)).toMatch(
            /^Phone app · Paired .* · Connected through a relay$/,
        );
    });

    it("names the version of a phone app that has said it, and of no other", () => {
        const phone: PairedDevice = { ...device, id: 2, kind: "phone_app" };
        expect(deviceSaid({ ...phone, app: { version: "0.4.41" } }, now, true)).toMatch(
            /^Phone app 0\.4\.41 · Paired .* · never seen since$/,
        );
        expect(deviceSaid({ ...phone, app: { version: "" } }, now, true)).toMatch(
            /^Phone app · Paired /,
        );
    });

    it.each([
        ["app_too_old", "Too old"],
        ["app_behind", "Update in time"],
        ["host_too_old", "Swarmed too old"],
        ["host_behind", "Update Swarmed in time"],
    ] as const)("says for %s in short what to update, right after the version", (mark, short) => {
        const app = { version: "0.4.41", mark };
        const phone: PairedDevice = { ...device, kind: "phone_app", app };
        const [what, update, paired, seen, ...more] = deviceParts(phone, now, true);
        expect(what).toEqual({ said: "Phone app 0.4.41" });
        expect(update).toEqual({ said: short, mark });
        expect(paired?.said).toMatch(/^Paired /);
        expect(seen?.said).toBe("never seen since");
        expect(more).toEqual([]);
    });

    it("says that a phone has notices on, or has to be opened for them, before when it was paired", () => {
        const phone: PairedDevice = { ...device, kind: "phone_app", app: { version: "0.4.41" } };
        const [, on, paired, ...rest] = deviceParts({ ...phone, push: "on" }, now, true);
        expect(on).toEqual({ said: "Notices on" });
        expect(paired?.said).toMatch(/^Paired /);
        expect(rest).toHaveLength(1);
        for (const push of ["lost", "unusable_key"] as const) {
            const [, stopped] = deviceParts({ ...phone, push }, now, true);
            expect(stopped).toEqual({ said: "Notices stopped", mark: "notices_stopped" });
        }
        for (const without of [device, phone]) {
            expect(deviceSaid(without, now, true)).not.toMatch(/notices/i);
        }
    });

    it("says what to update before how the notices stand, as the line is cut at its end", () => {
        const app = { version: "0.4.29", mark: "app_behind" } as const;
        const phone: PairedDevice = { ...device, kind: "phone_app", app, push: "lost" };
        expect(deviceSaid(phone, now, true)).toMatch(
            /^Phone app 0\.4\.29 · Update in time · Notices stopped · Paired /,
        );
    });

    it("has no mark for a browser, a phone never heard, one that fits and one with notices on", () => {
        const phone: PairedDevice = { ...device, kind: "phone_app" };
        const fitting: PairedDevice = { ...phone, app: { version: "0.4.41" } };
        for (const fits of [device, phone, fitting, { ...fitting, push: "on" as const }]) {
            const marks = deviceParts(fits, now, true).filter(({ mark }) => mark !== undefined);
            expect(marks).toEqual([]);
        }
    });
});

describe("toUpdateSaid", () => {
    const phone: PairedDevice = {
        id: 1,
        name: "Pixel",
        kind: "phone_app",
        paired_at: 0,
        last_seen_at: null,
    };
    const marked = (mark: PhoneAppMark): PairedDevice => ({
        ...phone,
        app: { version: "0.4.41", mark },
    });

    it("says nothing where nothing has to be updated, or no phone app has said what it is", () => {
        expect(toUpdateSaid({ ...phone, kind: "browser" })).toBeNull();
        expect(toUpdateSaid(phone)).toBeNull();
        expect(toUpdateSaid({ ...phone, app: { version: "0.4.41" } })).toBeNull();
    });

    it.each([
        ["app_too_old", /cannot connect\. Install a newer phone app/, "try to connect"],
        ["app_behind", /^Works now, .* Install a newer phone app on it in time\./, "connection"],
        ["host_too_old", /cannot connect\. Update Swarmed here\./, "try to connect"],
        ["host_behind", /^Works now, .* Update Swarmed here in time\./, "connection"],
    ] as const)("says for %s what to update, and as of when while away", (mark, words, last) => {
        const away = toUpdateSaid(marked(mark));
        expect(away).toMatch(words);
        const here = toUpdateSaid({ ...marked(mark), connected: "relay" });
        expect(`${here} As of its last ${last}.`).toBe(away);
    });
});

describe("toDoSaid", () => {
    const phone: PairedDevice = {
        id: 1,
        name: "Pixel",
        kind: "phone_app",
        paired_at: 0,
        last_seen_at: null,
    };
    const stopped = "Notices stopped: open the app on this phone once.";
    const behind = { ...phone, app: { version: "0.4.29", mark: "app_behind" as const } };

    it("has the app opened on a phone whose notices stopped, and says nothing for one with them on", () => {
        expect(toDoSaid({ ...phone, push: "lost" })).toBe(stopped);
        expect(toDoSaid({ ...phone, push: "on" })).toBeNull();
        expect(toDoSaid(phone)).toBeNull();
        expect(toDoSaid({ ...phone, kind: "browser" })).toBeNull();
    });

    it("has a key that cannot be used deleted before the app is opened", () => {
        expect(toDoSaid({ ...phone, push: "unusable_key" })).toBe(
            "Notices stopped: phone-push.key cannot be used. Delete it in the data directory, then open the app on this phone once.",
        );
    });

    it("says what to update too, and that first", () => {
        expect(toDoSaid(behind)).toBe(toUpdateSaid(behind));
        expect(toDoSaid({ ...behind, push: "lost" })).toBe(`${toUpdateSaid(behind)} ${stopped}`);
    });
});

describe("the relays of the phone app", () => {
    const at = (address: string) => ({ address, in_use: false });
    const phone: PhoneStatus = {
        shown: true,
        connection: "off",
        said: "",
        relays: [at("https://use1-1.relay.n0.iroh.link./")],
        relays_named: false,
        settings_file: "/data/settings.toml",
    };

    it("are said to be n0's or the user's own, and always where they are changed", () => {
        expect(relaysSaid(phone)).toMatch(/default relays, run by n0/);
        const own = relaysSaid({ ...phone, relays_named: true });
        expect(own).toMatch(/^You named these relays/);
        const none = relaysSaid({ ...phone, relays_named: true, relays: [] });
        expect(none).not.toMatch(/these/i);
        for (const said of [relaysSaid(phone), own, none]) {
            expect(said).toContain("under remote_relays in /data/settings.toml.");
            expect(said).toMatch(
                / Have the app open .* are told\. Leave Swarmed open until .* put an old relay in place of the new ones, .*\.$/,
            );
        }
    });

    it("keep room for the words by the longest address, whichever of them is in use", () => {
        const long = "x".repeat(200);
        expect(reachLines(phone)).toBe(4);
        expect(reachLines({ ...phone, relays: [] })).toBe(4);
        const listed = { ...phone, relays: [...phone.relays, at(long)] };
        expect(reachLines(listed)).toBe(7);
        const inUse = {
            ...listed,
            connection: { relay: { relay: phone.relays[0]?.address ?? "" } },
        };
        expect(reachLines(inUse)).toBe(7);
        // It may be at one that is not in the list any more.
        expect(reachLines({ ...phone, connection: { relay: { relay: long } } })).toBe(7);
    });
});

describe("the phone app beside browsers", () => {
    const browser: PairedDevice = {
        id: 1,
        name: "iPhone",
        kind: "browser",
        paired_at: 0,
        last_seen_at: null,
    };

    it("is told of only where one is among the devices", () => {
        expect(hasPhoneApp(null)).toBe(false);
        expect(hasPhoneApp([browser])).toBe(false);
        expect(hasPhoneApp([browser, { ...browser, id: 2, kind: "phone_app" }])).toBe(true);
        expect(revokingSaid("all", false)).not.toMatch(/phone app/i);
        expect(revokingSaid("all", true)).toMatch(/phone app/i);
        expect(revokingSaid("all", true)).toMatch(
            / asks to be paired again\. A phone app forgets /,
        );
        expect(pairBrowserLabel(false)).toBe("Pair a device");
    });

    it("has the phones in one list and the browsers in the other, and none in neither", () => {
        const phone: PairedDevice = { ...browser, id: 2, kind: "phone_app" };
        const all = [browser, phone];
        expect(devicesListed(all, "all")).toEqual(all);
        expect(devicesListed(all, "browsers")).toEqual([browser]);
        expect(devicesListed(all, "phones")).toEqual([phone]);
        for (const listed of ["all", "browsers", "phones"] as const) {
            expect(devicesListed(null, listed)).toBeNull();
        }
        expect(revokingSaid("phones", true)).toBe(
            "Revoking a phone shuts it out at once. The app forgets this Mac when it is next open. With notices on, Swarmed also sends it a last message, so that it usually does so while it is closed or locked too.",
        );
        expect(revokingSaid("browsers", false)).not.toMatch(/phone/);
    });

    it("is turned on only with remote access, and off at any time", () => {
        const first = "Turn remote access on first";
        expect(phoneSwitchLocked({ remote_access: false })).toBe(first);
        expect(phoneSwitchLocked({ remote_access: true })).toBeNull();
        expect(phoneSwitchLocked({ remote_access: false, remote_phone: true })).toBeNull();
    });

    it("is paired only with both on, and says which to turn on first", () => {
        expect(phonePairLocked({ remote_access: false, remote_phone: true })).toBe(
            "Turn remote access on first",
        );
        expect(phonePairLocked({ remote_access: true })).toBe("Turn the phone app on first");
        expect(phonePairLocked({ remote_access: true, remote_phone: true })).toBeNull();
    });

    it.each(["remote_push", "remote_keep_awake"] as const)(
        "has %s turned on only with both on, and off at any time, whatever the other is",
        (which) => {
            const other = which === "remote_push" ? "remote_keep_awake" : "remote_push";
            for (const remote_access of [false, true]) {
                for (const remote_phone of [false, true]) {
                    const settings = { remote_access, remote_phone, [other]: true };
                    expect(withPhonesLocked(settings, which)).toBe(phonePairLocked(settings));
                    const on = { ...settings, [which]: true };
                    expect(withPhonesLocked(on, which)).toBeNull();
                }
            }
        },
    );
});

describe("what a window elsewhere leaves to the Mac", () => {
    it("leaves nothing to the Mac in Swarmed's own window", () => {
        expect(leftToMac(undefined, "session_close")).toBe(false);
        expect(inertProps(undefined, "session_close")).toEqual({});
    });

    it("leaves to the Mac what it is not served", () => {
        const link = linkServing("session_send");
        expect(leftToMac(link, "session_close")).toBe(true);
        expect(inertProps(link, "session_close")).toEqual({
            disabled: true,
            title: ON_THE_MAC_TITLE,
        });
    });

    it("keeps what it is served", () => {
        const link = linkServing("session_send");
        expect(leftToMac(link, "session_send")).toBe(false);
        expect(inertProps(link, "session_send")).toEqual({});
    });

    it("says it is done on the Mac itself, never to open Swarmed there, which serve has none of", () => {
        expect(ON_THE_MAC_TITLE).toBe("Only on the Mac itself");
        expect(ON_THE_MAC).toBe("This is done only on the Mac itself.");
        for (const said of [ON_THE_MAC_TITLE, ON_THE_MAC]) {
            expect(said).not.toMatch(/open Swarmed/i);
        }
    });
});

describe("terminals and Claude Code's screens", () => {
    it("are shown in Swarmed's own window", () => {
        expect(shellsServed(undefined)).toBe(true);
    });

    it("are shown elsewhere only while the Mac serves terminals", () => {
        expect(shellsServed(linkServing("session_send"))).toBe(false);
        expect(shellsServed(linkServing("session_send", "terminal_open"))).toBe(true);
    });
});

describe("a pane on screen as a new link to the Mac is made", () => {
    it("asks for its picture again while it shows one, the Mac serving it", () => {
        const link = linkServing("browser_show", "device_show");
        expect(showsAgainOnLink(link, "browser_show", true)).toBe(true);
        expect(showsAgainOnLink(link, "device_show", true)).toBe(true);
    });

    it("asks for none while it shows none: the window hidden, or nothing drawn", () => {
        const link = linkServing("browser_show", "device_show");
        expect(showsAgainOnLink(link, "browser_show", false)).toBe(false);
        expect(showsAgainOnLink(link, "device_show", false)).toBe(false);
    });

    it("asks for none where the Mac does not serve it", () => {
        expect(showsAgainOnLink(linkServing("session_send"), "browser_show", true)).toBe(false);
    });

    it("asks again in Swarmed's own window, where a lag may have dropped what was said", () => {
        expect(showsAgainOnLink(undefined, "device_show", true)).toBe(true);
    });
});

describe("the switch for terminals and the task's browser", () => {
    it("turns them on only while remote access is on", () => {
        expect(shellSwitchLocked({ remote_access: true, remote_shell: false })).toBe(false);
        expect(shellSwitchLocked({ remote_access: false, remote_shell: false })).toBe(true);
    });

    it("turns them off at any time, so turning remote access on serves none at once", () => {
        expect(shellSwitchLocked({ remote_access: false, remote_shell: true })).toBe(false);
        expect(shellSwitchLocked({ remote_access: true, remote_shell: true })).toBe(false);
    });
});
