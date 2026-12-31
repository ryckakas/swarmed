import { describe, expect, it } from "vitest";
import {
    agentPart,
    findSettings,
    menuGroups,
    placeLabel,
    remoteParts,
    SETTINGS_TABS,
    settingsIndex,
    settingsParts,
    shownPart,
    shownTabs,
    tabKeys,
    tabLabel,
    usageParts,
} from "./settingsMenu";
import { wordsFor } from "./wording";

const colony = wordsFor("colony");
const plain = wordsFor("plain");

describe("shownTabs", () => {
    it("leaves the swarm dictionary out of the plain style only", () => {
        expect(shownTabs("plain")).not.toContain("dictionary");
        expect(shownTabs("colony")).toContain("dictionary");
        expect(shownTabs("swarm")).toHaveLength(SETTINGS_TABS.length);
    });
});

describe("tabKeys", () => {
    it("lists the keys that move between the tabs, as the shortcuts list writes them", () => {
        expect(tabKeys()).toEqual([{ keys: ["↑↓"], does: "move between tabs" }]);
    });
});

describe("tabLabel", () => {
    it("names the tabs in the style's words", () => {
        expect(tabLabel("sessions", colony)).toBe("Spawns");
        expect(tabLabel("agents", colony)).toBe("Species");
        expect(tabLabel("rules", colony)).toBe("Hive law");
        expect(tabLabel("mcp", colony)).toBe("Symbionts");
        expect(tabLabel("shortcuts", colony)).toBe("Reflexes");
        expect(tabLabel("about", colony)).toBe("About the hive");
    });

    it("keeps the plain names where a style has no word of its own", () => {
        expect(tabLabel("sessions", plain)).toBe("Sessions");
        expect(tabLabel("usage", colony)).toBe("Storage and activity");
        expect(tabLabel("about", plain)).toBe("About Swarmed");
    });
});

describe("menuGroups", () => {
    it("lists every shown tab once, in groups with the style's headings, About apart", () => {
        const groups = menuGroups("colony", colony);
        expect(groups.map((group) => group.heading)).toEqual([
            "Look",
            "The swarm",
            "This machine",
            null,
        ]);
        const tabs = groups.flatMap((group) => group.tabs.map((tab) => tab.id));
        expect(tabs).toEqual(shownTabs("colony"));
        expect(groups.at(-1)?.tabs.map((tab) => tab.id)).toEqual(["about"]);
    });

    it("drops the dictionary from the first group in the plain style", () => {
        const look = menuGroups("plain", plain)[0];
        expect(look?.tabs.map((tab) => tab.label)).toEqual([
            "Appearance",
            "Status line",
            "Keyboard shortcuts",
        ]);
    });
});

describe("the parts of a tab", () => {
    it("have ids of their own and names, in each style's words", () => {
        for (const words of [plain, colony, wordsFor("swarm")]) {
            for (const [tab, parts] of Object.entries(settingsParts(words))) {
                expect(new Set(parts.map(([id]) => id)).size, tab).toBe(parts.length);
                expect(new Set(parts.map(([, label]) => label)).size, tab).toBe(parts.length);
            }
        }
        expect(settingsParts(plain).sessions.map(([, label]) => label)).toEqual([
            "General",
            "Conversation",
            "Roles",
            "Notifications",
            "Finished tasks",
            "Pull requests",
            "Browser",
            "Devices",
        ]);
    });

    it("show the one chosen while it is there, else the first", () => {
        const parts = settingsParts(plain).sessions;
        expect(shownPart(undefined, parts)).toBe("general");
        expect(shownPart("devices", parts)).toBe("devices");
        expect(shownPart("gone", parts)).toBe("general");
        expect(shownPart("any", [])).toBeUndefined();
    });

    it("hold Cost and the activity only once there are figures for them", () => {
        const none = usageParts(colony, { cost: false, activity: false });
        expect(none.map(([id]) => id)).toEqual(["warnings", "disk", "cleanup"]);
        const all = usageParts(colony, { cost: true, activity: true });
        expect(all.map(([, label]) => label)).toEqual([
            "Hunger",
            "Cost",
            "Hive activity",
            "On disk",
            "Clean up",
        ]);
        const some = usageParts(plain, { cost: false, activity: true });
        expect(shownPart("cost", some)).toBe("warnings");
        expect(shownPart("activity", some)).toBe("activity");
    });

    it("have the phone app's under Remote access only while Settings shows it", () => {
        expect(remoteParts(plain, false).map(([id]) => id)).toEqual(["general"]);
        expect(remoteParts(plain, true)).toEqual([
            ["general", "General"],
            ["phone", "Phone app"],
        ]);
    });
});

