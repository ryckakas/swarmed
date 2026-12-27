// The settings' menu: its tabs by group in the style's words, the parts of Storage and activity,
// and what "Find a setting" looks through. Pure, so it can be tested.

import type { Style } from "./api/types";
import { askSitesLabel, LOCAL_NETWORK_LABEL, SITE_LISTS_LABEL } from "./browserSites";
import { NOTICE_KINDS } from "./components/options";
import { type KeyHint, keyCaps } from "./hotkeys";
import { PHONE_LABELS, pairBrowserLabel } from "./remoteAccess";
import { capitalized, type Words } from "./wording";

/**
 * The parts the settings are divided into, in the order their tabs are listed, each with its
 * plain name and the group it is listed under: how the app looks, the work, this machine, and
 * About apart at the end.
 */
export const SETTINGS_TABS = [
    ["appearance", "Appearance", "look"],
    ["status", "Status line", "look"],
    ["shortcuts", "Keyboard shortcuts", "look"],
    // Only in the swarm's styles: the plain words need no dictionary.
    ["dictionary", "Swarm dictionary", "look"],
    ["sessions", "Sessions", "work"],
    ["agents", "Agents", "work"],
    ["skills", "Skills", "work"],
    ["prompts", "Prompts", "work"],
    ["actions", "Actions", "work"],
    ["rules", "Rules", "work"],
    ["mcp", "MCP servers", "machine"],
    ["terminal", "Terminal", "machine"],
    ["keys", "API keys", "machine"],
    ["remote", "Remote access", "machine"],
    ["usage", "Storage and activity", "machine"],
    ["about", "About", "end"],
] as const;

export type SettingsTab = (typeof SETTINGS_TABS)[number][0];

/** The groups the tabs are listed under, in order; `end` stands apart, under the others. */
export type MenuGroupId = (typeof SETTINGS_TABS)[number][2];

/** The parts of Storage and activity, each a tab of its own under the settings' tab. */
export type UsageTab = "warnings" | "cost" | "activity" | "disk" | "cleanup";

/** The tabs there are in a style: the swarm dictionary only where there are swarm words. */
export function shownTabs(style: Style | undefined): SettingsTab[] {
    return SETTINGS_TABS.map(([id]) => id).filter((id) => id !== "dictionary" || style !== "plain");
}

/** The keys the line under the menu lists, written as the shortcuts list writes keys. */
export function tabKeys(): KeyHint[] {
    return [
        {
            keys: [[...keyCaps("arrowup"), ...keyCaps("arrowdown")].join("")],
            does: "move between tabs",
        },
    ];
}

/** A tab's name: the style's own where it has one. */
export function tabLabel(tab: SettingsTab, words: Words): string {
    const { terms } = words;
    const named: Partial<Record<SettingsTab, string>> = {
        shortcuts: words.shortcuts,
        sessions: capitalized(words.sessions),
        agents: capitalized(terms.agents),
        skills: capitalized(terms.skills),
        prompts: capitalized(terms.prompts),
        actions: words.actions,
        rules: capitalized(terms.rules),
        mcp: capitalized(terms.mcpServers),
        about: words.about,
    };
    return named[tab] ?? SETTINGS_TABS.find(([id]) => id === tab)?.[1] ?? tab;
}

/** One group of the menu: its heading, `null` for the one apart at the end, and its tabs. */
export interface MenuGroup {
    id: MenuGroupId;
    heading: string | null;
    tabs: { id: SettingsTab; label: string }[];
}

/** The menu as it is drawn: the groups in order, each with the tabs a style shows. */
export function menuGroups(style: Style | undefined, words: Words): MenuGroup[] {
    const shown = shownTabs(style);
    const headings: Record<MenuGroupId, string | null> = {
        ...words.settingsGroups,
        end: null,
    };
    const ids: MenuGroupId[] = ["look", "work", "machine", "end"];
    return ids.map((id) => ({
        id,
        heading: headings[id],
        tabs: SETTINGS_TABS.filter(([tab, , group]) => group === id && shown.includes(tab)).map(
            ([tab]) => ({ id: tab, label: tabLabel(tab, words) }),
        ),
    }));
}

