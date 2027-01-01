import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api } from "../api";
import type { MathShown, Settings, StatusItem, Supervision, ToolCalls } from "../api/types";
import { type PrefixCheck, prefixToSave, problemOf } from "../branchPrefix";
import { CLAUDE } from "../claude";
import { daysWithin, removeWarning } from "../putAway";
import { type PartOf, pullRequestsTitle, type SettingsTab, settingsParts } from "../settingsMenu";
import { movedItem, STATUS_ITEMS, statusItemName, withItem } from "../statusline";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, type Words, withArticle } from "../wording";
import { About, lookForUpdate } from "./About";
import { ActionsSettings } from "./ActionsSettings";
import { AgentsSettings } from "./AgentsSettings";
import { ApiKeys, RepositorySecrets } from "./ApiKeys";
import { AppearanceSettings } from "./AppearanceSettings";
import { AwakeChoice } from "./AwakeSettings";
import { BrowserSettings } from "./BrowserSettings";
import { DeviceSettings } from "./DeviceSettings";
import { Dialog } from "./Dialog";
import { JsonEditor } from "./JsonEditor";
import { McpSettings } from "./McpSettings";
import { NotificationSettings } from "./NotificationSettings";
import { OnTheMac, remoteWindow } from "./OnTheMac";
import {
    editorChoices,
    MATH_SHOWN,
    supervisionChoices,
    TOOL_CALLS,
    terminalAppChoices,
    useAgent,
    WORKER_CHOICES,
} from "./options";
import { Picker } from "./Picker";
import { RemoteSettings } from "./RemoteSettings";
import { RoleDefaultsSettings } from "./RoleDefaultsSettings";
import { SettingsMenu } from "./SettingsMenu";
import { SettingsParts } from "./SettingsParts";
import { CountInput, Row } from "./SettingsRow";
import { ShortcutPart } from "./Shortcuts";
import { SkillsSettings } from "./SkillsSettings";
import { SwarmDictionary } from "./SwarmDictionary";
import { TemplatesSettings } from "./TemplatesSettings";
import { IssueTrackers } from "./TrackerSignIn";
import { UsageSettings } from "./UsageSettings";
import { VoiceInputRow } from "./VoiceInputSettings";

/**
 * What holds for every tab: a choice applies at once, and typed text once it is kept, by its
 * Save, or on leaving the field or pressing Enter where it has none.
 */
const SUBTITLE = "Choices apply at once, typed text once it is kept";

/**
 * The user's preferences: the menu of tabs (`SettingsMenu`) and the panel of the one chosen, in
 * parts where it holds more than one group of settings (`SettingsParts`). A choice takes effect, and
 * is saved, at once; typed text, such as a key, the rules or a layout as JSON, once it is kept.
 */
export function SettingsDialog() {
    const open = useStore((state) => state.settingsOpen);
    const settings = useStore((state) => state.settings);
    return open && settings ? <OpenSettings settings={settings} /> : null;
}

/**
 * Whether the phone app's rows are there: once anything may show it (`PhoneStatus.shown`), until
 * Settings is closed. Turned off here with no phone paired, they stay under the pointer.
 */
function usePhoneAppKept(): boolean {
    const shown = useStore((state) => state.phone?.shown === true);
    const [kept, setKept] = useState(shown);
    if (shown && !kept) {
        setKept(true);
    }
    return shown || kept;
}

