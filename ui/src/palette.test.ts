import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { Action, Found, Project, Template } from "./api/types";
import { HOTKEYS } from "./hotkeys";
import type { HotkeysNow } from "./hotkeysNow";
import {
    actionsProject,
    activeAt,
    enterWaits,
    entryMatches,
    FIRST_HELD,
    type FoundAnswer,
    foundInOrder,
    goStep,
    goWaits,
    inSections,
    LEFT_OUT,
    MOST_PER_SECTION,
    type PaletteEntry,
    type PaletteInput,
    type PaletteRoom,
    type PaletteSection,
    paletteEntries,
    paletteKey,
    palettePlaceholder,
    paletteRoom,
    ranked,
    recentFound,
    sectionTitle,
} from "./palette";
import { wordsFor } from "./wording";

/** A window with nothing on screen, nothing to step to and nothing in hand. */
const EMPTY: HotkeysNow = {
    open: null,
    takesPlan: false,
    conversation: false,
    picking: false,
    panes: [],
    previous: null,
    next: null,
    offScreen: null,
    waiting: false,
    row: null,
    issuesOf: null,
    pullsOf: null,
    memoriesOf: null,
    toAllow: false,
    toDeny: false,
    guide: null,
    textScale: 100,
    dictates: false,
    serves: () => true,
};

/** Session 3 open alone, as after clicking it in the sidebar. */
const ONE_OPEN: HotkeysNow = { ...EMPTY, open: 3, panes: [3] };

/** A window where every shortcut's guard holds. */
const EVERYTHING: HotkeysNow = {
    open: 3,
    takesPlan: true,
    conversation: true,
    picking: true,
    panes: [3, 4],
    previous: 1,
    next: 4,
    offScreen: 5,
    waiting: true,
    row: { session: true, pins: "session", highlightable: true },
    issuesOf: "storefront",
    pullsOf: "storefront",
    memoriesOf: "storefront",
    toAllow: true,
    toDeny: true,
    guide: { at: 1, count: 3 },
    textScale: 110,
    dictates: true,
    serves: () => true,
};

const PLAIN = wordsFor("plain");

const input = (change: Partial<PaletteInput> = {}): PaletteInput => ({
    text: "",
    words: PLAIN,
    style: "plain",
    phoneApp: false,
    projects: sampleProjects(),
    now: 0,
    recent: [],
    found: null,
    hotkeys: EMPTY,
    actions: [],
    templates: [],
    promptBox: false,
    ...change,
});

const inSection = (entries: PaletteEntry[], section: PaletteSection) =>
    entries.filter((entry) => entry.section === section);

const labels = (entries: PaletteEntry[]) => entries.map((entry) => entry.label);

const hotkeyIds = (entries: PaletteEntry[]) =>
    entries.flatMap((entry) => (entry.does.kind === "hotkey" ? [entry.does.id] : []));

/** A place found, by default the task with pull request #412. */
const found = (change: Partial<Found> = {}): Found => ({
    kind: "task",
    project: "storefront",
    chats: false,
    task: "fix-login-redirect",
    session_id: null,
    title: "fix-login-redirect",
    branch: "you/fix-login-redirect",
    pull: 412,
    pull_title: "Fix the login redirect",
    issue: null,
    put_away: false,
    closed: false,
    ...change,
});

/** What `find` answered for `words`. */
const answered = (words: string, hits: Found[]): FoundAnswer => ({ words, hits });

/** No room held: nothing is being read. */
const NO_ROOM: PaletteRoom = { go: 0, goNone: false, actions: 0 };

/** The sample tree with task `name`'s sessions changed. */
function withSessions(name: string, change: (task: Project["tasks"][number]) => object) {
    return sampleProjects().map((project) => ({
        ...project,
        tasks: project.tasks.map((task) =>
            task.name === name ? { ...task, ...change(task) } : task,
        ),
    }));
}

const entry = (label: string, hint = ""): PaletteEntry => ({
    key: label,
    section: "shortcuts",
    label,
    hint,
    icon: "",
    keys: [],
    marks: [],
    does: { kind: "said", words: label },
});

