import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMockApi } from "../api/mock";
import type { PhoneStatus, Settings } from "../api/types";
import { drawnWords } from "../drawnWords";
import { SETTINGS_TABS, type SettingsPart, type SettingsTab, settingsParts } from "../settingsMenu";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { wordsFor } from "../wording";
import { CommandPaletteDialog } from "./CommandPaletteDialog";
import { SettingsDialog } from "./SettingsDialog";

// What Settings keep from one drawing to the next while they are open is part of what this is about.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

// What the parts hand to React is noted as they are drawn, which stands in for typing.
type Does = Record<string, unknown>;
const parts = vi.hoisted(() => ({ drawn: [] as { tag: unknown; does: Does }[] }));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.drawn.push({ tag, does });
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };

/** Whatever could tell of the phone app: its name, its rows, what reaches it and how it is paired. */
const OF_THE_PHONE_APP =
    /phone app|phones? reach|pair a browser|relay|iroh|n0\b|mac awake for|locked phone|googleapis/i;

const RELAYS = ["https://one.example/", "https://two.example/"];

const SHOWN: PhoneStatus = {
    shown: true,
    connection: "off",
    said: "How it stands.",
    relays: RELAYS.map((address) => ({ address, in_use: false })),
    relays_named: false,
    settings_file: "/data/settings.toml",
};

function drawn(part: typeof SettingsDialog): string {
    parts.drawn = [];
    return drawnAgain(createElement(part));
}

/** Types `text` into the box called `label` and says what is drawn then. */
function typed(part: typeof SettingsDialog, label: string, text: string): string {
    const box = parts.drawn.find(
        ({ tag, does }) =>
            tag === "input" && [does["aria-label"], does.placeholder].includes(label),
    );
    if (typeof box?.does.onChange !== "function") {
        throw new Error(`nothing drawn called ${label} takes typing`);
    }
    box.does.onChange({ target: { value: text } });
    return drawn(part);
}

/** `html` without what was typed itself, which the box holds and the palette offers to search for. */
const own = (html: string, text: string) =>
    text === "" ? html : html.replaceAll(`"${text}"`, "").replaceAll(`“${text}”`, "");

/** Settings opened anew on `tab`, at `part` where one is named, as they are drawn. */
function opened(tab: SettingsTab, part?: string): string {
    forgotten();
    initial.settingsTab = tab;
    initial.settingsParts = part === undefined ? {} : { [tab]: part };
    return drawn(SettingsDialog);
}

/** The names of the parts drawn across the top of the panel. */
const partsIn = (html: string) =>
    [...html.matchAll(/class="settings-part-tab"[^>]*>(.*?)<\/button>/g)].map(([, name]) => name);

/** The names of the rows drawn, in their order. */
const rows = (html: string) =>
    [...html.matchAll(/<p class="settings-label"[^>]*>(.*?)<\/p>/g)].map(([, name = ""]) => name);

/** The switch called `label`, as drawn. */
const switchOf = (label: string) =>
    parts.drawn.find(({ does }) => does.role === "switch" && does["aria-label"] === label)?.does;

let settings: Settings;

beforeEach(async () => {
    vi.stubGlobal("document", {
        activeElement: null,
        getElementById: () => null,
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
        querySelector: () => null,
        querySelectorAll: () => [],
    });
    settings = await createMockApi().settings();
    Object.assign(initial, { settings, settingsOpen: true, phone: null });
});
afterEach(() => {
    forgotten();
    Object.assign(initial, before);
    vi.unstubAllGlobals();
});

