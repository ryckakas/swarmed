import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LinkStanding } from "../api/client";
import type { Found, SearchHit } from "../api/types";
import { PAUSE_MS } from "../components/useAnswerFor";
import type { PhoneSearch } from "../searching";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { type Searching, useSearched } from "./useSearched";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

const find = vi.hoisted(() => vi.fn());
const sessionsSearch = vi.hoisted(() => vi.fn());
vi.mock("../api", () => ({ api: { find, sessionsSearch } }));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
const NOTHING: PhoneSearch = { shown: null, going: null };

const names = (title: string) => [{ title } as Found];
const said = (snippet: string) => [{ snippet } as SearchHit];
const never = () => new Promise<never>(() => undefined);
const fails = () => Promise.reject(new Error("no link"));

let now: Searching;

function Probe() {
    now = useSearched();
    return null;
}

/** What the tab shows for `words` once `ms` milliseconds went by, with all answered meanwhile. */
async function typed(words: string, ms = PAUSE_MS): Promise<Searching> {
    initial.searchWords = words;
    drawnAgain(createElement(Probe));
    await vi.advanceTimersByTimeAsync(ms);
    for (let times = 0; times < 2; times++) {
        drawnAgain(createElement(Probe));
        initial.phoneSearch = useStore.getState().phoneSearch;
    }
    return now;
}

describe("useSearched", () => {
    beforeEach(() => {
        vi.useFakeTimers();
        forgotten();
        useStore.setState({ phoneSearch: NOTHING });
        initial.phoneSearch = NOTHING;
        find.mockReset().mockImplementation(async (words) => names(`called ${words}`));
        sessionsSearch.mockReset().mockImplementation(async (words) => said(`said ${words}`));
    });
    afterEach(() => {
        vi.useRealTimers();
        Object.assign(initial, before);
    });

    it("asks nothing for no words", async () => {
        expect(await typed("  ")).toMatchObject({ words: "", shown: null });
        expect(find).not.toHaveBeenCalled();
    });

    it("asks once for each, and not again for a space typed after them", async () => {
        await typed("log");
        expect(await typed("log ")).toMatchObject({
            shown: { words: "log", names: names("called log"), said: said("said log") },
            stands: { names: "known", said: "known" },
        });
        expect(find).toHaveBeenCalledExactlyOnceWith("log");
        expect(sessionsSearch).toHaveBeenCalledExactlyOnceWith("log");
    });

    it("keeps what older words found until the names came, then what was said joins", async () => {
        await typed("log");
        let named: (found: Found[]) => void = () => undefined;
        find.mockReturnValue(new Promise((resolve) => (named = resolve)));
        // What was said is there first, and waits.
        expect(await typed("log in")).toMatchObject({
            shown: { words: "log", said: said("said log") },
            stands: { names: "asking", said: "known" },
        });
        named(names("called log in"));
        expect((await typed("log in", 0)).shown).toEqual({
            words: "log in",
            names: names("called log in"),
            said: said("said log in"),
        });
    });

    it("has the names first where what was said takes longer", async () => {
        sessionsSearch.mockImplementation(never);
        expect(await typed("log")).toMatchObject({
            shown: { words: "log", names: names("called log"), said: null },
            stands: { names: "known", said: "asking" },
        });
    });

    it("has the last answer at once as the tab is opened again", async () => {
        await typed("log");
        forgotten();
        find.mockImplementation(never);
        sessionsSearch.mockImplementation(never);
        drawnAgain(createElement(Probe));
        expect(now).toMatchObject({
            shown: { words: "log", names: names("called log"), said: said("said log") },
            stands: { names: "known", said: "known" },
        });
    });

    it("says that it failed, and asks again once told to", async () => {
        find.mockImplementationOnce(fails);
        sessionsSearch.mockImplementationOnce(fails);
        const failed = await typed("log");
        expect(failed).toMatchObject({ shown: null, stands: { names: "failed", said: null } });
        failed.tryAgain();
        expect(await typed("log")).toMatchObject({
            shown: { words: "log" },
            stands: { names: "known", said: "known" },
        });
    });

    it("asks nothing while the Mac is away, and by itself once it is back", async () => {
        initial.link = DOWN;
        expect(await typed("log")).toMatchObject({ shown: null, stands: { names: "waits" } });
        expect(find).not.toHaveBeenCalled();
        initial.link = { up: true };
        expect(await typed("log")).toMatchObject({ shown: { words: "log" } });
    });

    it("asks again by itself for what failed as the link was lost", async () => {
        find.mockImplementationOnce(fails);
        sessionsSearch.mockImplementationOnce(fails);
        await typed("log");
        initial.link = DOWN;
        expect((await typed("log")).stands.names).toBe("waits");
        initial.link = { up: true };
        expect((await typed("log")).stands).toEqual({ names: "known", said: "known" });
        expect(find).toHaveBeenCalledTimes(2);
    });
});
