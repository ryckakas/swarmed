import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LINK_UP, type LinkStanding } from "../api/client";
import { createMockApi, sampleProjects } from "../api/mock";
import type { AgentInfo, AgentSetup } from "../api/types";
import { CHATS } from "../chats";
import { HostAway } from "../components/NeedsHost";
import { Touch } from "../components/touch";
import { type NewPlace, type NewStarted, NO_CHOICES, placeKey } from "../phoneNew";
import { NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { capitalized, wordsFor } from "../wording";
import { New } from "./New";
import { AgentSheet, SettingsSheet, WhereSheet } from "./NewSheet";
import { SheetRoom } from "./Sheet";
import { type New as Now, useNew } from "./useNew";

// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));
// Read by an effect, of which none runs in what is drawn to text: here they are given.
const read = vi.hoisted(() => ({ agents: [] as AgentInfo[], missing: [] as AgentSetup[] }));
vi.mock("../components/options", async (original) => ({
    ...(await original<typeof import("../components/options")>()),
    useAgents: () => read.agents,
    useNotInstalled: () => read.missing,
}));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
const words = wordsFor(undefined);

const shop = sampleProjects().find(({ chats, group, tasks }) => !(chats || group) && tasks[0]);
const task = shop?.tasks.find(({ sessions }) => sessions.length > 0);
if (!(shop && task)) {
    throw new Error("the sample has no repository with a session");
}
const HOME: NewPlace = { home: shop.name };
const IN_TASK: NewPlace = { home: shop.name, task: task.id };
const typed = (text: string) => ({ ...NO_DRAFT, text });

function around(node: ReactNode): string {
    const room = createElement(SheetRoom, { value: {} as HTMLElement }, node);
    const away = createElement(HostAway, { value: !initial.link.up }, room);
    return renderToStaticMarkup(createElement(Touch, { value: true }, away));
}

/** New at `place`, with `text` in its box and `started` said of the last start there. */
function drawn(place: NewPlace, text = "", started?: NewStarted): string {
    initial.phoneNew = place;
    if (place.task === undefined) {
        initial.newTaskDrafts = { [place.home]: typed(text) };
    } else {
        initial.newSessionDrafts = { [place.task]: typed(text) };
    }
    initial.newStarted = started ? { [placeKey(place)]: started } : {};
    return around(createElement(New));
}

const strip = (html: string) =>
    html
        .replace(/<[^>]*>/g, " ")
        .replace(/\s+/g, " ")
        .trim();
const part = (html: string, name: string) =>
    new RegExp(`<(\\w+)[^>]*class="[^"]*${name}[^"]*"[^>]*>.*?</\\1>`, "s").exec(html)?.[0] ?? "";
const start = (html: string) => {
    const button = part(html, "phone-new-start");
    return { said: strip(button), off: /<button[^>]*disabled/.test(button) };
};
const note = (html: string) => strip(part(html, "phone-new-note"));

describe("the New tab", () => {
    beforeEach(async () => {
        read.agents = await createMockApi("?remote").agents();
        read.missing = [];
        Object.assign(initial, { projects: sampleProjects(), link: LINK_UP });
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("starts a chat until a place was chosen, and says what Start does before it is pressed", () => {
        const html = drawn({ home: CHATS });
        expect(start(html)).toEqual({ said: `New ${words.chat}`, off: true });
        expect(note(html)).toBe(words.newChatHint);
        expect(html).toContain(words.noRepository);
        expect(html).toMatch(/aria-label="Settings: [^"]+"/);
        expect(html).not.toMatch(/autofocus/i);
        expect(start(drawn({ home: CHATS }, "What is it?")).off).toBe(false);
    });

    it("is named for a task, and for a session in one, with a way off that", () => {
        expect(start(drawn(HOME, "Fix it"))).toEqual({ said: words.startTask, off: false });
        const html = drawn(IN_TASK, "Test it");
        expect(start(html)).toEqual({ said: words.newSession, off: false });
        expect(html).toContain(`aria-label="Not in ${task.name}"`);
        expect(drawn(HOME)).not.toContain('aria-label="Not in');
    });

    it("keeps the room of the agent's row while they are read, and has none for a single one", () => {
        const rows = (html: string) => html.match(/<button[^>]*phone-new-row/g)?.length;
        expect(rows(drawn(HOME))).toBe(2);
        const [one] = read.agents;
        read.agents = [];
        expect(rows(drawn(HOME))).toBe(2);
        expect(drawn(HOME)).toContain("skeleton");
        read.agents = one ? [one] : [];
        expect(rows(drawn(HOME))).toBe(1);
    });

    it("says of an agent that is not installed that it is not, and lets it be started on", async () => {
        const setups = await createMockApi("?remote").agentSetups();
        read.missing = setups.filter(({ installed }) => installed === null);
        expect(strip(drawn(HOME, "Fix it"))).not.toContain("not installed");
        const key = placeKey(HOME);
        initial.newChoices = { [key]: { ...NO_CHOICES, agent: "codex" } };
        const html = drawn(HOME, "Fix it");
        expect(strip(html)).toContain(
            `Codex ${capitalized(words.terms.agent)}, not installed on the Mac`,
        );
        expect(start(html).off).toBe(false);
        // The only agent there is has its row for it, which it has none of otherwise.
        read.agents = read.agents.filter(({ id }) => id === "codex");
        expect(strip(drawn(HOME, "Fix it"))).toContain("not installed on the Mac");
    });

    it("shows the photos being made for it, says so, and has no Start before they are", () => {
        const image = {
            key: 1,
            format: "jpeg" as const,
            data: "AAAA",
            photo: { id: 1, step: 0, size: { width: 4, height: 3 } },
        };
        const making = { ...typed("Look at these"), images: [image], making: [{ id: 2 }] };
        initial.phoneNew = HOME;
        initial.newTaskDrafts = { [HOME.home]: making };
        const html = around(createElement(New));
        expect(html).toContain("photo-making");
        expect(strip(html)).toContain("Making 1 photo smaller…");
        expect(html.match(/aria-label="Remove[^"]*"/g)).toHaveLength(2);
        expect(start(html).off).toBe(true);
        initial.newTaskDrafts = { [HOME.home]: { ...making, making: undefined } };
        const made = around(createElement(New));
        expect(strip(made)).toMatch(/1 photo, .* of about \d+ MB/);
        expect(start(made).off).toBe(false);
    });

    it("can only be read while its own start goes on, and says what that is at", () => {
        initial.creating = { [HOME.home]: "" };
        const naming = drawn(HOME, "Fix it");
        expect(note(naming)).toBe(words.namingTask);
        expect(naming).toMatch(/<textarea[^>]*readOnly/i);
        expect(naming).not.toMatch(/<textarea[^>]*disabled/);
        expect(start(naming).off).toBe(true);
        initial.creating = { [HOME.home]: "fix-it" };
        expect(note(drawn(HOME, "Fix it"))).toContain(words.settingUp("fix-it"));
        // Beside it another place can be started at.
        const beside = drawn({ home: CHATS }, "What is it?");
        expect(start(beside).off).toBe(false);
        expect(beside).not.toMatch(/<textarea[^>]*readOnly/i);
    });

    it("says what is known of a start whose answer was lost, and when it can be started again", () => {
        const sent = typed("Fix it");
        const asked = drawn(HOME, "Fix it", { known: "asked", words: sent });
        expect(note(asked)).toBe("The Mac did not say whether it started this.");
        expect(start(asked).off).toBe(true);
        const missing = drawn(HOME, "Fix it", { known: "missing", words: sent });
        expect(note(missing)).toContain("may still come");
        expect(start(missing)).toEqual({ said: "Start it again", off: false });
        const sought = drawn(HOME, "Fix it", { known: "sought", words: sent });
        expect(note(sought)).toBe("Finding out whether the Mac started this…");
        expect(start(sought).off).toBe(true);
        const gone = drawn(HOME, "Fix it", { known: "gone", words: sent });
        expect(note(gone)).toContain("no longer knows what came of it");
        expect(start(gone)).toEqual({ said: words.startTask, off: true });
        const undone = drawn(HOME, "Fix it", { known: "not_done", words: sent });
        expect(note(undone)).toBe("The Mac did not get this, so nothing was started.");
        expect(start(undone)).toEqual({ said: "Start it again", off: false });
        const other = drawn(HOME, "Something else", { known: "missing", words: sent });
        expect(start(other)).toEqual({ said: words.startTask, off: false });
    });

    it("leads to what was started, and says where words are that were not sent", () => {
        const session = task.sessions[0];
        const there = { known: "there" as const, session: session?.id ?? 0 };
        const html = drawn(HOME, "", { ...there, lost: false, unsent: false });
        expect(note(html)).toBe(`Started: ${session?.title} Open`);
        expect(note(drawn(HOME, "", { ...there, lost: true, unsent: false }))).toBe(
            "The Mac started it. Open",
        );
        expect(note(drawn(IN_TASK, "", { ...there, lost: true, unsent: true }))).toContain(
            "not sent yet",
        );
    });

    it("has a field to type in and all to choose while the Mac is away, but no Start", () => {
        initial.link = DOWN;
        const html = drawn(HOME, "Fix it");
        expect(note(html)).toContain("when the Mac can be reached");
        expect(html).toMatch(/<fieldset[^>]*disabled=""[^>]*><button[^>]*phone-new-start/);
        expect(html).not.toMatch(/<textarea[^>]*(disabled|readonly)/i);
        expect(html).not.toMatch(/<button[^>]*phone-new-(row|settings)[^>]*disabled/);
    });

    describe("in its sheets", () => {
        const sheet = (Shown: typeof WhereSheet, place: NewPlace) => {
            initial.phoneNew = place;
            const Drawn = () => {
                const now: Now = useNew();
                return createElement(Shown, { now, onClose: () => undefined });
            };
            const html = around(createElement(Drawn));
            return Array.from(
                html.matchAll(/<button[^>]*phone-sheet-row.*?<\/button>/gs),
                ([row]) => ({
                    said: strip(row),
                    chosen: row.includes('aria-pressed="true"'),
                }),
            );
        };

        it("marks the places that hold words, and lists the tasks that do", () => {
            initial.newTaskDrafts = { [HOME.home]: typed("Fix it") };
            initial.newSessionDrafts = { [task.id]: typed("Test it") };
            const rows = sheet(WhereSheet, { home: CHATS });
            expect(rows[0]).toEqual({ said: words.noRepository, chosen: true });
            const holding = rows.filter(({ said }) => said.includes("Holds words"));
            expect(holding.map(({ said }) => said)).toEqual([
                expect.stringContaining(HOME.home),
                expect.stringContaining(task.name),
            ]);
            expect(rows.filter(({ chosen }) => chosen)).toHaveLength(1);
        });

        it("marks the agent chosen", () => {
            const rows = sheet(AgentSheet, HOME);
            expect(rows).toHaveLength(read.agents.length);
            expect(rows.filter(({ chosen }) => chosen)).toHaveLength(1);
        });

        it("says which agents are not installed", async () => {
            const setups = await createMockApi("?remote").agentSetups();
            read.missing = setups.filter(({ id }) => id === "codex");
            const noted = sheet(AgentSheet, HOME).filter(({ said }) => said.includes("installed"));
            expect(noted.map(({ said }) => said)).toEqual(["Codex Not installed on the Mac"]);
        });

        it("has a row for each setting, none of a repository for a session in a task", () => {
            const said = (place: NewPlace) => sheet(SettingsSheet, place).map((row) => row.said);
            const branch = capitalized(words.terms.branch);
            expect(said(HOME).some((row) => row.startsWith("Permissions"))).toBe(true);
            expect(said(HOME).some((row) => row.startsWith(branch))).toBe(true);
            expect(said(IN_TASK).some((row) => row.startsWith(branch))).toBe(false);
        });
    });
});