/** The settings while they are open: drawn anew each time they are opened. */
function OpenSettings({ settings }: { settings: Settings }) {
    const words = useWords();
    const showSettings = useStore((state) => state.showSettings);
    const tab = useStore((state) => state.settingsTab);
    const part = useStore((state) => state.settingsParts[tab]);
    const phoneApp = usePhoneAppKept();
    const body = useRef<HTMLDivElement>(null);
    // Another tab or part starts at its top, before a setting found there is scrolled to.
    // biome-ignore lint/correctness/useExhaustiveDependencies: run as another one is shown
    useLayoutEffect(() => {
        // In braces: `scrollTo` gives a promise in newer browsers, which React takes for a clean-up.
        body.current?.scrollTo(0, 0);
    }, [tab, part]);
    // A field such as a key is saved by its own button, so a click beside it could lose what
    // was typed: Esc, the × and Done close it.
    return (
        <Dialog
            title={words.settings}
            size="large"
            fixedHeight={true}
            panes={true}
            className="settings"
            onClose={() => showSettings(false)}
            dismiss="Done"
            subtitle={SUBTITLE}
        >
            <div className="settings-main">
                <SettingsMenu tab={tab} phoneApp={phoneApp} />
                {/* Only this part scrolls: the title, the tabs and the way out stay put. */}
                <div
                    ref={body}
                    className="settings-body"
                    role="tabpanel"
                    id="settings-panel"
                    aria-labelledby={`settings-tab-${tab}`}
                >
                    {/* A window elsewhere never sees or changes settings or pairing. */}
                    {remoteWindow() ? (
                        <OnTheMac
                            said="Settings are changed in Swarmed on the Mac."
                            className="settings-on-the-mac"
                        />
                    ) : (
                        <Panel tab={tab} settings={settings} phoneApp={phoneApp} />
                    )}
                </div>
            </div>
        </Dialog>
    );
}

/** The part of the settings a tab stands for. Only the one on screen is built. */
function Panel(props: { tab: SettingsTab; settings: Settings; phoneApp: boolean }) {
    const { tab, settings, phoneApp } = props;
    switch (tab) {
        case "appearance":
            return <AppearanceSettings settings={settings} />;
        case "sessions":
            return <Sessions settings={settings} />;
        case "rules":
            return <Rules settings={settings} />;
        case "status":
            return <StatusLineSettings settings={settings} />;
        case "agents":
            return <AgentsSettings settings={settings} />;
        case "skills":
            return <SkillsSettings />;
        case "prompts":
            return <TemplatesSettings />;
        case "actions":
            return <ActionsSettings />;
        case "terminal":
            return <TerminalSettings />;
        case "mcp":
            return <McpSettings />;
        case "keys":
            return <Keys />;
        case "remote":
            return <RemoteSettings settings={settings} phoneApp={phoneApp} />;
        case "usage":
            return <UsageSettings settings={settings} />;
        case "shortcuts":
            return <Shortcuts />;
        case "dictionary":
            return <SwarmDictionary />;
        case "about":
            return <AboutSection settings={settings} />;
    }
}

/** The fields a terminal's configuration may hold, as the hint over its editor. */
const TERMINAL_FIELDS =
    "font, font_size in pixels, line_height in percent, cursor (block, bar or underline), cursor_blink, " +
    "scrollback in lines, bold_is_bright, option_is_meta, copy_on_select, clipboard (programs may copy), gpu, " +
    "minimum_contrast in tenths, and dark and light colours: background, foreground, cursor, selection, black, " +
    "red, green, yellow, blue, magenta, cyan, white and each with bright_ in front. Leave out what should stay " +
    "as it is: the colours then follow the palette. An agent can write it for you: ask one to change the terminal.";

/** How the terminal looks and behaves, as JSON the core checks. */
function TerminalSettings() {
    const kept = useStore((state) => state.terminalConfig);
    const save = useStore((state) => state.saveTerminalConfig);
    return (
        <section className="settings-group" aria-label="Terminal">
            <h3>Terminal</h3>
            <p className="settings-hint">
                The terminal of a session: a shell in the task's worktree. Addresses in its output
                open with a click, and Cmd+F finds in what it printed. Kept in{" "}
                <code>terminal.json</code> in Swarmed's data folder.
            </p>
            <JsonEditor
                label="Terminal, as JSON"
                hint={TERMINAL_FIELDS}
                kept={kept ?? {}}
                saveLabel="Save terminal"
                onSave={(text) => save(api, text)}
            />
        </section>
    );
}

