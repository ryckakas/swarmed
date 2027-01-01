import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppShare, LinkStanding } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { Project, Session } from "../api/types";
import { BackLayers, Layers, type PageHistory } from "../back";
import { CHATS } from "../chats";
import { HostAway } from "../components/NeedsHost";
import { Touch } from "../components/touch";
import { NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { capitalized, wordsFor } from "../wording";
import { ShareSheet } from "./ShareSheet";
import { SheetRoom } from "./Sheet";
import { useShare } from "./share";

vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote&app") };
});
// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const asks = useShare.getInitialState();
const words = wordsFor(undefined);
const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
const NO_HISTORY: PageHistory = {
    state: () => null,
    push: () => undefined,
    go: () => undefined,
    onArrived: () => undefined,
};
const SHARE: AppShare = { id: 3, hasText: true, images: 2, again: false };
const BELOW = "Goes below what is there already.";

function drawn(more: Partial<NonNullable<typeof asks.asked>> = {}): string {
    asks.asked = { share: SHARE, going: false, problem: null, ...more };
    const layers = new Layers(NO_HISTORY);
    const room = createElement(
        SheetRoom,
        { value: {} as HTMLElement },
        createElement(BackLayers, { value: layers }, createElement(ShareSheet)),
    );
    const away = createElement(HostAway, { value: !initial.link.up }, room);
    return renderToStaticMarkup(createElement(Touch, { value: true }, away));
}

const strip = (html: string) =>
    html
        .replace(/<[^>]*>/g, " ")
        .replace(/\s+/g, " ")
        .trim();
/** Each row from the top down: its label, what it says under that, and whether it is off. */
function rows(html: string) {
    const found = html.matchAll(/<button[^>]*class="phone-sheet-row"([^>]*)>(.*?)<\/button>/gs);
    return Array.from(found, ([, attributes = "", inside = ""]) => {
        const [label = "", note] = Array.from(
            inside.matchAll(/<span(?: class="phone-row-note")?>([^<]+)</g),
            ([, said]) => said,
        );
        return { label, note, off: attributes.includes("disabled") };
    });
}
const row = (html: string, label: string) => rows(html).find((one) => one.label === label);

/** The sample's repository with tasks, alone, with these sessions in its first task. */
function only(sessions: Partial<Session>[], more: Partial<Project> = {}): Project[] {
    const shop = sampleProjects().find(
        ({ chats, group, tasks }) => !(chats || group) && tasks[0]?.sessions[0],
    );
    const task = shop?.tasks[0];
    const session = task?.sessions[0];
    if (!(shop && task && session)) {
        throw new Error("the sample has no repository with a session");
    }
    const all = sessions.map((one) => ({ ...session, interactive: false, ...one }));
    return [
        {
            ...shop,
            name: "garden",
            tasks: [{ ...task, name: "shed", archived: false, done_at: null, sessions: all }],
            ...more,
        },
    ];
}

beforeEach(() => {
    Object.assign(initial, { projects: sampleProjects(), load: "ready" });
});
afterEach(() => {
    Object.assign(initial, before);
    asks.asked = null;
});

describe("the sheet for what another app shared", () => {
    it("is not there while nothing waits", () => {
        drawn();
        asks.asked = null;
        expect(renderToStaticMarkup(createElement(ShareSheet))).toBe("");
    });

    it("says what waits and on which host, and that nothing is sent", () => {
        const html = drawn();
        expect(html).toMatch(/<h2[^>]*>Where on Studio\?<\/h2>/);
        expect(strip(html)).toContain(
            "Text and 2 images were shared from another app. Choose a message to add this to. Nothing is sent.",
        );
        const again = drawn({ share: { ...SHARE, again: true } });
        expect(strip(again)).toContain("You may have put it somewhere already.");
        expect(strip(again)).not.toMatch(/you shared/i);
    });

    it("offers what can be started, then the sessions, the one at work last first, then Drop", () => {
        initial.projects = only([
            { id: 1, title: "Roof", active_at: 10 },
            { id: 2, title: "Door", active_at: 30 },
            { id: 3, title: "Helper", active_at: 40, interactive: true },
            { id: 4, title: "", active_at: 20 },
        ]);
        const html = drawn();
        expect(rows(html).map(({ label }) => label)).toEqual([
            `New ${words.chat}`,
            `${words.startTask} in garden`,
            "Door",
            words.untitled,
            "Roof",
            "Drop it",
        ]);
        expect(row(html, "Door")).toEqual({ label: "Door", note: "garden / shed", off: false });
        expect(html).toContain(`<h3 class="phone-new-group">${capitalized(words.sessions)}</h3>`);
        expect(html).not.toContain("aria-pressed");
    });

    it("leaves out what is put away, and leads on to several repositories", () => {
        const [garden] = only([{ id: 1, title: "Roof" }]);
        if (garden === undefined) {
            throw new Error("there is no garden");
        }
        const tasks = garden.tasks.map((task) => ({ ...task, done_at: 1 }));
        initial.projects = [garden, { ...garden, id: 99, name: "attic", tasks }];
        const labels = rows(drawn()).map(({ label }) => label);
        expect(labels).toEqual([`New ${words.chat}`, `${words.startTask}…`, "Roof", "Drop it"]);
    });

    it("says where something is typed already, and does not offer what is being started", () => {
        initial.projects = only([{ id: 1, title: "Roof" }]);
        initial.drafts = { 1: { ...NO_DRAFT, text: "half" } };
        initial.newTaskDrafts = { [CHATS]: { ...NO_DRAFT, text: "half" } };
        initial.creating = { garden: "" };
        const html = drawn();
        expect(row(html, "Roof")?.note).toBe(`garden / shed. ${BELOW}`);
        expect(row(html, `New ${words.chat}`)?.note).toBe(BELOW);
        expect(row(html, `${words.startTask} in garden`)).toMatchObject({
            note: "Being started",
            off: true,
        });
    });

    it("can be searched where there are many sessions", () => {
        const many = Array.from({ length: 31 }, (_, at) => ({ id: at + 1, title: `s${at}` }));
        initial.projects = only(many.slice(1));
        expect(drawn()).not.toContain('type="search"');
        initial.projects = only(many);
        expect(drawn()).toContain('type="search"');
    });

    it("keeps its rows' room before there is a listing, and can drop it by then", () => {
        Object.assign(initial, { projects: [], load: "loading" });
        const html = drawn();
        expect(html).toContain('aria-busy="true"');
        expect(html).toContain("skeleton");
        expect(rows(html)).toEqual([
            {
                label: "Drop it",
                note: "If you did not share this, or no longer want it.",
                off: false,
            },
        ]);
    });

    it("works without the Mac, as all of it is in here", () => {
        initial.link = DOWN;
        const html = drawn();
        expect(rows(html).filter(({ off }) => off)).toEqual([]);
        expect(html).not.toMatch(/<fieldset[^>]*disabled/);
    });

    it("moves while the app hands it over, with nothing to press but its close", () => {
        const html = drawn({ going: true });
        expect(strip(html)).toContain("Getting it from the phone app…");
        expect(html).toContain("incubating");
        expect(rows(html).every(({ off }) => off)).toBe(true);
        expect(html).toMatch(/<button[^>]*aria-label="Close"[^>]*>/);
    });

    it("says what went wrong over what can be chosen still", () => {
        const html = drawn({ problem: "That is no longer there." });
        expect(html).toMatch(/role="alert"[^>]*>That is no longer there\.</);
        expect(rows(html).some(({ off }) => off)).toBe(false);
    });
});