/**
 * The parts of Storage and activity there are: Cost and the activity only once there are
 * figures for them, as before they were tabs of their own.
 */
export function usageTabs(
    words: Words,
    has: { cost: boolean; activity: boolean },
): [UsageTab, string][] {
    const all: [UsageTab, string, boolean][] = [
        ["warnings", words.usage, true],
        ["cost", "Cost", has.cost],
        ["activity", words.activityTitle, has.activity],
        ["disk", "On disk", true],
        ["cleanup", "Clean up", true],
    ];
    return all.filter(([, , shown]) => shown).map(([id, label]) => [id, label]);
}

/** The part shown: the one chosen while it is there, else the first. */
export function shownUsageTab(chosen: UsageTab, tabs: [UsageTab, string][]): UsageTab {
    return tabs.some(([id]) => id === chosen) ? chosen : "warnings";
}

/**
 * One setting as "Find a setting" knows it: the tab it is in (and the part, in Storage and
 * activity), the name it is shown under there, and words that say what it is for.
 */
export interface SettingEntry {
    tab: SettingsTab;
    usageTab?: UsageTab;
    label: string;
    hint: string;
}

/**
 * Every setting "Find a setting" can find, by the name each panel shows it under, so that a
 * result can be scrolled to. A panel that names a setting anew has its line here changed too.
 * What there is of the phone app is among them only while Settings shows it (`phoneApp`).
 */
export function settingsIndex(
    words: Words,
    style: Style | undefined,
    phoneApp: boolean,
): SettingEntry[] {
    const shown = shownTabs(style);
    return [
        ...lookEntries(words),
        ...workEntries(words),
        ...machineEntries(words),
        ...remoteEntries(phoneApp),
        ...usageEntries(words),
        { tab: "about" as const, label: words.about, hint: "version, what Swarmed is" },
        { tab: "about" as const, label: words.update.automatic, hint: "updates, new version" },
    ].filter((entry) => shown.includes(entry.tab));
}

function lookEntries(words: Words): SettingEntry[] {
    return [
        { tab: "appearance", label: "Colours", hint: "light or dark, theme, as the system is" },
        { tab: "appearance", label: "Palette", hint: "colours, a dark and a light form" },
        { tab: "appearance", label: "Icons and words", hint: "style, swarm, eggs, plain words" },
        { tab: "appearance", label: "Text size", hint: "font size, larger, smaller" },
        { tab: "appearance", label: "Layout", hint: "classic, senior, custom, spacing, JSON" },
        {
            tab: "appearance",
            label: "Menu bar icon",
            hint: "tray, status bar, what waits, what runs, count, macOS",
        },
        { tab: "appearance", label: "Your stylesheet", hint: "style.css, CSS of your own" },
        { tab: "status", label: "Status line", hint: "the line under the message box, pieces" },
        { tab: "status", label: "Custom script", hint: "a script decides the status line" },
        { tab: "shortcuts", label: words.shortcuts, hint: "keyboard shortcuts, keys" },
        { tab: "dictionary", label: "Swarm dictionary", hint: "what the swarm's words mean" },
    ];
}