/** API keys, the repositories' secrets and the issue trackers' sign-ins, each a part of its own. */
function Keys() {
    return (
        <SettingsParts tab="keys" parts={settingsParts(useWords()).keys}>
            {(part) => (
                <>
                    {part === "providers" && <ApiKeys />}
                    {part === "repositories" && <RepositorySecrets />}
                    {part === "trackers" && <IssueTrackers />}
                </>
            )}
        </SettingsParts>
    );
}

/** What holds for sessions and the tasks they work in, in parts. */
function Sessions({ settings }: { settings: Settings }) {
    return (
        <SettingsParts tab="sessions" parts={settingsParts(useWords()).sessions}>
            {(part) => <SessionsPart part={part} settings={settings} />}
        </SettingsParts>
    );
}

function SessionsPart({ part, settings }: { part: PartOf<"sessions">; settings: Settings }) {
    switch (part) {
        case "general":
            return <NewSessions settings={settings} />;
        case "conversation":
            return <Conversation settings={settings} />;
        case "roles":
            return (
                <>
                    <Workers settings={settings} />
                    <RoleDefaultsSettings settings={settings} />
                </>
            );
        case "notifications":
            return <NotificationSettings settings={settings} />;
        case "finished":
            return <FinishedTasks settings={settings} />;
        case "pulls":
            return <PullRequestNews settings={settings} />;
        case "browser":
            return <BrowserSettings settings={settings} />;
        case "devices":
            return <DeviceSettings settings={settings} />;
    }
}

/**
 * What a new task and its sessions start with, the apps they open in, when a snooze ends, and
 * whether the Mac stays awake for them.
 */
