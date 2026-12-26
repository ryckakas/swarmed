import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMockApi } from "../api/mock";
import type { PhoneStatus, Settings } from "../api/types";
import { drawnWords } from "../drawnWords";
import { SETTINGS_TABS, type SettingsTab } from "../settingsMenu";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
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
const OF_THE_PHONE_APP = /phone app|phones? reach|pair a browser|relay|iroh|n0\b|mac awake/i;

const SHOWN: PhoneStatus = { shown: true, connection: "off", said: "How it stands." };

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

/** Settings opened anew on `tab`, as they are drawn. */
function opened(tab: SettingsTab): string {
    forgotten();
    initial.settingsTab = tab;
    return drawn(SettingsDialog);
}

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

describe("with default settings and no phone app paired", () => {
    const NOT_SHOWN: PhoneStatus = { ...SHOWN, shown: false };

    it.each([
        ["not read yet", null],
        ["read", NOT_SHOWN],
    ])("no tab of Settings holds anything of the phone app, its status %s", (_, phone) => {
        for (const remote_access of [false, true]) {
            Object.assign(initial, { phone, settings: { ...settings, remote_access } });
            for (const [tab] of SETTINGS_TABS) {
                const html = opened(tab);
                // Its panel is drawn, not only the menu beside it.
                expect(html, tab).toMatch(/role="tabpanel"[^>]*><(section|div|p|h3)/);
                expect(html, tab).not.toMatch(OF_THE_PHONE_APP);
            }
        }
    });

    it("names the rows of Remote access as before", () => {
        expect(rows(opened("remote"))).toEqual([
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

    it("has its rows among the others, in their order", () => {
        expect(rows(opened("remote"))).toEqual([
            "Remote access",
            "Terminals and the task&#x27;s browser",
            "Phone app",
            "Where it listens",
            "How phones reach this Mac",
            "Pair a browser",
            "Pair the phone app",
            "Keep this Mac awake for the phone app",
            "Paired devices",
        ]);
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
        opened("remote");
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
        expect(opened("remote")).not.toMatch(OF_THE_PHONE_APP);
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
            initial.phone = { shown: true, connection, said };
            const html = opened("remote");
            const [, row = ""] = html.split("How phones reach this Mac");
            const busy = connection === "connecting";
            expect(row).toContain(`role="status" aria-busy="${busy}">${said}</p>`);
        },
    );

    it("turns it on only with remote access, off at any time, and pairs only with both", () => {
        const stands = (remote_access: boolean, remote_phone: boolean) => {
            initial.settings = { ...settings, remote_access, remote_phone };
            opened("remote");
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

    it("has the Mac kept awake only with both on, and lets that be turned off at any time", () => {
        const change = vi.fn(async () => undefined);
        initial.changeSettings = change;
        const awake = (stands: Partial<Settings>) => {
            initial.settings = { ...settings, ...stands };
            opened("remote");
            const { checked, disabled, title, onChange } =
                parts.drawn.find(
                    ({ does }) =>
                        does.label === "Keep this Mac awake for the phone app" && "checked" in does,
                )?.does ?? {};
            return { stands: [checked, disabled, title], onChange };
        };
        const both = { remote_access: true, remote_phone: true };
        const remoteFirst = [false, true, "Turn remote access on first"];
        expect(awake({ ...both, remote_access: false }).stands).toEqual(remoteFirst);
        const phoneFirst = [false, true, "Turn the phone app on first"];
        expect(awake({ ...both, remote_phone: false }).stands).toEqual(phoneFirst);
        expect(awake(both).stands).toEqual([false, false, undefined]);
        const left = { remote_access: false, remote_phone: false, remote_keep_awake: true };
        expect(awake(left).stands).toEqual([true, false, undefined]);

        const { onChange } = awake(both);
        if (typeof onChange !== "function") {
            throw new Error("the switch takes no press");
        }
        onChange(true);
        expect(change).toHaveBeenCalledWith(expect.anything(), { remote_keep_awake: true });
    });

    it("says when the Mac still sleeps, with the lid closed among it", () => {
        const [, row = ""] = opened("remote").split('settings-label">Keep this Mac awake');
        const said = drawnWords(row);
        expect(said).toContain("while remote access and the phone app are on, a phone is paired");
        expect(said).toContain("On battery it sleeps as ever.");
        expect(said).toMatch(/With the lid closed it /);
        expect(said).toContain("Agents cannot turn it on.");
    });
});