function workEntries(words: Words): SettingEntry[] {
    const { terms } = words;
    return [
        { tab: "sessions", label: "Editor", hint: "open in editor, VS Code, Zed" },
        { tab: "sessions", label: "Terminal application", hint: "open in Terminal, iTerm" },
        { tab: "sessions", label: "Branch prefix", hint: `what a new ${terms.branch} starts with` },
        { tab: "sessions", label: "New sessions start in", hint: "supervision, auto, plan mode" },
        { tab: "sessions", label: "Workers per session", hint: "how many may work for one" },
        { tab: "sessions", label: "Tool calls", hint: "all, folded, hidden" },
        { tab: "sessions", label: "Turn end lines", hint: "how long a turn took, cost" },
        { tab: "sessions", label: "Math", hint: "formulas, TeX, dollars" },
        { tab: "sessions", label: "Name new sessions", hint: "titles, named automatically" },
        ...notificationEntries(words),
        {
            tab: "sessions",
            label: "Voice input",
            hint: "dictation, microphone, speak, talk, language",
        },
        { tab: "sessions", label: "Snooze times", hint: "morning, evening, hour" },
        { tab: "sessions", label: "HTML views", hint: "interactive views from agents" },
        { tab: "sessions", label: "claude.ai artifacts", hint: "Artifact tools, publish" },
        {
            tab: "sessions",
            label: "Role defaults",
            hint: `${words.roleMenu}, caste, role, model, effort, Starts in, plan mode, auto mode`,
        },
        {
            tab: "sessions",
            label: `Finished ${terms.tasks}`,
            hint: "put away, merged, idle, remove",
        },
        {
            tab: "sessions",
            label: "Send failures and reviews",
            hint: `${terms.pullRequest}, failed checks, conflicts, comments, fix by itself`,
        },
        {
            tab: "sessions",
            label: "Push the fixes",
            hint: `${terms.pullRequest}, push, commit, failed checks, conflicts, reviews, GitHub`,
        },
        { tab: "sessions", label: "Browser", hint: "Chrome, program, pane, window" },
        {
            tab: "sessions",
            label: askSitesLabel(words),
            hint: "browser, sites, allow, refuse, ask first, allowlist, navigation, service workers",
        },
        {
            tab: "sessions",
            label: LOCAL_NETWORK_LABEL,
            hint: "browser, sites, LAN, router, 192.168, ask, allow",
        },
        {
            tab: "sessions",
            label: SITE_LISTS_LABEL,
            hint: "browser, sites, hosts, allowlist, blocklist, remove, add",
        },
        { tab: "agents", label: capitalized(terms.agents), hint: "Claude Code, Codex, install" },
        {
            tab: "agents",
            label: `${capitalized(terms.pullRequest)} guides`,
            hint: "guided reading of a diff",
        },
        { tab: "agents", label: `Naming ${terms.model}`, hint: "titles, names" },
        {
            tab: "agents",
            label: `Side question ${terms.model}`,
            hint: "/btw, ask on the side",
        },
        {
            tab: "agents",
            label: "Accounts",
            hint: "Claude Code sign-ins, work, personal, subscription, CLAUDE_CONFIG_DIR, default",
        },
        { tab: "skills", label: capitalized(terms.skills), hint: "instructions for agents" },
        { tab: "prompts", label: capitalized(terms.prompts), hint: "saved prompts, slash" },
        { tab: "actions", label: words.actions, hint: "buttons of your own, commands" },
        { tab: "rules", label: capitalized(terms.rules), hint: "rules for every agent" },
    ];
}

/**
 * Notifications, in the Sessions tab: the part itself, its switch, each kind of notice by its
 * name, the sound and the repositories muted.
 */
function notificationEntries(words: Words): SettingEntry[] {
    const { repositories } = words.terms;
    return [
        {
            tab: "sessions",
            label: "Notifications",
            hint: "tell me when it needs me, finishes, sound, quiet, banner",
        },
        { tab: "sessions", label: "Send notifications", hint: "notify at all, on, off" },
        ...NOTICE_KINDS.map(
            ([, label, hint]): SettingEntry => ({
                tab: "sessions",
                label,
                hint: `notification, sound, quiet, off: ${hint}`,
            }),
        ),
        {
            tab: "sessions",
            label: "Notification sound",
            hint: "notification, Glass, Submarine, none, try",
        },
        {
            tab: "sessions",
            label: `Muted ${repositories}`,
            hint: "notification, mute, unmute, silence, bell",
        },
    ];
}