function NewSessions({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    // What a session starts on unless told otherwise, whose modes are those to choose from.
    const agent = useAgent(CLAUDE);
    return (
        <section className="settings-group" aria-label="General">
            <Row label="Editor" hint="What “Open in editor” starts for a task.">
                <Picker
                    label="Editor"
                    value={settings.editor}
                    onChange={(editor) => void change(api, { editor })}
                    options={editorChoices(settings.editor)}
                />
            </Row>
            <Row
                label="Terminal application"
                hint="What “Open in Terminal” starts in a task's worktree."
            >
                <Picker
                    label="Terminal application"
                    value={settings.terminal_app}
                    onChange={(terminal_app) => void change(api, { terminal_app })}
                    options={terminalAppChoices(settings.terminal_app)}
                />
            </Row>
            <BranchPrefix kept={settings.branch_prefix} />
            <Row
                label="New sessions start in"
                hint="Auto mode lets the agent decide which actions are safe. It can be changed per session under the message box."
            >
                <Picker
                    label="Supervision of new sessions"
                    value={settings.default_supervision}
                    onChange={(value) =>
                        void change(api, { default_supervision: value as Supervision })
                    }
                    options={supervisionChoices(settings.default_supervision, agent)}
                />
            </Row>
            <Row
                label="Name new sessions"
                hint="The session's agent reads the first message and gives the session a short title, on the model chosen for it under Agents."
            >
                <input
                    type="checkbox"
                    aria-label="Name new sessions automatically"
                    checked={settings.auto_title}
                    onChange={(event) => void change(api, { auto_title: event.target.checked })}
                />
            </Row>
            <SnoozeTimes settings={settings} />
            <AwakeChoice settings={settings} />
        </section>
    );
}

/** How many sessions may work for one, and who answers what they ask. */
function Workers({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    return (
        <section className="settings-group" aria-label="Workers">
            <Row
                label="Workers per session"
                hint="How many open sessions may work for one session, however its agent started them. That agent starts no more until one is closed, so a runaway one cannot fill the machine. Agents cannot change this."
            >
                <Picker
                    label="Workers per session"
                    value={String(settings.max_workers)}
                    onChange={(count) => void change(api, { max_workers: Number(count) })}
                    options={WORKER_CHOICES}
                />
            </Row>
            <Row
                label="Architects decide for you"
                hint="What the sessions working for an architect would ask you, a plan to approve, a step to allow or a question, goes to the architect instead, and it merges their pull requests. You can still answer first, and are asked when it does not. Off, all of it waits for you. Agents cannot change this."
            >
                <input
                    type="checkbox"
                    aria-label="Let architects decide for the sessions that work for them"
                    checked={settings.architect_decides}
                    onChange={(event) =>
                        void change(api, { architect_decides: event.target.checked })
                    }
                />
            </Row>
        </section>
    );
}

/** What a conversation shows, and what agents and the user can put into it. */
function Conversation({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    return (
        <section className="settings-group" aria-label="Conversation">
            <Row
                label="Tool calls"
                hint="How what the agent runs shows in a conversation. Permission requests, questions, plans and views always show."
            >
                <Picker
                    label="Tool calls"
                    value={settings.tool_calls}
                    onChange={(value) => void change(api, { tool_calls: value as ToolCalls })}
                    options={TOOL_CALLS}
                />
            </Row>
            <Row
                label="Turn end lines"
                hint="A line where each turn that showed something ends, with how long it took and what was spent so far. A turn that failed or was stopped keeps its line either way, and the status line's Cost piece always shows the cost."
            >
                <input
                    type="checkbox"
                    aria-label="Draw a line where each turn ends"
                    checked={settings.turn_end_lines}
                    onChange={(event) => void change(api, { turn_end_lines: event.target.checked })}
                />
            </Row>
            <Row
                label="Math"
                hint="Which formulas in agents' replies are drawn as math: $$…$$, \(…\), \[…\] and math blocks, and with Also single $, $…$ where it reads as math. Prices and shell variables such as $5 and $HOME stay text, code is never drawn, and copying a formula gives its TeX."
            >
                <Picker
                    label="Math"
                    value={settings.math}
                    onChange={(value) => void change(api, { math: value as MathShown })}
                    options={MATH_SHOWN}
                />
            </Row>
            <VoiceInputRow settings={settings} />
            <Row
                label="HTML views"
                hint="Agents are told they may answer with a small interactive view, such as a sortable table. It runs in a sandboxed frame with no access to the app or the network. Applies to sessions started from now on."
            >
                <input
                    type="checkbox"
                    aria-label="Show HTML views from agents"
                    checked={settings.html_views}
                    onChange={(event) => void change(api, { html_views: event.target.checked })}
                />
            </Row>
            <Row
                label="claude.ai artifacts"
                hint="Claude Code sessions start with Claude Code's Artifact tools, which read, comment on and publish claude.ai artifacts by their link, where your account offers them. Applies to sessions started from now on. CLAUDE_CODE_ARTIFACT in the environment Swarmed was started from wins over this."
            >
                <input
                    type="checkbox"
                    aria-label="Let Claude Code sessions read and publish claude.ai artifacts"
                    checked={settings.claude_artifacts}
                    onChange={(event) =>
                        void change(api, { claude_artifacts: event.target.checked })
                    }
                />
            </Row>
        </section>
    );
}

/** The hours of a day, as the snooze times are chosen from. */
const HOURS: [string, string][] = Array.from({ length: 24 }, (_, hour) => [
    String(hour),
    `${String(hour).padStart(2, "0")}:00`,
]);

/** The hours a snooze until the morning or this evening wakes at. */
function SnoozeTimes({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    return (
        <Row
            label="Snooze times"
            hint="When a session snoozed until the morning or this evening comes back. Next Monday uses the morning's hour too."
        >
            <span className="snooze-hours">
                <span className="snooze-hour">
                    Morning
                    <Picker
                        label="Snooze until the morning: the hour"
                        value={String(settings.snooze_morning_hour)}
                        onChange={(hour) => void change(api, { snooze_morning_hour: Number(hour) })}
                        options={HOURS}
                    />
                </span>
                <span className="snooze-hour">
                    Evening
                    <Picker
                        label="Snooze until this evening: the hour"
                        value={String(settings.snooze_evening_hour)}
                        onChange={(hour) => void change(api, { snooze_evening_hour: Number(hour) })}
                        options={HOURS}
                    />
                </span>
            </span>
        </Row>
    );
}

/**
 * What new tasks' branches start with. The branch it gives is shown as it is typed, or why git
 * would not take it; it is kept when the field is left or Enter is pressed.
 */
function BranchPrefix({ kept }: { kept: string }) {
    const save = useStore((state) => state.saveBranchPrefix);
    // What is typed and not kept yet; `null` shows what is kept.
    const [typed, setTyped] = useState<string | null>(null);
    const [check, setCheck] = useState<PrefixCheck | null>(null);
    const shown = typed ?? kept;
    useEffect(() => {
        // Only the answer for what the field shows now: an earlier one may come later.
        let current = true;
        const heard = (said: PrefixCheck) => {
            if (current) {
                setCheck(said);
            }
        };
        api.branchExample(shown).then(
            (branch) => heard({ prefix: shown, branch }),
            (error: unknown) => heard({ prefix: shown, problem: problemOf(error) }),
        );
        return () => {
            current = false;
        };
    }, [shown]);
    const keep = async () => {
        const prefix = prefixToSave(typed, kept, check);
        if (prefix === null) {
            return;
        }
        const problem = await save(api, prefix);
        if (problem === null) {
            setTyped(null);
        } else {
            setCheck({ prefix, problem });
        }
    };
    const refused = check !== null && "problem" in check;
    return (
        <Row
            label="Branch prefix"
            hint="What a new task's branch starts with, before a / and the task's name. Empty, it is your login. A repository whose config sets a branch_pattern of its own keeps it."
        >
            <div className="branch-prefix">
                <input
                    type="text"
                    className="key-input branch-prefix-input"
                    aria-label="Branch prefix"
                    placeholder="Your login"
                    spellCheck={false}
                    autoCapitalize="off"
                    autoCorrect="off"
                    value={shown}
                    onChange={(event) => setTyped(event.target.value)}
                    onBlur={() => void keep()}
                    onKeyDown={(event) => {
                        if (event.key === "Enter") {
                            void keep();
                        }
                    }}
                />
                <p className="branch-prefix-said" role="status" data-refused={refused}>
                    {check !== null && "branch" in check ? (
                        <>
                            For example <code>{check.branch}</code>
                        </>
                    ) : (
                        check?.problem
                    )}
                </p>
            </div>
        </Row>
    );
}

/**
 * Putting finished tasks away by themselves: nothing is, unless a rule is turned on. Each rule
 * has its own number of days, and what putting away does to the sessions is a choice apart, as
 * is removing a task once it has been put away for some days.
 */
function FinishedTasks({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const tasks = words.terms.tasks;
    return (
        <section className="settings-group" aria-label={`Finished ${tasks}`}>
            <Row
                label="Put away once merged"
                hint={`A ${words.terms.task} whose ${words.terms.pullRequest} merged is put away this many days after the merge: its ${words.terms.agent}s and its stack are stopped and it is listed under Done, with nothing deleted. Never while one of its sessions is at work or waits for you, but work in it after the merge does not put that off. A ${words.terms.task} you bring back stays.`}
            >
                <RuleDays
                    label={`Put away ${tasks} whose ${words.terms.pullRequest} merged`}
                    on={settings.put_away_merged}
                    days={settings.put_away_merged_days}
                    least={0}
                    onOn={(on) => void change(api, { put_away_merged: on })}
                    onDays={(days) => void change(api, { put_away_merged_days: days })}
                />
            </Row>
            <Row
                label="Put away when idle"
                hint={`A ${words.terms.task} none of whose sessions did anything for this many days is put away the same way. A terminal or a running stack does not count as doing something.`}
            >
                <RuleDays
                    label={`Put away idle ${tasks}`}
                    on={settings.put_away_idle}
                    days={settings.put_away_idle_days}
                    least={1}
                    onOn={(on) => void change(api, { put_away_idle: on })}
                    onDays={(days) => void change(api, { put_away_idle_days: days })}
                />
            </Row>
            <Row
                label="Remove when put away"
                hint={`A ${words.terms.task} put away this many days ago is removed as Remove… does: its ${words.terms.worktree}, its sessions and your notes on it go, and its local ${words.terms.branch} too unless ${words.terms.commits} on it exist nowhere else. 0 never removes. Never while one of its sessions is at work.`}
            >
                <RemoveDays settings={settings} />
            </Row>
            <Row
                label="Close sessions too"
                hint={`Putting a ${words.terms.task} away, by hand or by a rule, also closes its sessions. They keep their conversations and can be reopened. Without this they stay open, with their ${words.terms.agent}s stopped.`}
            >
                <input
                    type="checkbox"
                    aria-label={`Close a ${words.terms.task}'s sessions when it is put away`}
                    checked={settings.put_away_closes_sessions}
                    onChange={(event) =>
                        void change(api, { put_away_closes_sessions: event.target.checked })
                    }
                />
            </Row>
        </section>
    );
}

/**
 * Sending a task's pull request news to its agent by itself, at most so many times an hour per
 * task, and having agents push what they fix: each off unless turned on. The hints list all they
 * change, and say the same whichever is on, so that turning one on moves nothing. Agents cannot
 * change either.
 */
function PullRequestNews({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const { task, pullRequest, agent, push } = words.terms;
    const perHour = settings.fix_pull_requests_per_hour;
    const label = `Send ${pullRequest} failures and reviews to the ${agent} unasked`;
    return (
        <section className="settings-group" aria-label={pullRequestsTitle(words)}>
            <Row
                label="Send failures and reviews"
                hint={`Failed checks with their logs and summaries, conflicts with the base, and reviews and comments from people with write access and GitHub Apps go to the ${task}'s ${agent} unasked, queued, as data from GitHub, never your own comments. At most ${perHour} an hour per ${task}; past that, sending pauses until you resume it on the ${pullRequest}'s card. Nothing is replied to on GitHub, and nothing is ${words.terms.pushed} unless Push the fixes is on. Agents cannot change this.`}
            >
                <span className="rule-days">
                    <input
                        type="checkbox"
                        aria-label={label}
                        checked={settings.fix_pull_requests}
                        onChange={(event) =>
                            void change(api, { fix_pull_requests: event.target.checked })
                        }
                    />
                    <CountInput
                        label={`${label}: at most how many times an hour`}
                        value={perHour}
                        min={1}
                        max={20}
                        within={(typed) => daysWithin(typed, 1, 20)}
                        keep={(kept) => void change(api, { fix_pull_requests_per_hour: kept })}
                    />
                    <span className="rule-days-unit">an hour</span>
                </span>
            </Row>
            <Row label="Push the fixes" hint={pushFixesHint(perHour, words)}>
                <input
                    type="checkbox"
                    aria-label={`Have the ${agent} ${push} what it fixes on a ${pullRequest}`}
                    checked={settings.push_pull_request_fixes}
                    onChange={(event) =>
                        void change(api, { push_pull_request_fixes: event.target.checked })
                    }
                />
            </Row>
        </section>
    );
}

/** All that having agents push their fixes changes, `perHour` being the cap set beside it. */
function pushFixesHint(perHour: number, words: Words): string {
    const { task, pullRequest, agent, branch, commit, push } = words.terms;
    return [
        `${capitalized(withArticle(agent))} asked to fix ${withArticle(pullRequest)}'s failed checks, conflict or reviews, by you or unasked, is also asked to ${commit} the fix and ${push} it to the ${pullRequest}'s ${branch}.`,
        "The fix is on GitHub before you have read it, and the checks run again, which costs time and may send the next failure.",
        `With Send failures and reviews on too, the two go round without you: after ${perHour} in a row without a message from you, sending pauses until you write in the ${task} or resume it.`,
        `${capitalized(withArticle(pullRequest))} from a fork is left to you.`,
        `Whether the ${agent} may ${push} without asking stays with its session's mode.`,
        "Agents cannot change this.",
    ].join(" ");
}

interface RuleDaysProps {
    label: string;
    on: boolean;
    days: number;
    /** The fewest days the rule takes. */
    least: number;
    onOn(on: boolean): void;
    onDays(days: number): void;
}

/** A rule turned on or off, and after how many days. */
function RuleDays({ label, on, days, least, onOn, onDays }: RuleDaysProps) {
    return (
        <span className="rule-days">
            <input
                type="checkbox"
                aria-label={label}
                checked={on}
                onChange={(event) => onOn(event.target.checked)}
            />
            <CountInput
                label={`${label}: after how many days`}
                value={days}
                min={least}
                max={365}
                within={(typed) => daysWithin(typed, least)}
                keep={onDays}
            />
            <span className="rule-days-unit">{days === 1 ? "day" : "days"}</span>
        </span>
    );
}

/**
 * After how many days a task put away is removed by itself. Once it is removed at all, the
 * warning that its uncommitted changes go with it shows under the days: it appears when the
 * days are kept, never under the pointer.
 */
function RemoveDays({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const days = settings.put_away_remove_days;
    return (
        <div className="remove-days">
            <span className="rule-days">
                <CountInput
                    label={`Remove ${words.terms.tasks} put away: after how many days, 0 for never`}
                    value={days}
                    min={0}
                    max={365}
                    within={(typed) => daysWithin(typed, 0)}
                    keep={(kept) => void change(api, { put_away_remove_days: kept })}
                />
                <span className="rule-days-unit">{days === 1 ? "day" : "days"}</span>
            </span>
            <p className="remove-days-warning" role="status">
                {removeWarning(days, words.terms.tasks)}
            </p>
        </div>
    );
}

/** The most the rules may hold, as the core enforces it. */
const MAX_RULES_BYTES = 20_000;

/** What the line beside the Save button says. */
function rulesState(tooLong: boolean, changed: boolean, saved: string): string {
    if (tooLong) {
        return "Too long to be given to every session. Not saved until it is shorter.";
    }
    if (changed) {
        return "Not saved yet";
    }
    return saved === "" ? "No rules" : "Saved";
}

function Rules({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const [rules, setRules] = useState(settings.rules);
    const tooLong = new TextEncoder().encode(rules).length > MAX_RULES_BYTES;
    const changed = rules.trim() !== settings.rules;
    const save = () => {
        if (!tooLong && changed) {
            void change(api, { rules: rules.trim() });
        }
    };
    return (
        <section className="settings-group" aria-label={capitalized(words.terms.rules)}>
            <h3>{capitalized(words.terms.rules)}</h3>
            <p className="settings-hint">
                What every agent should keep to, whatever the agent or model: how to answer, what to
                avoid, how you like things done. Written in plain words, one rule per line. They are
                given to each session when its agent starts, so a session that is already running
                gets them the next time it is started.
            </p>
            <textarea
                className="key-input rules-input"
                aria-label="Rules for every agent"
                rows={10}
                placeholder={"Keep answers short.\nAsk before adding a dependency."}
                value={rules}
                onChange={(event) => setRules(event.target.value)}
                onBlur={save}
            />
            <div className="rules-foot">
                <button
                    type="button"
                    className="button"
                    disabled={tooLong || !changed}
                    onClick={save}
                >
                    Save rules
                </button>
                <span className="settings-hint" role="status">
                    {rulesState(tooLong, changed, settings.rules)}
                </span>
            </div>
        </section>
    );
}

/**
 * The pieces of the status line: the chosen ones first, in the order they are shown, each with
 * buttons that move it; then the ones left out.
 */
function StatusPieces({ settings, disabled }: { settings: Settings; disabled: boolean }) {
    const change = useStore((state) => state.changeSettings);
    const chosen = settings.status_items;
    const words = useWords();
    const save = (items: StatusItem[]) => void change(api, { status_items: items });
    const rest = STATUS_ITEMS.filter((item) => !chosen.includes(item));
    return (
        <ul className="status-pieces" aria-disabled={disabled}>
            {[...chosen, ...rest].map((item) => {
                const at = chosen.indexOf(item);
                const name = statusItemName(item, words);
                return (
                    <li key={item} className="status-piece">
                        <label className="settings-check">
                            <input
                                type="checkbox"
                                disabled={disabled}
                                checked={at !== -1}
                                onChange={(event) =>
                                    save(withItem(chosen, item, event.target.checked))
                                }
                            />
                            {name}
                        </label>
                        {at !== -1 && (
                            <span className="status-piece-moves">
                                <button
                                    type="button"
                                    className="status-piece-move"
                                    aria-label={`Move ${name} earlier`}
                                    title="Earlier"
                                    disabled={disabled || at === 0}
                                    onClick={() => save(movedItem(chosen, item, -1))}
                                >
                                    ↑
                                </button>
                                <button
                                    type="button"
                                    className="status-piece-move"
                                    aria-label={`Move ${name} later`}
                                    title="Later"
                                    disabled={disabled || at === chosen.length - 1}
                                    onClick={() => save(movedItem(chosen, item, 1))}
                                >
                                    ↓
                                </button>
                            </span>
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

function StatusLineSettings({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const [command, setCommand] = useState(settings.status_command);
    const scripted = settings.status_command.trim() !== "";
    return (
        <section className="settings-group" aria-label="Status line">
            <h3>Status line</h3>
            <p className="settings-hint">
                The line under the message box. Tick what it shows and put it in the order you want,
                or let a script of your own decide.
            </p>
            <StatusPieces settings={settings} disabled={scripted} />
            <label className="settings-script">
                <span className="settings-label">Custom script</span>
                <span className="settings-hint">
                    Replaces the pieces above. Runs with sh -c in the task's worktree and gets the
                    session, task and project as JSON on standard input. Its first line of output is
                    shown; values separated by | become badges.
                </span>
                <textarea
                    className="key-input"
                    rows={4}
                    placeholder={"jq -r '\"\\(.task.branch) | \\(.session.model)\"'"}
                    spellCheck={false}
                    value={command}
                    onChange={(event) => setCommand(event.target.value)}
                    onBlur={() => void change(api, { status_command: command.trim() })}
                />
            </label>
        </section>
    );
}

/** Every keyboard shortcut, in parts by where it applies. */
function Shortcuts() {
    const words = useWords();
    return (
        <SettingsParts tab="shortcuts" parts={settingsParts(words).shortcuts}>
            {(part) => (
                <section className="settings-group" aria-label={words.shortcuts}>
                    <ShortcutPart part={part} />
                </section>
            )}
        </SettingsParts>
    );
}

function AboutSection({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const words = useWords();
    return (
        <section className="settings-group" aria-label="About">
            <h3>About</h3>
            <About />
            <Row
                label={words.update.automatic}
                hint="Swarmed looks for a new version at launch and every few hours, downloads it, and installs it when you quit. Off, it looks only when this view or About opens, and installs only when you ask."
            >
                <input
                    type="checkbox"
                    aria-label={words.update.automatic}
                    checked={settings.updates === "automatic"}
                    onChange={(event) =>
                        // A version held ready is put away or downloaded again by the look.
                        void change(api, {
                            updates: event.target.checked ? "automatic" : "when_asked",
                        }).then(lookForUpdate)
                    }
                />
            </Row>
        </section>
    );
}