describe("Go to", () => {
    it("lists the sessions opened last with nothing typed, but for the one on screen", () => {
        const entries = paletteEntries(input({ recent: [3, 9, 999, 6], hotkeys: ONE_OPEN }));
        const go = inSection(entries, "go");
        // 999 is in no tree: closed or gone since.
        expect(labels(go)).toEqual(["Plan the rule engine", "What is a monad, in plain words?"]);
        expect(go[0]?.does).toEqual({ kind: "go", step: { kind: "open", sessionId: 9 } });
        // A chat's place is named as the sidebar names it.
        expect(go[1]?.hint).toBe("session · General / what-is-a-monad");
    });

    it("gives the recent sessions as find would, with what their task is known by", () => {
        const recent = recentFound(input({ recent: [1, 3], hotkeys: ONE_OPEN }));
        expect(recent).toEqual([
            found({
                kind: "session",
                session_id: 1,
                title: "Fix the redirect loop after login",
                pull_title: recent[0]?.pull_title ?? null,
            }),
        ]);
    });

    it("lists what find answered, in its order, once it has answered", () => {
        const hits = [found(), found({ kind: "project", task: null, title: "storefront" })];
        const go = inSection(
            paletteEntries(input({ text: "Store ", found: answered("store", hits) })),
            "go",
        );
        // The repository's name starts with the word, so it comes first among the open ones.
        expect(labels(go)).toEqual(["storefront", "fix-login-redirect"]);
        expect(go[0]?.hint).toBe("repository · new task");
        expect(go[1]?.hint).toBe(
            "task · storefront · you/fix-login-redirect · #412 Fix the login redirect",
        );
    });

    it("waits for find's first answer with words typed, and lists no place meanwhile", () => {
        expect(goWaits("rule", null)).toBe(true);
        expect(goWaits("  ", null)).toBe(false);
        expect(goWaits("rule", answered("rule", []))).toBe(false);
        expect(inSection(paletteEntries(input({ text: "rule" })), "go")).toEqual([]);
    });

    it("never lists an answer for other words: it waits for the one for these", () => {
        const login = answered("login", [found()]);
        expect(goWaits("monad", login)).toBe(true);
        expect(goWaits("LOGIN  ", login)).toBe(false);
        const entries = paletteEntries(input({ text: "monad", found: login }));
        expect(inSection(entries, "go")).toEqual([]);
        // ↩ waits for the answer for "monad", and so never runs fix-login-redirect.
        const room = paletteRoom(input({ text: "monad", found: login }));
        expect(enterWaits(entries, null, room)).toBe(true);
    });

    it("moves a place whose own name starts with the first word up, within its group", () => {
        const plan = found({ kind: "session", session_id: 9, title: "Plan the rule engine" });
        const engine = found({ task: "rule-engine", title: "rule-engine" });
        const notes = found({
            kind: "session",
            session_id: 14,
            title: "Draft notes",
            closed: true,
        });
        const docs = found({ task: "rule-docs", title: "rule-docs", put_away: true });
        expect(foundInOrder([plan, engine, notes, docs], "rule")).toEqual([
            engine,
            plan,
            docs,
            notes,
        ]);
    });

    it("marks closed sessions and put-away tasks, and says what going there does", () => {
        const closed = found({ kind: "session", session_id: 14, title: "Draft", closed: true });
        const putAway = found({ task: "dark-mode", title: "dark-mode", put_away: true });
        const projects = withSessions("dark-mode", () => ({ sessions: [] }));
        const go = inSection(
            paletteEntries(input({ text: "d", found: answered("d", [closed, putAway]), projects })),
            "go",
        );
        expect(go.map((one) => one.marks)).toEqual([["closed"], ["put-away"]]);
        expect(go[1]?.hint).toContain("none open: brings it back, new session");
        // Only a closed session of a put-away task says that reopening brings the task back.
        expect(go[0]?.hint).not.toContain("brings");
        const ofPutAway = { ...closed, put_away: true };
        const [reopen] = paletteEntries(input({ text: "d", found: answered("d", [ofPutAway]) }));
        expect(reopen?.hint).toContain("reopening brings its task back");
    });
});