describe("keeping the Mac awake for its agents", () => {
    const LABEL = "Keep this Mac awake";
    const KEPT = {
        off: { keep_awake: false, keep_awake_while_working: false },
        working: { keep_awake: false, keep_awake_while_working: true },
        running: { keep_awake: true, keep_awake_while_working: false },
    };

    /** The choice as it is drawn with `kept` in the settings, and with nothing else on. */
    const drawnWith = (kept: Partial<Settings>) => {
        initial.settings = { ...settings, remote_access: false, ...kept };
        const html = opened("sessions", "general");
        const choice = parts.drawn.find(({ does }) => does.label === LABEL && "options" in does);
        return { html, choice: choice?.does ?? {} };
    };

    it("is off, and any of three can be chosen from any other", () => {
        const change = vi.fn(async () => undefined);
        initial.changeSettings = change;
        expect(drawnWith({}).choice.value).toBe("off");
        for (const [chosen, kept] of Object.entries(KEPT)) {
            const { value, options, onChange } = drawnWith(kept).choice;
            expect(value).toBe(chosen);
            expect(options).toEqual([
                ["off", "Off"],
                ["working", "While there is work"],
                ["running", "While Swarmed runs"],
            ]);
            if (typeof onChange !== "function") {
                throw new Error("the choice takes no press");
            }
            for (const [next, written] of Object.entries(KEPT)) {
                onChange(next);
                expect(change).toHaveBeenLastCalledWith(expect.anything(), written);
            }
        }
    });

    it("says that it holds on battery, that an hour follows, and what the lid does", () => {
        const said = drawnWords(drawnWith({}).html);
        for (const words of [
            "On battery too.",
            "While there is work includes the hour after it ends.",
            "With the lid closed it goes to sleep on battery, and may go on running on its power adapter.",
        ]) {
            expect(said).toContain(words);
        }
    });
});

describe("with default settings and no phone app paired", () => {
    const NOT_SHOWN: PhoneStatus = { ...SHOWN, shown: false };

    it.each([
        ["not read yet", null],
        ["read", NOT_SHOWN],
    ])("no tab of Settings holds anything of the phone app, its status %s", (_, phone) => {
        for (const remote_access of [false, true]) {
            Object.assign(initial, { phone, settings: { ...settings, remote_access } });
            const parts: Partial<Record<SettingsTab, readonly SettingsPart[]>> = {
                ...settingsParts(wordsFor("plain")),
            };
            for (const [tab] of SETTINGS_TABS) {
                // Each part there can be, one that is not there now among them.
                for (const [part] of parts[tab] ?? [["", ""]]) {
                    const html = opened(tab, part);
                    // Its panel is drawn, not only the menu beside it.
                    expect(html, tab).toMatch(/role="tabpanel"[^>]*><(section|div|p|h3)/);
                    expect(html, `${tab} ${part}`).not.toMatch(OF_THE_PHONE_APP);
                }
            }
        }
    });

    it("names the rows of Remote access as before, in no parts", () => {
        const html = opened("remote");
        expect(partsIn(html)).toEqual([]);
        expect(rows(html)).toEqual([
            "Remote access",
            "Terminals and the task&#x27;s browser",
            "Where it listens",
            "Pair a device",
            "Paired devices",
        ]);
    });

    it.each(["phone app", "pair", "relay"])("finds nothing of it for %j typed", (text) => {
        initial.phone = NOT_SHOWN;
        opened("remote");
        const found = typed(SettingsDialog, "Find a setting", text);
        expect(found).toContain("settings-found");
        expect(own(found, text)).not.toMatch(OF_THE_PHONE_APP);
    });

    it("lists nothing of it in the command palette", () => {
        Object.assign(initial, { paletteOpen: true, phone: NOT_SHOWN });
        drawn(CommandPaletteDialog);
        const box = parts.drawn.find(({ tag }) => tag === "input")?.does["aria-label"];
        for (const text of ["", "phone app", "pair", "relay"]) {
            const listed = typed(CommandPaletteDialog, String(box), text);
            expect(own(listed, text)).not.toMatch(OF_THE_PHONE_APP);
            // It does list settings: the row that pairs a browser is there by its old name.
            expect(listed.includes("Pair a device"), text).toBe(text === "pair");
        }
    });
});

