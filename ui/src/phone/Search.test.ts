import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LinkStanding } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { Found, Project, SearchHit, SessionStatus } from "../api/types";
import { HostAway } from "../components/NeedsHost";
import { Touch } from "../components/touch";
import type { SearchStanding } from "../searching";
import { useStore } from "../store";
import { Search } from "./Search";
import type { Searching } from "./useSearched";

// What was found is `useSearched`'s, with a test of its own: here it is given.
let searching: Searching;
vi.mock("./useSearched", () => ({ useSearched: () => searching }));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };

const found = (id: number, title: string, closed = false): Found => ({
    kind: "session",
    project: "storefront",
    chats: false,
    task: "fix-login-redirect",
    session_id: id,
    title,
    branch: null,
    pull: null,
    pull_title: null,
    issue: null,
    put_away: false,
    closed,
});
const hit = (id: number, snippet: string): SearchHit => ({
    session_id: id,
    title: `Session ${id}`,
    project: "storefront",
    task: "fix-login-redirect",
    closed: true,
    snippet,
    by_user: true,
    matches: 1,
});

const screen = () =>
    createElement(
        Touch,
        { value: true },
        createElement(HostAway, { value: !initial.link.up }, createElement(Search)),
    );

/** The tab with this found for "log", all else as it is once both have answered. */
function drawn(
    names: Found[] | null,
    said: SearchHit[] | null,
    stands: Searching["stands"] = { names: "known", said: "known" },
): string {
    const shown = names && { words: "log", names, said };
    searching = { words: "log", shown, stands, tryAgain: () => undefined };
    return renderToStaticMarkup(screen());
}

const rows = (html: string) =>
    Array.from(html.matchAll(/<button[^>]*phone-found.*?<\/button>/gs), ([row]) => row);
const titles = (html: string) =>
    rows(html).map((row) => /phone-row-title">([^<]*)</.exec(row)?.[1]);

const NAMES = [found(1, "Fix"), found(901, "Log in", true)];
const SAID = [hit(902, "log in here")];

describe("the Search tab", () => {
    beforeEach(() => {
        Object.assign(initial, {
            projects: sampleProjects(),
            snoozeNow: Date.now(),
            searchWords: "log",
            phoneSearch: { shown: null, going: null },
        });
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("says what it finds before anything is typed, and takes no focus by itself", () => {
        searching = {
            words: "",
            shown: null,
            stands: { names: "asking", said: "asking" },
            tryAgain: () => undefined,
        };
        const html = renderToStaticMarkup(screen());
        expect(html).toContain("closed ones too");
        expect(html).not.toContain("Searching…");
        expect(html).not.toMatch(/autofocus/i);
    });

    it("lists the names, then what was said, with who said it", () => {
        const html = drawn(NAMES, SAID);
        expect(titles(html)).toEqual([
            "Fix the redirect loop after login",
            "Log in",
            "Session 902",
        ]);
        expect(html.indexOf("By name")).toBeLessThan(html.indexOf("Said in conversations"));
        expect(html).toContain("You: log in here");
    });

    it("holds room for what was said until it is there, under the names already listed", () => {
        const html = drawn(NAMES, null, { names: "known", said: "asking" });
        expect(titles(html)).toHaveLength(2);
        const [, under = ""] = html.split("Said in conversations");
        expect(under).toContain("Searching…");
        expect(under).toContain("skeleton");
        expect(html).not.toContain("Nobody said that");
    });

    it("keeps older results, all to be pressed, while the new words are asked for", () => {
        const html = drawn(NAMES, SAID, { names: "asking", said: "known" });
        expect(rows(html)).toHaveLength(3);
        expect(rows(html).join()).not.toMatch(/<button[^>]*disabled/);
        expect(html).toContain("Searching…");
        expect(html).not.toContain("skeleton");
    });

    it("says that it could not search, once, and never that nothing was found", () => {
        const html = drawn(null, null, { names: "failed", said: null });
        expect(html.match(/Could not search/g)).toHaveLength(1);
        expect(html.match(/<button[^>]*try-again/g)).toHaveLength(1);
        expect(html).not.toMatch(/Nothing by that name|Nobody said that|skeleton/);
    });

    it("says so of older results that were none, too", () => {
        const html = drawn([], [], { names: "failed", said: "known" });
        expect(html).toContain("Could not search");
        expect(html).not.toContain("Nothing by that name");
    });

    it("holds the line of names that were none, so that what was said stays where it is", () => {
        const line = (names: SearchStanding) =>
            drawn([], SAID, { names, said: "known" }).match(/<p class="phone-line">([^<]*)/)?.[1];
        expect(line("known")).toBe("Nothing by that name.");
        expect(line("asking")).toBe("Nothing by that name.");
        expect(line("failed")).toBe("\u00a0");
        initial.link = DOWN;
        expect(line("waits")).toBe("\u00a0");
    });

    it("says that it found nothing once both have answered so", () => {
        const html = drawn([], []);
        expect(html).toContain("Nothing by that name.");
        expect(html).toContain("Nobody said that.");
    });

    it("says that it waits while the Mac is away, with a field that can be typed in", () => {
        initial.link = DOWN;
        const html = drawn(null, null, { names: "waits", said: null });
        expect(html).toContain("once the Mac can be reached again");
        expect(html).not.toMatch(/Nothing by that name|Nobody said that|skeleton/);
        expect(html).toMatch(/<input[^>]*type="search"/);
        expect(html).not.toMatch(/<input[^>]*disabled/);
    });

    it("has what the Mac must reopen first off while that is away, and what is open not", () => {
        initial.link = DOWN;
        const [open = "", closed = ""] = rows(drawn(NAMES, SAID));
        expect(open).not.toMatch(/<button[^>]*disabled/);
        expect(closed).toMatch(/<button[^>]*disabled/);
        expect(closed).toContain("once the Mac can be reached");
    });

    it("has every result on as many lines, whatever its session does", () => {
        const lines = () =>
            rows(drawn(NAMES, SAID)).map((row) => row.match(/phone-row-note/g)?.length);
        for (const status of ["working", "waiting", "errored", "idle"] as const) {
            initial.projects = sampleDoing(status);
            expect(lines()).toEqual([2, 2, 2]);
        }
    });

    it("stands in SafePresses, what was said in one of its own", () => {
        expect(drawn(NAMES, SAID).match(/class="request-safe"/g)).toHaveLength(2);
    });

    it("says on the row what the Mac is doing for it", () => {
        const key = "name:session:storefront:fix-login-redirect:901";
        initial.phoneSearch = { shown: null, going: key };
        const [, going = "", other = ""] = rows(drawn(NAMES, SAID));
        expect(going).toContain("Reopening…");
        expect(going).toContain('aria-busy="true"');
        expect(other).toContain("Closed: a tap reopens it");
        expect(other).toContain('aria-busy="false"');
    });
});

/** The sample with every session doing `status`. */
function sampleDoing(status: SessionStatus): Project[] {
    return sampleProjects().map((project) => ({
        ...project,
        tasks: project.tasks.map((task) => ({
            ...task,
            sessions: task.sessions.map((session) => ({ ...session, status })),
        })),
    }));
}