describe("goStep", () => {
    const projects = sampleProjects();

    it("opens a session, reopening a closed one first", () => {
        const session = found({ kind: "session", session_id: 3 });
        expect(goStep(session, projects, 0)).toEqual({ kind: "open", sessionId: 3 });
        const closed = { ...session, session_id: 14, closed: true };
        expect(goStep(closed, projects, 0)).toEqual({ kind: "reopen", sessionId: 14 });
    });

    it("opens a task's first open session in the sidebar's order", () => {
        const task = found({ project: "bonsai-lint", task: "rule-engine" });
        expect(goStep(task, projects, 0)).toEqual({ kind: "open", sessionId: 9 });
        // Session 1 works for 2, so the sidebar lists it under 2, and 2 first.
        const login = found();
        expect(goStep(login, projects, 0)).toEqual({ kind: "open", sessionId: 1 });
        const nested = withSessions("fix-login-redirect", (one) => ({
            sessions: one.sessions.map((session) =>
                session.id === 1 ? { ...session, parent: 2 } : session,
            ),
        }));
        expect(goStep(login, nested, 0)).toEqual({ kind: "open", sessionId: 2 });
    });

    it("opens a snoozed session only when none is awake", () => {
        const task = found({ project: "bonsai-lint", task: "rule-docs" });
        const asleep = withSessions("rule-docs", (one) => ({
            sessions: one.sessions.map((session) => ({ ...session, snoozed_until: 100 })),
        }));
        // Snoozed until 100 s, looked at 50 s in, in milliseconds.
        expect(goStep(task, asleep, 50_000)).toEqual({ kind: "open", sessionId: 13 });
    });

    it("starts a session in a task with none open, as its row's button does", () => {
        const task = found({ task: "shop-142" });
        expect(goStep(task, projects, 0)).toEqual({
            kind: "new-session",
            project: "storefront",
            task: "shop-142",
        });
    });

    it("brings a put-away task with none open back first, as its row offers", () => {
        const empty = withSessions("dark-mode", () => ({ sessions: [] }));
        const task = found({ task: "dark-mode", put_away: true });
        expect(goStep(task, empty, 0)).toEqual({
            kind: "bring-back",
            project: "storefront",
            task: "dark-mode",
        });
        // With a session open, that session opens, as from the Done group.
        expect(goStep(task, projects, 0)).toEqual({ kind: "open", sessionId: 7 });
    });

    it("opens a repository's New task", () => {
        const repository = found({ kind: "project", task: null, title: "storefront" });
        expect(goStep(repository, projects, 0)).toEqual({
            kind: "new-task",
            project: "storefront",
        });
    });
});

describe("Shortcuts", () => {
    it("decides on every shortcut: offered when it would do something, or left out", () => {
        for (const hotkey of HOTKEYS) {
            const shortcuts = inSection(
                paletteEntries(input({ text: hotkey.label, hotkeys: EVERYTHING })),
                "shortcuts",
            );
            const offered = hotkeyIds(shortcuts).includes(hotkey.id);
            expect(offered, hotkey.id).toBe(!LEFT_OUT.has(hotkey.id));
        }
    });

    it("leaves out Allow and Deny, decided, and says why for each left out", () => {
        expect(LEFT_OUT.get("allow")).toMatch(/answer a request/);
        expect(LEFT_OUT.get("deny")).toMatch(/answer a request/);
        for (const [id, why] of LEFT_OUT) {
            expect(
                HOTKEYS.some((hotkey) => hotkey.id === id),
                id,
            ).toBe(true);
            expect(why, id).not.toBe("");
        }
    });

    it("offers Rename only with a session open", () => {
        const rename = (hotkeys: HotkeysNow) =>
            hotkeyIds(paletteEntries(input({ text: "rename", hotkeys })));
        expect(rename(EMPTY)).not.toContain("rename-session");
        expect(rename(ONE_OPEN)).toContain("rename-session");
    });

    it("offers a guide's steps only with a guide shown, and only where it can step", () => {
        const steps = (guide: HotkeysNow["guide"]) =>
            hotkeyIds(paletteEntries(input({ text: "guide", hotkeys: { ...EMPTY, guide } })));
        expect(steps(null)).toEqual([]);
        expect(steps({ at: 0, count: 3 })).toEqual(["guide-next"]);
    });

    it("shows a shortcut's keys as the shortcuts list does, and runs it by its id", () => {
        const [status] = inSection(paletteEntries(input({ text: "status line" })), "shortcuts");
        expect(status?.label).toBe("Show or hide the status line");
        expect(status?.keys).toEqual(["⌘", "⇧", "S"]);
        expect(status?.does).toEqual({ kind: "hotkey", id: "toggle-status" });
    });

    it("lists at most a few in a section", () => {
        const all = paletteEntries(input({ hotkeys: EVERYTHING }));
        expect(inSection(all, "shortcuts")).toHaveLength(MOST_PER_SECTION);
    });
});

