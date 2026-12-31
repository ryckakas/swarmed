// The settings' menu: its tabs by group in the style's words, the parts a tab is divided into, and
// what "Find a setting" looks through. Pure, so it can be tested.

import type { Style } from "./api/types";
import { askSitesLabel, LOCAL_NETWORK_LABEL, SITE_LISTS_LABEL } from "./browserSites";
import { CLAUDE } from "./claude";
import { NOTICE_KINDS } from "./components/options";
import { type KeyHint, keyCaps } from "./hotkeys";
import { DEVICES_LABELS, PHONE_LABELS, pairBrowserLabel } from "./remoteAccess";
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

/** A part of a settings' tab, a tab of its own across the top of the panel: its id and its name. */
export type SettingsPart<Id extends string = string> = readonly [id: Id, label: string];

/**
 * The parts of the tabs that hold more than one group of settings, in order, in the style's words.
 * A tab with a second group gets its parts here instead of a longer panel. Those of some are there
 * only at times (`usageParts`, `remoteParts`), and Agents has one for each agent before its own
 * (`agentPart`).
 */
export function settingsParts(words: Words) {
    const { terms } = words;
    const agentsOwn = `${capitalized(terms.agents)}' own`;
    return {
        appearance: [
            ["colours", "Colours and icons"],
            ["layout", "Size and layout"],
            ["stylesheet", "Your stylesheet"],
        ],
        shortcuts: [
            ["sessions", "Sessions"],
            ["session", "In a session"],
            ["task", "Task"],
            ["window", "Window"],
            ["typing", "While typing"],
        ],
        sessions: [
            ["general", "General"],
            ["conversation", "Conversation"],
            ["roles", "Roles"],
            ["notifications", "Notifications"],
            ["finished", `Finished ${terms.tasks}`],
            ["pulls", pullRequestsTitle(words)],
            ["browser", "Browser"],
            ["devices", "Devices"],
        ],
        agents: [
            ["guides", guidesLabel(words)],
            ["updates", "Updates"],
        ],
        skills: [
            ["own", `Your ${terms.skills}`],
            ["agents", agentsOwn],
        ],
        mcp: [
            ["own", `Your ${terms.mcpServers}`],
            ["agents", agentsOwn],
        ],
        keys: [
            ["providers", "Providers"],
            ["repositories", "Repository secrets"],
            ["trackers", "Issue trackers"],
        ],
        remote: [
            ["general", "General"],
            ["phone", PHONE_LABELS.app],
        ],
        usage: [
            ["warnings", words.usage],
            ["cost", "Cost"],
            ["activity", words.activityTitle],
            ["disk", "On disk"],
            ["cleanup", "Clean up"],
        ],
    } as const satisfies Partial<Record<SettingsTab, readonly SettingsPart[]>>;
}

/** The tabs divided into parts, and the ids of the parts of one. */
type PartedTab = keyof ReturnType<typeof settingsParts>;
export type PartOf<Tab extends PartedTab> = ReturnType<typeof settingsParts>[Tab][number][0];

/** The part of Agents that is agent `id`'s own. */
export function agentPart(id: string): `agent:${string}` {
    return `agent:${id}`;
}

/** The heading pull request settings are under, in the style's words: "Pull requests". */
export function pullRequestsTitle(words: Words): string {
    return `${capitalized(words.terms.pullRequest)}s`;
}

/** What the choice of who writes a pull request's guide is called. */
export function guidesLabel(words: Words): string {
    return `${capitalized(words.terms.pullRequest)} guides`;
}

/** What the switch for agents being kept up to date is called. */
export function agentUpdatesLabel(words: Words): string {
    return `Automatic ${words.terms.agent} updates`;
}

/** The part shown: the one chosen while it is there, else the first. */
export function shownPart<Id extends string>(
    chosen: string | undefined,
    parts: readonly SettingsPart<Id>[],
): Id | undefined {
    return (parts.find(([id]) => id === chosen) ?? parts[0])?.[0];
}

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

/** The parts of Storage and activity there are: Cost and the activity only with figures for them. */
export function usageParts(
    words: Words,
    has: { cost: boolean; activity: boolean },
): SettingsPart<PartOf<"usage">>[] {
    const shown = { warnings: true, disk: true, cleanup: true, ...has };
    return settingsParts(words).usage.filter(([id]) => shown[id]);
}

/** The parts of Remote access: the phone app's only while Settings shows it, or none is named. */
export function remoteParts(words: Words, phoneApp: boolean): SettingsPart<PartOf<"remote">>[] {
    return settingsParts(words).remote.filter(([id]) => phoneApp || id !== "phone");
}

/**
 * One setting as "Find a setting" knows it: the tab it is in, and the part where the tab has some,
 * the name it is shown under there, and words that say what it is for.
 */