describe("the updates of agents", () => {
    const entries = settingsIndex(plain, "plain", false);

    it("are found under Agents, in a part of their own after the guides", () => {
        expect(settingsParts(plain).agents).toEqual([
            ["guides", "Pull request guides"],
            ["updates", "Updates"],
        ]);
        for (const typed of ["automatic agent", "homebrew", "agents › updates", "new models"]) {
            const [found] = findSettings(entries, typed, plain);
            expect(found, typed).toMatchObject({
                tab: "agents",
                part: "updates",
                label: "Automatic agent updates",
            });
        }
        const [named] = findSettings(
            settingsIndex(colony, "colony", false),
            "automatic species updates",
            colony,
        );
        expect(named && placeLabel(named, colony)).toBe("Species › Updates");
    });
});

describe("findSettings", () => {
    const entries = settingsIndex(colony, "colony", false);

    it("finds nothing for nothing typed", () => {
        expect(findSettings(entries, "  ", colony)).toEqual([]);
    });

    it("puts settings named so first, then those whose tab is, then by what they do", () => {
        const found = findSettings(entries, "size", colony);
        expect(found[0]?.label).toBe("Text size");
        expect(found.map((entry) => entry.label)).toContain("On disk");
    });

    it("finds a setting by its tab's name in the style's words", () => {
        const found = findSettings(entries, "spawns", colony);
        expect(found.every((entry) => entry.tab === "sessions")).toBe(true);
        expect(found.length).toBeGreaterThan(5);
    });

    it("finds voice input by what people call it", () => {
        for (const words of ["dictation", "microphone", "voice"]) {
            const [found] = findSettings(entries, words, colony);
            expect(found, words).toMatchObject({ tab: "sessions", label: "Voice input" });
        }
    });

    it("finds Claude Code's accounts under Agents, by what people call them", () => {
        for (const words of ["accounts", "subscription", "sign-ins"]) {
            const [found] = findSettings(entries, words, colony);
            expect(found, words).toMatchObject({
                tab: "agents",
                part: agentPart("claude"),
                label: "Accounts",
            });
        }
    });

    it("finds the menu bar icon under Appearance, by its name and by what people call it", () => {
        for (const words of ["menu bar icon", "tray", "status bar"]) {
            const [found] = findSettings(entries, words, colony);
            expect(found, words).toMatchObject({ tab: "appearance", label: "Menu bar icon" });
        }
    });

    it("finds sending pull request news by itself where it is, under Finished tasks", () => {
        const [found] = findSettings(entries, "failed checks", colony);
        expect(found).toMatchObject({ tab: "sessions", label: "Send failures and reviews" });
        const plainEntries = settingsIndex(plain, "plain", false);
        const labels = plainEntries.map((entry) => entry.label);
        expect(labels.indexOf("Send failures and reviews")).toBe(
            labels.indexOf("Finished tasks") + 1,
        );
        const pulls = findSettings(plainEntries, "pull request", plain);
        expect(pulls.map((entry) => entry.label)).toContain("Send failures and reviews");
    });

    it("finds having agents push their fixes, right under sending the failures", () => {
        const plainEntries = settingsIndex(plain, "plain", false);
        const labels = plainEntries.map((entry) => entry.label);
        expect(labels.indexOf("Push the fixes")).toBe(
            labels.indexOf("Send failures and reviews") + 1,
        );
        for (const typed of ["push", "commit", "failed checks", "pull request"]) {
            const found = findSettings(plainEntries, typed, plain);
            expect(found.map((entry) => entry.label)).toContain("Push the fixes");
        }
        const [first] = findSettings(entries, "push the fixes", colony);
        expect(first).toMatchObject({ tab: "sessions", label: "Push the fixes" });
    });

    it("finds each kind of notice, the sound and the muted repositories under Sessions", () => {
        const [finished] = findSettings(entries, "checks passed", colony);
        expect(finished).toMatchObject({ tab: "sessions", label: "Checks passed" });
        const [sound] = findSettings(entries, "sound", colony);
        expect(sound).toMatchObject({ tab: "sessions", label: "Notification sound" });
        const [muted] = findSettings(entries, "mute", colony);
        expect(muted).toMatchObject({
            tab: "sessions",
            label: `Muted ${colony.terms.repositories}`,
        });
        const notices = findSettings(entries, "notification", colony);
        expect(notices.map((entry) => entry.label)).toEqual(
            expect.arrayContaining(["Needs you", "Paused by itself", "Send notifications"]),
        );
    });

    it("finds asking before agents open a new site, the local network and the lists", () => {
        const [asking] = findSettings(entries, "allowlist", colony);
        expect(asking).toMatchObject({
            tab: "sessions",
            label: `Ask before ${colony.terms.agents} open a new site`,
        });
        const [workers] = findSettings(entries, "service worker", colony);
        expect(workers).toEqual(asking);
        const [local] = findSettings(entries, "local network", colony);
        expect(local).toMatchObject({ tab: "sessions", label: "Sites on your local network" });
        const [lists] = findSettings(entries, "allowed and refused", colony);
        expect(lists).toMatchObject({ tab: "sessions", label: "Allowed and refused sites" });
    });

    it("knows each setting of a tab with parts by one of them", () => {
        const parts: Record<string, readonly (readonly [string, string])[]> = settingsParts(plain);
        const all = settingsIndex(plain, "plain", true);
        const claude = agentPart("claude");
        const lost = all.filter(({ tab, part }) => {
            const known = part === claude || parts[tab]?.some(([id]) => id === part);
            return part !== undefined && !known;
        });
        expect(lost).toEqual([]);
        // Only a tab as a whole, known by its own name, is in none.
        const unplaced = all.filter(({ tab, part }) => part === undefined && tab in parts);
        expect(unplaced.filter(({ tab, label }) => label !== tabLabel(tab, plain))).toEqual([]);
    });

    it("finds settings by their part's name, and says where they are", () => {
        const found = findSettings(settingsIndex(plain, "plain", false), "devices", plain);
        expect(found.map((entry) => entry.label)).toContain("Devices");
        const [workers] = findSettings(entries, "workers per", colony);
        expect(workers && placeLabel(workers, plain)).toBe("Sessions › Roles");
        const [status] = findSettings(entries, "custom script", colony);
        expect(status && placeLabel(status, plain)).toBe("Status line");
    });

    it("says which part of Storage and activity a setting is in", () => {
        const [found] = findSettings(entries, "continue after", colony);
        expect(found).toMatchObject({ tab: "usage", part: "warnings" });
        const [switched] = findSettings(entries, "another account", colony);
        expect(switched).toMatchObject({ label: "Switch account after a limit", tab: "usage" });
    });

    it("leaves out the dictionary where its tab is not shown", () => {
        const plainEntries = settingsIndex(plain, "plain", false);
        expect(findSettings(plainEntries, "dictionary", plain)).toEqual([]);
        expect(findSettings(entries, "dictionary", colony)).toHaveLength(1);
    });
});