describe("once the phone app is on or a phone is paired", () => {
    beforeEach(() => void Object.assign(initial, { phone: SHOWN }));

    it("has a part of its own beside the one for browsers", () => {
        const browsers = opened("remote");
        expect(partsIn(browsers)).toEqual(["General", "Phone app"]);
        expect(rows(browsers)).toEqual([
            "Remote access",
            "Terminals and the task&#x27;s browser",
            "Where it listens",
            "Pair a browser",
            "Paired browsers",
        ]);
        expect(rows(opened("remote", "phone"))).toEqual([
            "Phone app",
            "How phones reach this Mac",
            "Pair the phone app",
            "Notices on a locked phone",
            "Notices also while you use this Mac",
            "Keep this Mac awake for the phone app",
            "Paired phones",
        ]);
    });

    it("says in its part that remote access is off, where the switch for that is", () => {
        const said = "Turn it on under General.";
        const with_ = (remote_access: boolean) => {
            initial.settings = { ...settings, remote_access };
            return opened("remote", "phone");
        };
        expect(with_(false)).toContain(said);
        expect(with_(true)).not.toContain(said);
    });

    it("finds its rows by their names, in Settings and in the palette", () => {
        opened("appearance");
        expect(typed(SettingsDialog, "Find a setting", "pair the phone")).toContain(
            '<span class="settings-found-label">Pair the phone app</span>',
        );
        forgotten();
        initial.paletteOpen = true;
        drawn(CommandPaletteDialog);
        const box = parts.drawn.find(({ tag }) => tag === "input")?.does["aria-label"];
        const listed = typed(CommandPaletteDialog, String(box), "how phones reach");
        expect(drawnWords(listed)).toContain("How phones reach this Mac");
    });

    it("stays until Settings are opened again when nothing may show it any more", () => {
        opened("remote", "phone");
        initial.phone = { ...SHOWN, shown: false };
        expect(rows(drawn(SettingsDialog))).toContain("Phone app");
        expect(typed(SettingsDialog, "Find a setting", "phone app")).toContain(
            '<span class="settings-found-label">Phone app</span>',
        );
        initial.settingsOpen = false;
        expect(drawn(SettingsDialog)).toBe("");
        initial.settingsOpen = true;
        expect(drawn(SettingsDialog)).not.toMatch(OF_THE_PHONE_APP);
    });

    it("comes up in open Settings once it may be shown", () => {
        initial.phone = null;
        expect(opened("remote", "phone")).not.toMatch(OF_THE_PHONE_APP);
        initial.phone = SHOWN;
        expect(rows(drawn(SettingsDialog))).toContain("Phone app");
    });

    it.each([
        ["off", "off", "The phone app is off."],
        ["connecting", "connecting", "It connects."],
        ["relay", { relay: { relay: "https://r.example/" } }, "By the relay r.example"],
        ["no relay", { no_relay: { since: 1, why: "offline" } }, "None since Monday."],
        ["refused", { relay_refuses: { since: 1, relay: "r" } }, "Refused since Monday."],
        ["no key", { host_key: "locked" }, "The key is locked."],
        ["not open", { could_not_open: "port taken" }, "The port is taken."],
    ] satisfies [string, PhoneStatus["connection"], string][])(
        "says in the app's words how phones reach this Mac: %s",
        (_, connection, said) => {
            initial.phone = { ...SHOWN, connection, said };
            const html = opened("remote", "phone");
            const [, row = ""] = html.split("How phones reach this Mac");
            const busy = connection === "connecting";
            expect(row).toContain(`role="status" aria-busy="${busy}">${said}</p>`);
        },
    );

    /** The row on how phones reach this Mac, as drawn. */
    const reach = (html: string) =>
        html.split("How phones reach this Mac")[1]?.split('<p class="settings-label"')[0] ?? "";

    /** What stands at each relay in it, its mark and then its address. */
    const relays = (row: string) =>
        [...row.matchAll(/<li.*?data-in-use="(\w+)">(.*?)<\/span><span[^>]*>(.*?)<\/span>/g)].map(
            ([, on, mark, address]) => [on, mark, address],
        );

    it("lists the relays with a mark at the one in use, which has its room at each of them", () => {
        const at = (relay: string | null): PhoneStatus => ({
            ...SHOWN,
            relays: RELAYS.map((address) => ({ address, in_use: address === relay })),
        });
        initial.phone = at(null);
        const none = reach(opened("remote", "phone"));
        expect(relays(none)).toEqual(RELAYS.map((address) => ["false", "In use", address]));
        initial.phone = at("https://two.example/");
        const second = reach(drawn(SettingsDialog));
        expect(relays(second).map(([on]) => on)).toEqual(["false", "true"]);
        // Nothing but the mark's own state is another, so nothing can move.
        expect(second.replaceAll('"true"', '"false"')).toBe(none.replaceAll('"true"', '"false"'));
        expect(second).toContain("These are the default relays, run by n0.");
    });

    it("keeps the room the words once needed, as this Mac leaves a relay with a long address", () => {
        const long = `https://${"long.".repeat(30)}example/`;
        const room = (html: string) => /style="min-height:(\d+)lh" role="status"/.exec(html)?.[1];
        initial.phone = SHOWN;
        expect(room(opened("remote", "phone"))).toBe("4");
        initial.phone = { ...SHOWN, connection: { relay: { relay: long } } };
        const needed = room(opened("remote", "phone"));
        expect(Number(needed)).toBeGreaterThan(4);
        initial.phone = { ...SHOWN, connection: { relay: { relay: RELAYS[0] ?? "" } } };
        expect(room(drawn(SettingsDialog))).toBe(needed);
    });

    it("lists none where none can be used, and says where they are named all the same", () => {
        initial.phone = { ...SHOWN, relays: [], relays_named: true };
        const row = reach(opened("remote", "phone"));
        expect(relays(row)).toEqual([]);
        expect(row).toContain("remote_relays in /data/settings.toml");
    });

    it("turns it on only with remote access, off at any time, and pairs only with both", () => {
        const stands = (remote_access: boolean, remote_phone: boolean) => {
            initial.settings = { ...settings, remote_access, remote_phone };
            opened("remote", "phone");
            const pair = parts.drawn.find(
                ({ tag, does }) => tag === "button" && does.children === "Pair the phone app",
            );
            const { disabled, title } = switchOf("Phone app") ?? {};
            return { locked: [disabled, title], pair: [pair?.does.disabled, pair?.does.title] };
        };
        const free = [false, undefined];
        const remoteFirst = [true, "Turn remote access on first"];
        const phoneFirst = [true, "Turn the phone app on first"];
        expect(stands(false, false)).toEqual({ locked: remoteFirst, pair: remoteFirst });
        expect(stands(false, true)).toEqual({ locked: free, pair: remoteFirst });
        expect(stands(true, false)).toEqual({ locked: free, pair: phoneFirst });
        expect(stands(true, true)).toEqual({ locked: free, pair: free });
    });

    it.each([
        ["remote_push", "Notices on a locked phone"],
        ["remote_keep_awake", "Keep this Mac awake for the phone app"],
    ] as const)("has %s off, turned on only with both on, and off at any time", (which, label) => {
        const change = vi.fn(async () => undefined);
        initial.changeSettings = change;
        const drawnWith = (stands: Partial<Settings>) => {
            initial.settings = { ...settings, ...stands };
            opened("remote", "phone");
            const { checked, disabled, title, onChange } =
                parts.drawn.find(({ does }) => does.label === label && "checked" in does)?.does ??
                {};
            return { stands: [checked, disabled, title], onChange };
        };
        const both = { remote_access: true, remote_phone: true };
        const remoteFirst = [false, true, "Turn remote access on first"];
        expect(drawnWith({ ...both, remote_access: false }).stands).toEqual(remoteFirst);
        const phoneFirst = [false, true, "Turn the phone app on first"];
        expect(drawnWith({ ...both, remote_phone: false }).stands).toEqual(phoneFirst);
        expect(drawnWith(both).stands).toEqual([false, false, undefined]);
        const left = { remote_access: false, remote_phone: false, [which]: true };
        expect(drawnWith(left).stands).toEqual([true, false, undefined]);

        const pressed = (stands: Partial<Settings>, on: boolean) => {
            const { onChange } = drawnWith(stands);
            if (typeof onChange !== "function") {
                throw new Error("the switch takes no press");
            }
            onChange(on);
            expect(change).toHaveBeenLastCalledWith(expect.anything(), { [which]: on });
        };
        pressed(both, true);
        pressed({ ...both, [which]: true }, false);
    });

    it("says of keeping the Mac awake for it that it is awake anyway, only while it is", () => {
        const said = (kept: Partial<Settings>) => {
            initial.settings = { ...settings, ...kept };
            const [, when] =
                /cannot turn it on\. ([^.]*) it stays awake whatever this is/.exec(
                    drawnWords(opened("remote", "phone")),
                ) ?? [];
            return when;
        };
        expect(said({})).toBeUndefined();
        expect(said({ keep_awake: true })).toBe("For as long as Swarmed runs");
        expect(said({ keep_awake_while_working: true })).toBe(
            "While there is work, and for an hour after,",
        );
    });

    it("says what of notices goes to Google and what the phone may show, and what is not sent", () => {
        const [, from = ""] = opened("remote", "phone").split(
            'settings-label">Notices on a locked phone',
        );
        const row = from.slice(0, from.indexOf("Notices also while you use this Mac"));
        const said = drawnWords(row).replaceAll("&#x27;", "'");
        for (const words of [
            "also while the app is closed or locked: one that needs you, stopped with an error, or finished. Each phone turns it on in the app too.",
            "Notices go to Google's push service, fcm.googleapis.com, and nowhere else.",
            "Google cannot read them. It learns that the phone has the app, this Mac's IP address, a key that stands for this Mac, when a notice is sent, and whether it is urgent.",
            "An agent may have chosen such a name. Nothing else that an agent said is in it, nor which tool it asks about.",
            "is called by the beginning of your first message.",
            "The phone may show those names while it is locked",
            "What is quiet, off, muted or snoozed here is not sent",
            "While you use this Mac, they wait.",
            "While this Mac sleeps, nothing is sent.",
            "Agents cannot turn it on.",
        ]) {
            expect(said).toContain(words);
        }
    });

    it.each([
        ["nothing that it needs is on", { remote_access: false, remote_phone: false }, false],
        [
            "the notices are on",
            { remote_access: true, remote_phone: true, remote_push: true },
            false,
        ],
        ["it is on", { remote_access: false, remote_push_always: true }, true],
    ])("can have notices go also while the Mac is used where %s", (_, stands, on) => {
        const change = vi.fn(async () => undefined);
        initial.changeSettings = change;
        initial.settings = { ...settings, ...stands };
        opened("remote", "phone");
        const label = "Notices also while you use this Mac";
        const { checked, disabled, onChange } =
            parts.drawn.find(({ does }) => does.label === label && "checked" in does)?.does ?? {};
        expect([checked, disabled]).toEqual([on, undefined]);
        (onChange as (on: boolean) => void)(!on);
        expect(change).toHaveBeenLastCalledWith(expect.anything(), { remote_push_always: !on });
    });

    it("says until when a notice waits while the Mac is used", () => {
        const [, row = ""] = opened("remote", "phone").split(
            'settings-label">Notices also while you use this Mac',
        );
        expect(drawnWords(row)).toContain(
            "Off, a notice waits until this Mac is locked or untouched for two minutes, as long as Swarmed is open here. On, each goes about five seconds after something changed. Agents cannot turn it on.",
        );
    });

    it("says when the Mac still sleeps, with the lid closed among it", () => {
        const [, row = ""] = opened("remote", "phone").split('settings-label">Keep this Mac awake');
        const said = drawnWords(row);
        expect(said).toContain("while remote access and the phone app are on, a phone is paired");
        expect(said).toContain("On battery it sleeps as ever.");
        expect(said).toMatch(/With the lid closed it /);
        expect(said).toContain("Agents cannot turn it on.");
    });
});