function machineEntries(words: Words): SettingEntry[] {
    return [
        {
            tab: "mcp",
            label: capitalized(words.terms.mcpServers),
            hint: "MCP servers, tools from outside",
        },
        { tab: "terminal", label: "Terminal", hint: "terminal.json, font, cursor, colours" },
        { tab: "keys", label: "API keys", hint: "keychain, secrets, tokens, repository secrets" },
        { tab: "keys", label: "Issue trackers", hint: "Linear, Jira, sign in, sign out, issues" },
    ];
}

/** Remote access, as its panel names it, with the phone app's rows while those are shown. */
function remoteEntries(phoneApp: boolean): SettingEntry[] {
    const pair = pairBrowserLabel(phoneApp);
    const entries: SettingEntry[] = [
        {
            tab: "remote",
            label: "Remote access",
            hint: "phone, iPad, browser, another computer, Tailscale, tailnet, away from the Mac",
        },
        { tab: "remote", label: pair, hint: "code, QR code, phone, browser" },
        { tab: "remote", label: "Paired devices", hint: "revoke, last seen, phone, browser" },
    ];
    const phones: SettingEntry[] = [
        { tab: "remote", label: PHONE_LABELS.app, hint: "relay, iroh, any network, turn on, off" },
        {
            tab: "remote",
            label: PHONE_LABELS.reach,
            hint: "relay, own relays, remote_relays, n0, connection, offline, phone app",
        },
        { tab: "remote", label: PHONE_LABELS.pair, hint: "code, QR code, number" },
        {
            tab: "remote",
            label: PHONE_LABELS.awake,
            hint: "sleep, caffeinate, power adapter, battery, lid closed, energy",
        },
    ];
    return phoneApp ? [...entries, ...phones] : entries;
}

function usageEntries(words: Words): SettingEntry[] {
    return [
        {
            tab: "usage",
            usageTab: "warnings",
            label: `${words.usage} warnings`,
            hint: "usage limits, notice, 5-hour, weekly",
        },
        {
            tab: "usage",
            usageTab: "warnings",
            label: "Continue after a limit",
            hint: "go on when the limit resets",
        },
        {
            tab: "usage",
            usageTab: "warnings",
            label: "Switch account after a limit",
            hint: "go on on another account, subscription, usage limit",
        },
        { tab: "usage", usageTab: "cost", label: "Cost", hint: "spent, dollars, API prices" },
        {
            tab: "usage",
            usageTab: "activity",
            label: words.activityTitle,
            hint: "chart, by model, time",
        },
        { tab: "usage", usageTab: "disk", label: "On disk", hint: "storage, size, memory" },
        { tab: "usage", usageTab: "cleanup", label: "Clean up", hint: "delete, free space" },
    ];
}

/**
 * The settings with what was typed in their name, their tab's name or what they are for,
 * ignoring case: those named so first, then by their tab, then by what they are for.
 */
export function findSettings(entries: SettingEntry[], query: string, words: Words): SettingEntry[] {
    const wanted = query.trim().toLowerCase();
    if (wanted === "") {
        return [];
    }
    const has = (text: string) => text.toLowerCase().includes(wanted);
    const rank = (entry: SettingEntry) => {
        if (has(entry.label)) {
            return entry.label.toLowerCase().startsWith(wanted) ? 0 : 1;
        }
        if (has(tabLabel(entry.tab, words))) {
            return 2;
        }
        return has(entry.hint) ? 3 : null;
    };
    return entries
        .map((entry, at) => ({ entry, at, rank: rank(entry) }))
        .filter((found): found is { entry: SettingEntry; at: number; rank: number } => {
            return found.rank !== null;
        })
        .sort((one, other) => one.rank - other.rank || one.at - other.at)
        .map((found) => found.entry);
}