export interface SettingEntry {
    tab: SettingsTab;
    part?: string;
    label: string;
    hint: string;
}

/** Where a setting is, as a result says it: its tab, and its part where that has a name here. */
export function placeLabel(
    { tab, part }: Pick<SettingEntry, "tab" | "part">,
    words: Words,
): string {
    const parts: Partial<Record<SettingsTab, readonly SettingsPart[]>> = settingsParts(words);
    const named = parts[tab]?.find(([id]) => id === part)?.[1];
    return named === undefined ? tabLabel(tab, words) : `${tabLabel(tab, words)} › ${named}`;
}

/** The entries of one part of a tab. */
function inPart(
    tab: SettingsTab,
    part: string,
    entries: (readonly [label: string, hint: string])[],
): SettingEntry[] {
    return entries.map(([label, hint]) => ({ tab, part, label, hint }));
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
        ...inPart("appearance", "colours", [
            ["Colours", "light or dark, theme, as the system is"],
            ["Palette", "colours, a dark and a light form"],
            ["Icons and words", "style, swarm, eggs, plain words"],
            ["Menu bar icon", "tray, status bar, what waits, what runs, count, macOS"],
        ]),
        ...inPart("appearance", "layout", [
            ["Text size", "font size, larger, smaller"],
            ["Layout", "classic, senior, custom, spacing, JSON"],
        ]),
        ...inPart("appearance", "stylesheet", [["Your stylesheet", "style.css, CSS of your own"]]),
        { tab: "status", label: "Status line", hint: "the line under the message box, pieces" },
        { tab: "status", label: "Custom script", hint: "a script decides the status line" },
        { tab: "shortcuts", label: words.shortcuts, hint: "keyboard shortcuts, keys" },
        { tab: "dictionary", label: "Swarm dictionary", hint: "what the swarm's words mean" },
    ];
}

function workEntries(words: Words): SettingEntry[] {
    const { terms } = words;
    return [
        ...sessionEntries(words),
        { tab: "agents", label: capitalized(terms.agents), hint: "Claude Code, Codex, install" },
        ...inPart("agents", "guides", [[guidesLabel(words), "guided reading of a diff"]]),
        ...inPart("agents", "updates", [
            [
                agentUpdatesLabel(words),
                `new version, CLI, upgrade, Homebrew, up to date, new ${terms.models}`,
            ],
        ]),
        ...inPart("agents", agentPart(CLAUDE), [
            [`Naming ${terms.model}`, "titles, names"],
            [`Side question ${terms.model}`, "/btw, ask on the side"],
            [
                "Accounts",
                "Claude Code sign-ins, work, personal, subscription, CLAUDE_CONFIG_DIR, default",
            ],
        ]),
        { tab: "skills", label: capitalized(terms.skills), hint: "instructions for agents" },
        { tab: "prompts", label: capitalized(terms.prompts), hint: "saved prompts, slash" },
        { tab: "actions", label: words.actions, hint: "buttons of your own, commands" },
        { tab: "rules", label: capitalized(terms.rules), hint: "rules for every agent" },
    ];
}

/** What the parts of Sessions hold, part by part. */
function sessionEntries(words: Words): SettingEntry[] {
    const { terms } = words;
    return [
        ...inPart("sessions", "general", [
            ["Editor", "open in editor, VS Code, Zed"],
            ["Terminal application", "open in Terminal, iTerm"],
            ["Branch prefix", `what a new ${terms.branch} starts with`],
            ["New sessions start in", "supervision, auto, plan mode"],
            ["Name new sessions", "titles, named automatically"],
            ["Snooze times", "morning, evening, hour"],
            [
                "Keep this Mac awake",
                "sleep, smart, caffeinate, while there is work, while Swarmed runs, an hour after, battery, lid closed, energy",
            ],
        ]),
        ...inPart("sessions", "conversation", [
            ["Tool calls", "all, folded, hidden"],
            ["Turn end lines", "how long a turn took, cost"],
            ["Math", "formulas, TeX, dollars"],
            ["Voice input", "dictation, microphone, speak, talk, language"],
            ["HTML views", "interactive views from agents"],
            ["claude.ai artifacts", "Artifact tools, publish"],
        ]),
        ...inPart("sessions", "roles", [
            ["Workers per session", "how many may work for one"],
            ["Architects decide for you", "plans, permission, questions, merge, answers"],
            [
                "Role defaults",
                `${words.roleMenu}, caste, role, model, effort, Starts in, plan mode, auto mode`,
            ],
        ]),
        ...notificationEntries(words),
        ...inPart("sessions", "finished", [
            [`Finished ${terms.tasks}`, "put away, merged, idle, remove"],
        ]),
        ...inPart("sessions", "pulls", [
            [
                "Send failures and reviews",
                `${terms.pullRequest}, failed checks, conflicts, comments, fix by itself`,
            ],
            [
                "Push the fixes",
                `${terms.pullRequest}, push, commit, failed checks, conflicts, reviews, GitHub`,
            ],
        ]),
        ...inPart("sessions", "browser", [
            ["Browser", "Chrome, program, pane, window"],
            [
                askSitesLabel(words),
                "browser, sites, allow, refuse, ask first, allowlist, navigation, service workers",
            ],
            [LOCAL_NETWORK_LABEL, "browser, sites, LAN, router, 192.168, ask, allow"],
            [SITE_LISTS_LABEL, "browser, sites, hosts, allowlist, blocklist, remove, add"],
        ]),
        ...inPart("sessions", "devices", [
            ["Devices", "iOS Simulator, Android emulator, SDK, quick boot, stop when unused"],
        ]),
    ];
}