describe("Actions", () => {
    const actions: Action[] = [
        {
            name: "Test",
            icon: "🧪",
            prompt: "",
            command: "pnpm test",
            background: false,
            of_project: true,
        },
        {
            name: "Lint",
            icon: "",
            prompt: "",
            command: "pnpm lint",
            background: true,
            of_project: false,
        },
        {
            name: "Review",
            icon: "",
            prompt: "Review it.",
            command: "",
            background: false,
            of_project: false,
        },
    ];

    it("lists none with no session open, where the action bar does nothing", () => {
        expect(inSection(paletteEntries(input({ actions })), "actions")).toEqual([]);
    });

    it("presses them for the open session, saying what pressing does", () => {
        const listed = inSection(paletteEntries(input({ actions, hotkeys: ONE_OPEN })), "actions");
        expect(labels(listed)).toEqual(["Test", "Lint", "Review"]);
        expect(listed.map((one) => one.hint)).toEqual([
            "runs in the terminal: pnpm test",
            "runs in the background: pnpm lint",
            "sends the agent: Review it.",
        ]);
        expect(listed[0]?.icon).toBe("🧪");
        expect(listed[0]?.does).toEqual({ kind: "action", sessionId: 3, action: actions[0] });
    });

    it("are those of the open session's repository, the chats' for a chat", () => {
        const projects = sampleProjects();
        expect(actionsProject(projects, 3)).toBe("storefront");
        expect(actionsProject(projects, 6)).toBe(".chats");
        expect(actionsProject(projects, null)).toBeNull();
    });
});

describe("Prompts", () => {
    const templates: Template[] = [
        { name: "explain", label: "Explain a part", text: "Explain how {{what}} works." },
        { name: "review", label: "", text: "Review the changes.\nThen say what to fix." },
    ];

    it("lists none with no message box on screen", () => {
        expect(inSection(paletteEntries(input({ templates })), "prompts")).toEqual([]);
    });

    it("puts a saved prompt in, by its label or its first line, with its name", () => {
        const listed = inSection(paletteEntries(input({ templates, promptBox: true })), "prompts");
        expect(labels(listed)).toEqual(["Explain a part", "Review the changes."]);
        expect(listed.map((one) => one.hint)).toEqual(["/explain", "/review"]);
        expect(listed[0]?.does).toEqual({ kind: "prompt", text: "Explain how {{what}} works." });
    });
});

describe("Settings", () => {
    it("lists the style's tabs with nothing typed, and no setting in them", () => {
        const listed = inSection(paletteEntries(input()), "settings");
        expect(labels(listed).slice(0, 4)).toEqual([
            "Appearance",
            "Status line",
            "Keyboard shortcuts",
            "Sessions",
        ]);
        expect(listed.every((one) => one.does.kind === "settings")).toBe(true);
    });

    it("finds the settings in them once something is typed, the tab's own name once", () => {
        const listed = inSection(paletteEntries(input({ text: "text size" })), "settings");
        expect(labels(listed)).toEqual(["Text size"]);
        expect(listed[0]?.does).toMatchObject({ kind: "setting", entry: { tab: "appearance" } });
        const status = inSection(paletteEntries(input({ text: "status line" })), "settings");
        expect(status.filter((one) => one.label === "Status line")).toHaveLength(1);
    });

    it("has the swarm dictionary only in the swarm's styles", () => {
        const tab = (style: "plain" | "colony") =>
            paletteEntries(input({ text: "dictionary", style, words: wordsFor(style) }));
        expect(labels(inSection(tab("plain"), "settings"))).toEqual([]);
        expect(labels(inSection(tab("colony"), "settings"))).toContain("Swarm dictionary");
    });
});