describe("the phone app's settings", () => {
    const NAMED = [
        "Phone app",
        "How phones reach this Mac",
        "Pair the phone app",
        "Notices on a locked phone",
        "Notices also while you use this Mac",
        "Keep this Mac awake for the phone app",
    ];
    const remote = (phoneApp: boolean) =>
        settingsIndex(plain, "plain", phoneApp).filter((entry) => entry.tab === "remote");

    it("are not among those to be found by default, not even in what one is for", () => {
        const labels = remote(false).map((entry) => entry.label);
        expect(labels).toContain("Pair a device");
        for (const entry of settingsIndex(plain, "plain", false)) {
            expect(NAMED).not.toContain(entry.label);
            expect(`${entry.label} ${entry.hint}`).not.toMatch(/phone app|relay|iroh/i);
        }
    });

    it("are found by the names of their rows once they are shown", () => {
        const labels = remote(true).map((entry) => entry.label);
        expect(labels).toEqual(expect.arrayContaining([...NAMED, "Pair a browser"]));
        expect(labels).not.toContain("Pair a device");
        const found = findSettings(settingsIndex(plain, "plain", true), "relay", plain);
        expect(found.map((entry) => entry.label)).toEqual(NAMED.slice(0, 2));
        const sleeps = findSettings(settingsIndex(plain, "plain", true), "sleep", plain);
        expect(sleeps.map((entry) => entry.label)).toEqual(["Keep this Mac awake", NAMED[5]]);
        const locked = findSettings(settingsIndex(plain, "plain", true), "locked phone", plain);
        expect(locked.map((entry) => entry.label)).toEqual(NAMED.slice(3, 4));
        for (const typed of ["remote_relays", "own relays", "n0"]) {
            const relays = findSettings(settingsIndex(plain, "plain", true), typed, plain);
            expect(
                relays.map((entry) => entry.label),
                typed,
            ).toEqual(NAMED.slice(1, 2));
        }
    });
});