/** Notifications: the part itself, its switch, each kind by its name, the sound and the muted. */
function notificationEntries(words: Words): SettingEntry[] {
    return inPart("sessions", "notifications", [
        ["Notifications", "tell me when it needs me, finishes, sound, quiet, banner"],
        ["Send notifications", "notify at all, on, off"],
        ...NOTICE_KINDS.map(
            ([, label, hint]) => [label, `notification, sound, quiet, off: ${hint}`] as const,
        ),
        ["Notification sound", "notification, Glass, Submarine, none, try"],
        [`Muted ${words.terms.repositories}`, "notification, mute, unmute, silence, bell"],
    ]);
}

function machineEntries(words: Words): SettingEntry[] {
    return [
        {
            tab: "mcp",
            label: capitalized(words.terms.mcpServers),
            hint: "MCP servers, tools from outside",
        },
        { tab: "terminal", label: "Terminal", hint: "terminal.json, font, cursor, colours" },
        ...inPart("keys", "providers", [["API keys", "keychain, secrets, tokens"]]),
        ...inPart("keys", "repositories", [
            ["Repository secrets", "keychain, API keys, tokens, variables"],
        ]),
        ...inPart("keys", "trackers", [
            ["Issue trackers", "Linear, Jira, sign in, sign out, issues"],
        ]),
    ];
}

/**
 * Remote access, as its panel names it, with the phone app's rows while those are shown: only then
 * it has parts to name.
 */
function remoteEntries(phoneApp: boolean): SettingEntry[] {
    const browsers: [string, string][] = [
        [
            "Remote access",
            "phone, iPad, browser, another computer, Tailscale, tailnet, away from the Mac",
        ],
        [pairBrowserLabel(phoneApp), "code, QR code, phone, browser"],
        [DEVICES_LABELS[phoneApp ? "browsers" : "all"], "revoke, last seen, phone, browser"],
    ];
    if (!phoneApp) {
        return browsers.map(([label, hint]) => ({ tab: "remote", label, hint }));
    }
    return [
        ...inPart("remote", "general", browsers),
        ...inPart("remote", "phone", [
            [PHONE_LABELS.app, "relay, iroh, any network, turn on, off"],
            [
                PHONE_LABELS.reach,
                "relay, own relays, remote_relays, n0, connection, offline, phone app",
            ],
            [PHONE_LABELS.pair, "code, QR code, number"],
            [
                PHONE_LABELS.push,
                "notifications, push, lock screen, Google, needs you, error, finished",
            ],
            [PHONE_LABELS.pushAlways, "notifications, push, wait, idle, locked, two minutes, away"],
            [PHONE_LABELS.awake, "sleep, caffeinate, power adapter, battery, lid closed, energy"],
            [
                DEVICES_LABELS.phones,
                "paired devices, revoke, last seen, lost, app version, too old, update, notices stopped",
            ],
        ]),
    ];
}

function usageEntries(words: Words): SettingEntry[] {
    return [
        ...inPart("usage", "warnings", [
            [`${words.usage} warnings`, "usage limits, notice, 5-hour, weekly"],
            ["Continue after a limit", "go on when the limit resets"],
            ["Switch account after a limit", "go on on another account, subscription, usage limit"],
        ]),
        ...inPart("usage", "cost", [["Cost", "spent, dollars, API prices"]]),
        ...inPart("usage", "activity", [[words.activityTitle, "chart, by model, time"]]),
        ...inPart("usage", "disk", [["On disk", "storage, size, memory"]]),
        ...inPart("usage", "cleanup", [["Clean up", "delete, free space"]]),
    ];
}

/**
 * The settings with what was typed in their name, their tab's or their part's, or what they are
 * for, ignoring case: those named so first, then by where they are, then by what they are for.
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
        if (has(placeLabel(entry, words))) {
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