describe("Said", () => {
    it("ends the list with words typed, opening the search with them", () => {
        const entries = paletteEntries(input({ text: " deploy notes " }));
        const said = entries.at(-1);
        expect(said?.label).toBe("Search what was said for “deploy notes”");
        expect(said?.keys).toEqual(["⌘", "⇧", "F"]);
        expect(said?.does).toEqual({ kind: "said", words: "deploy notes" });
    });

    it("is not there with nothing typed", () => {
        expect(inSection(paletteEntries(input()), "said")).toEqual([]);
    });
});

describe("matching and ranking", () => {
    it("needs every word in the label, the hint or the keys, in any case", () => {
        const row = { ...entry("Show or hide the task panel", "the side"), keys: ["⌘", "J"] };
        expect(entryMatches(row, ["task", "side"])).toBe(true);
        expect(entryMatches(row, ["⌘j"])).toBe(true);
        expect(entryMatches(row, ["task", "terminal"])).toBe(false);
    });

    it("ranks a label starting with the words, then one holding them all, then the rest", () => {
        const rows = [
            entry("Hide the status", "a line"),
            entry("Line and status"),
            entry("Status line"),
            entry("Status lines"),
        ];
        expect(labels(ranked(rows, ["status", "line"]))).toEqual([
            "Status line",
            "Status lines",
            "Line and status",
            "Hide the status",
        ]);
    });

    it("keeps every row, as it came, with nothing typed", () => {
        const rows = [entry("b"), entry("a")];
        expect(ranked(rows, [])).toEqual(rows);
    });
});

describe("the whole list", () => {
    it("is in its sections' order, each under its heading", () => {
        const entries = paletteEntries(
            input({
                text: "e",
                found: answered("e", [found()]),
                hotkeys: ONE_OPEN,
                actions: [
                    {
                        name: "Release",
                        icon: "",
                        prompt: "Release it.",
                        command: "",
                        background: false,
                        of_project: false,
                    },
                ],
                templates: [{ name: "explain", label: "", text: "Explain it." }],
                promptBox: true,
            }),
        );
        expect(inSections(entries, NO_ROOM).map((group) => group.section)).toEqual([
            "go",
            "shortcuts",
            "actions",
            "prompts",
            "settings",
            "said",
        ]);
        const places = inSections(entries, NO_ROOM).flatMap((group) =>
            group.kind === "rows" ? group.rows.map((one) => one.at) : [],
        );
        expect(places).toEqual(entries.map((_, at) => at));
    });

    it("names its sections in the style's words", () => {
        const colony = wordsFor("colony");
        expect(sectionTitle("go", colony)).toBe("Go to");
        expect(sectionTitle("shortcuts", colony)).toBe("Reflexes");
        expect(sectionTitle("actions", colony)).toBe("Instincts");
        expect(sectionTitle("prompts", colony)).toBe("Pheromones");
        expect(sectionTitle("settings", colony)).toBe("Evolution Chamber");
        expect(sectionTitle("said", colony)).toBeNull();
        expect(palettePlaceholder(PLAIN)).toBe(
            "Go to a repository, task or session, or run anything",
        );
        expect(palettePlaceholder(colony)).toBe("Go to a colony, brood or spawn, or run anything");
    });
});

describe("paletteKey", () => {
    it("moves the arrows round the ends", () => {
        expect(paletteKey("ArrowDown", 2, 3, false)).toEqual({ kind: "move", active: 0 });
        expect(paletteKey("ArrowUp", 0, 3, false)).toEqual({ kind: "move", active: 2 });
    });

    it("runs the row on ↩, or waits for the core's first answer", () => {
        expect(paletteKey("Enter", 0, 3, false)).toEqual({ kind: "run" });
        expect(paletteKey("Enter", 0, 1, true)).toEqual({ kind: "wait" });
    });

    it("leaves every other key to the box", () => {
        expect(paletteKey("a", 0, 3, false)).toBeNull();
        expect(paletteKey("Escape", 0, 3, false)).toBeNull();
    });
});

describe("the room held while rows are read", () => {
    it("holds Go to's room with as many rows as the last answer listed, three before any", () => {
        expect(paletteRoom(input({ text: "re" })).go).toBe(FIRST_HELD);
        const five = answered(
            "re",
            [1, 2, 3, 4, 5].map((id) => found({ session_id: id })),
        );
        expect(paletteRoom(input({ text: "rex", found: five })).go).toBe(5);
        expect(paletteRoom(input({ text: "re", found: five })).go).toBe(0);
        // An answer of none held one row: its line that nothing was found.
        expect(paletteRoom(input({ text: "rex", found: answered("re", []) })).go).toBe(1);
    });

    it("says in Go to's place that nothing has that name, as one row that is not run", () => {
        const none = input({ text: "zzz", found: answered("zzz", []) });
        const room = paletteRoom(none);
        expect(room.goNone).toBe(true);
        const entries = paletteEntries(none);
        expect(inSection(entries, "go")).toEqual([]);
        expect(inSections(entries, room)[0]).toEqual({ kind: "none", section: "go" });
        // Nothing typed says nothing of the kind.
        expect(paletteRoom(input({ found: answered("zzz", []) })).goNone).toBe(false);
    });

    it("holds the actions' room while they are first read, with a session open only", () => {
        expect(paletteRoom(input({ actions: null, hotkeys: ONE_OPEN })).actions).toBe(FIRST_HELD);
        expect(paletteRoom(input({ actions: null })).actions).toBe(0);
        expect(paletteRoom(input({ actions: [], hotkeys: ONE_OPEN })).actions).toBe(0);
        const groups = inSections(
            paletteEntries(input({ actions: null, hotkeys: ONE_OPEN })),
            paletteRoom(input({ actions: null, hotkeys: ONE_OPEN })),
        );
        expect(groups.map((group) => [group.section, group.kind])).toEqual([
            ["shortcuts", "rows"],
            ["actions", "held"],
            ["settings", "rows"],
        ]);
    });
});

describe("the row the arrows are on", () => {
    const waiting = input({ text: "re", hotkeys: ONE_OPEN });
    const before = paletteEntries(waiting);
    const hits = [found({ kind: "project", task: null, title: "storefront" })];
    const after = paletteEntries({ ...waiting, found: answered("re", hits) });

    it("is the first until the arrows move, and stays on the row they moved to as rows come", () => {
        expect(activeAt(before, null)).toBe(0);
        const moved = before[1]?.key ?? null;
        expect(moved).toBe("hotkey:add-repository");
        // Go to's row arrives above it: the arrows stay on Add a repository.
        expect(after[activeAt(after, moved)]?.key).toBe(moved);
        expect(after[activeAt(after, null)]?.section).toBe("go");
        // A row no longer listed gives the first back.
        expect(activeAt(after, "gone")).toBe(0);
    });

    it("runs a row the arrows were moved to at once, and waits for the first row to come", () => {
        const room = paletteRoom(waiting);
        expect(enterWaits(before, null, room)).toBe(true);
        expect(enterWaits(before, "hotkey:add-repository", room)).toBe(false);
        expect(enterWaits(before, "gone", room)).toBe(true);
        const answeredRoom = paletteRoom({ ...waiting, found: answered("re", hits) });
        expect(enterWaits(after, null, answeredRoom)).toBe(false);
    });

    it("waits for the actions only when no row is listed above them", () => {
        const reading = input({
            text: "zzz",
            found: answered("zzz", []),
            actions: null,
            hotkeys: ONE_OPEN,
        });
        const entries = paletteEntries(reading);
        expect(inSection(entries, "shortcuts")).toEqual([]);
        expect(enterWaits(entries, null, paletteRoom(reading))).toBe(true);
        const listed = { ...reading, text: "", found: null };
        expect(enterWaits(paletteEntries(listed), null, paletteRoom(listed))).toBe(false);
    });
});
