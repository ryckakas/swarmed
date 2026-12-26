import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { Found, Project, SearchHit } from "./api/types";
import type { AnswerFor, Answering } from "./components/useAnswerFor";
import { MOST_PER_SECTION } from "./palette";
import {
    asksTheMac,
    listedKeys,
    moreNamed,
    movedParts,
    namedResults,
    nearMatch,
    partsStanding,
    type Result,
    resultLines,
    type Searched,
    type SearchStep,
    saidResults,
    searchedAfter,
    searchedWords,
    searchStanding,
} from "./searching";
import { wordsFor } from "./wording";

const words = wordsFor("plain");
const NOW = Date.now();

const session = (id: number, title: string, more: Partial<Found> = {}): Found => ({
    kind: "session",
    project: "storefront",
    chats: false,
    task: "fix-login-redirect",
    session_id: id,
    title,
    branch: "you/fix-login-redirect",
    pull: null,
    pull_title: null,
    issue: null,
    put_away: false,
    closed: false,
    ...more,
});
const task = (name: string, more: Partial<Found> = {}): Found =>
    session(0, name, { kind: "task", task: name, session_id: null, ...more });
const repository = (name: string): Found =>
    session(0, name, {
        kind: "project",
        project: name,
        task: null,
        session_id: null,
        branch: null,
    });
const hit = (id: number, snippet: string, more: Partial<SearchHit> = {}): SearchHit => ({
    session_id: id,
    title: `Session ${id}`,
    project: "storefront",
    task: "fix-login-redirect",
    closed: false,
    snippet,
    by_user: false,
    matches: 1,
    ...more,
});

const answered = <T>(of: string, found: T | null): AnswerFor<T> => ({ words: of, found });
const failed = (of: string): AnswerFor<never> => ({ words: of, found: null });

describe("the words asked for", () => {
    it("are the same with a space typed after them, and keep their case", () => {
        expect(searchedWords("  Fix   login ")).toBe("Fix login");
        expect(searchedWords("   ")).toBe("");
    });
});

describe("what is shown of the answers", () => {
    const older: Searched = {
        words: "fix",
        names: [session(1, "Fix the loop")],
        said: [hit(1, "fix it")],
    };
    const names = [session(2, "Log in")];
    const said = [hit(3, "log in here")];

    it("is nothing before the names came, and nothing once the words are gone", () => {
        expect(searchedAfter(null, "log", null, null)).toBeNull();
        expect(searchedAfter(null, "log", null, answered("log", said))).toBeNull();
        expect(searchedAfter(older, "", null, null)).toBeNull();
    });

    it("stays what older words found until the names for the new ones came, then goes at once", () => {
        const was = answered("fix", older.names);
        expect(searchedAfter(older, "log", was, answered("fix", older.said))).toBe(older);
        // What was said came first: it waits, or the names would push it down.
        expect(searchedAfter(older, "log", was, answered("log", said))).toBe(older);
        expect(searchedAfter(older, "log", answered("log", names), null)).toEqual({
            words: "log",
            names,
            said: null,
        });
        expect(searchedAfter(older, "log", answered("log", names), answered("log", said))).toEqual({
            words: "log",
            names,
            said,
        });
    });

    it("has what was said join under the names, which stay the very same", () => {
        const named = answered("log", names);
        const first = searchedAfter(null, "log", named, null);
        const then = searchedAfter(first, "log", named, answered("log", said));
        expect(then).toEqual({ words: "log", names, said });
        expect(then?.names).toBe(first?.names);
    });

    it("stays while the same words are asked again, and where that failed", () => {
        expect(searchedAfter(older, "fix", null, null)).toBe(older);
        expect(searchedAfter(older, "fix", failed("fix"), failed("fix"))).toBe(older);
    });

    it("stays what older words found where the search for the new ones failed", () => {
        expect(searchedAfter(older, "log", failed("log"), failed("log"))).toBe(older);
    });

    it("is the very same once settled, as it is worked out each time it is drawn", () => {
        const [named, heard] = [answered("log", names), answered("log", said)];
        const shown = searchedAfter(older, "log", named, heard);
        expect(searchedAfter(shown, "log", named, heard)).toBe(shown);
    });
});

describe("how it stands with a search", () => {
    const asked = (found: [] | null, asking = false) => ({
        answer: answered("fix", found),
        asking,
    });
    const nothing = { answer: null, asking: false };

    it("is asked for until it is known", () => {
        expect(searchStanding("fix", nothing, false, true)).toBe("asking");
        expect(
            searchStanding("fix", { answer: answered("fi", []), asking: true }, false, true),
        ).toBe("asking");
        expect(searchStanding("fix", asked([]), true, true)).toBe("known");
    });

    it("has failed, never found nothing, until it is asked again", () => {
        expect(searchStanding("fix", asked(null), false, true)).toBe("failed");
        // Something from before is shown, but these words were not looked for.
        expect(searchStanding("fix", asked(null), true, true)).toBe("failed");
        expect(searchStanding("fix", asked(null, true), false, true)).toBe("asking");
    });

    it("waits for the Mac while that is away, but for what is known", () => {
        expect(searchStanding("fix", nothing, false, false)).toBe("waits");
        expect(searchStanding("fix", asked(null), false, false)).toBe("waits");
        expect(searchStanding("fix", asked([]), true, false)).toBe("known");
    });
});

describe("how it stands with the two parts", () => {
    const names = [session(1, "Fix")];
    const nothing: Answering<[]> = { answer: null, asking: false };
    const under = (found: [] | null, asking = false) => ({
        answer: answered("log", found),
        asking,
    });
    const older: Searched = { words: "fix", names, said: [] };
    const stands = (shown: Searched | null, by = nothing, said = nothing, up = true) =>
        partsStanding("log", shown, by, said, up);

    it("has room held for both while nothing is shown, and why there is none said once", () => {
        expect(stands(null)).toEqual({ names: "asking", said: "asking" });
        expect(stands(null, under(null), under(null))).toEqual({ names: "failed", said: null });
        expect(stands(null, nothing, nothing, false)).toEqual({ names: "waits", said: null });
    });

    it("speaks of what was said by itself once the names are there", () => {
        const current: Searched = { words: "log", names, said: null };
        expect(stands(current, under([]))).toEqual({ names: "known", said: "asking" });
        expect(stands(current, under([]), under(null))).toEqual({ names: "known", said: "failed" });
        expect(stands({ ...current, said: [] }, under([]), under([]))).toEqual({
            names: "known",
            said: "known",
        });
    });

    it("says of older results beside the names alone what became of the new words", () => {
        expect(stands(older, under(null), under(null))).toEqual({ names: "failed", said: "known" });
        expect(stands({ ...older, said: null })).toEqual({ names: "asking", said: "asking" });
        expect(stands({ ...older, said: null }, nothing, nothing, false)).toEqual({
            names: "waits",
            said: "waits",
        });
    });
});

/** The sample with task `name` changed as `change` says. */
function sampleWith(name: string, change: Partial<Project["tasks"][number]>): Project[] {
    return sampleProjects().map((project) => ({
        ...project,
        tasks: project.tasks.map((one) => (one.name === name ? { ...one, ...change } : one)),
    }));
}

const named = (found: Found[], projects = sampleProjects()): Result[] =>
    namedResults({ words: "fix", names: found, said: null }, { projects, now: NOW, words });

describe("a result", () => {
    const [open] = named([session(1, "An older title")]);

    it("opens a session that is open, named and marked as it is by now", () => {
        expect(open).toMatchObject({
            title: "Fix the redirect loop after login",
            place: "storefront / fix-login-redirect",
            more: "you/fix-login-redirect",
            does: null,
            step: { kind: "open", sessionId: 1 },
            session: { id: 1 },
        });
    });

    it("reopens a closed one first, and says so, also where it was closed since", () => {
        for (const closed of [true, false]) {
            expect(named([session(999, "Gone", { closed })])[0]).toMatchObject({
                title: "Gone",
                does: "Closed: a tap reopens it",
                step: { kind: "reopen", sessionId: 999 },
                session: null,
            });
        }
    });

    it("opens one that was closed as it was found, and reopened since", () => {
        expect(named([session(1, "Fix", { closed: true })])[0]?.step.kind).toBe("open");
    });

    it("says that reopening brings back the task that was put away", () => {
        const projects = sampleWith("fix-login-redirect", { done_at: 1 });
        expect(named([session(999, "Gone", { closed: true })], projects)[0]?.does).toBe(
            "Closed: a tap reopens it and brings its task back",
        );
    });

    it("opens a task's first open session", () => {
        expect(named([task("fix-login-redirect")])[0]).toMatchObject({
            place: "Task · storefront",
            step: { kind: "open", sessionId: 1 },
            session: null,
            icon: { of: "task", kind: "repository" },
        });
    });

    it("leads to New for a task with none open, instead of making a session unseen", () => {
        const projects = sampleWith("fix-login-redirect", { sessions: [] });
        expect(named([task("fix-login-redirect")], projects)[0]).toMatchObject({
            does: "None open: new session",
            step: { kind: "new", project: "storefront", task: "fix-login-redirect" },
        });
    });

    it("brings such a task back first where it was put away", () => {
        const projects = sampleWith("fix-login-redirect", { sessions: [], done_at: 1 });
        expect(named([task("fix-login-redirect")], projects)[0]).toMatchObject({
            does: "None open: brings it back, new session",
            step: { kind: "bring-back", project: "storefront", task: "fix-login-redirect" },
        });
    });

    it("leads to New for a repository", () => {
        expect(named([repository("storefront")])[0]).toMatchObject({
            title: "storefront",
            place: "Repository",
            does: "New task",
            step: { kind: "new", project: "storefront", task: null },
            icon: { of: "project", kind: "repository" },
        });
    });

    it("needs the Mac only where that has to do something first", () => {
        const kinds: SearchStep[] = [
            { kind: "open", sessionId: 1 },
            { kind: "reopen", sessionId: 1 },
            { kind: "new", project: "storefront", task: null },
            { kind: "bring-back", project: "storefront", task: "docs" },
        ];
        expect(kinds.filter(asksTheMac).map(({ kind }) => kind)).toEqual(["reopen", "bring-back"]);
    });
});

describe("the two lines under a result", () => {
    const usual = { going: false, away: false };
    const closed = { closed: true, branch: "you/docs" };
    const [byName] = named([session(999, "Gone", closed)]);
    const [bySaid] = saidResults(
        { words: "vat", names: [], said: [hit(999, "a vat")] },
        { projects: sampleProjects(), now: NOW, words },
    );
    const lines = (result: Result | undefined, now: Partial<typeof usual> = {}) =>
        result && resultLines(result, { ...usual, ...now });

    it("say what a tap does where it is seen, and keep the last line for what was said", () => {
        expect(lines(byName)).toEqual([
            "storefront / fix-login-redirect",
            "Closed: a tap reopens it · you/docs",
        ]);
        expect(lines(bySaid)).toEqual([
            "Closed: a tap reopens it · storefront / fix-login-redirect",
            "a vat",
        ]);
    });

    it("say that the Mac is at it, and why nothing can be pressed while it is away", () => {
        expect(lines(byName, { going: true })?.[1]).toBe("Reopening… · you/docs");
        expect(lines(byName, { away: true })?.[1]).toContain("once the Mac can be reached");
        expect(lines(bySaid, { going: true })?.[0]).toContain("Reopening…");
    });

    it("say nothing of the Mac on one that opens without it", () => {
        const [open] = named([session(1, "Fix")]);
        expect(lines(open, { away: true })).toEqual(lines(open));
    });
});

describe("the results listed", () => {
    it("are the names that begin with the word first, and no more than fit, saying so", () => {
        const many = Array.from({ length: MOST_PER_SECTION + 1 }, (_, at) =>
            session(at + 1000, `A fix ${at}`, { closed: true }),
        );
        const names = [...many, session(1, "Fix the redirect loop after login")];
        const listed = named(names);
        expect(listed).toHaveLength(MOST_PER_SECTION);
        expect(listed[0]?.step).toEqual({ kind: "open", sessionId: 1 });
        expect(moreNamed({ words: "fix", names, said: null })).toBe(true);
        expect(moreNamed({ words: "fix", names: names.slice(2), said: null })).toBe(false);
    });

    it("say where words were said, who said them and how often, each with a key of its own", () => {
        const searched: Searched = {
            words: "vat",
            names: [session(1, "Fix")],
            said: [hit(1, "the VAT column", { by_user: true, matches: 3 }), hit(999, "a vat")],
        };
        const around = { projects: sampleProjects(), now: NOW, words };
        const said = saidResults(searched, around);
        expect(said[0]).toMatchObject({
            title: "Fix the redirect loop after login",
            place: "storefront / fix-login-redirect · 3 places",
            more: "You: the VAT column",
            does: null,
        });
        expect(said[1]).toMatchObject({ does: "Closed: a tap reopens it", more: "a vat" });
        const keys = listedKeys([...namedResults(searched, around), ...said]).split(" ");
        expect(new Set(keys).size).toBe(3);
    });

    it("are none while it is not known where the words were said", () => {
        const around = { projects: [], now: NOW, words };
        expect(saidResults({ words: "vat", names: [], said: null }, around)).toEqual([]);
    });
});

describe("what tells a part's press guard that something moved", () => {
    const around = { projects: sampleProjects(), now: NOW, words };
    const names = [session(1, "Fix the loop"), task("fix-login-redirect")];
    const shown: Searched = { words: "fix", names, said: [hit(1, "fix it")] };
    const settled = (of: string) => ({ answer: answered(of, []), asking: false });
    interface Standing {
        /** The words typed, where they are newer than those shown. */
        typed?: string;
        names?: Answering<Found[]>;
        said?: Answering<SearchHit[]>;
        up?: boolean;
        at?: typeof around;
    }
    const moved = (now: Searched = shown, standing: Standing = {}) => {
        const { typed = now.words, up = true, at = around } = standing;
        const { names = settled(typed), said = settled(typed) } = standing;
        const stands = partsStanding(typed, now, names, said, up);
        return movedParts(now, namedResults(now, at), saidResults(now, at), stands);
    };
    const before = moved();

    it("is the same while the same search is asked again, and as the link goes and comes", () => {
        const asked = { answer: answered("fix", []), asking: true };
        expect(moved(shown, { names: asked, said: asked })).toEqual(before);
        expect(moved(shown, { names: asked, said: asked, up: false })).toEqual(before);
        expect(moved(shown, { up: false })).toEqual(before);
    });

    it("is the same for older results while newer words are asked for, or wait", () => {
        const asked = { answer: answered("fix", []), asking: true };
        expect(moved(shown, { typed: "fix l", names: asked, said: asked })).toEqual(before);
        expect(moved(shown, { typed: "fix l", names: asked, said: asked, up: false })).toEqual(
            before,
        );
    });

    it("is another once a search failed, for what stands under the names too", () => {
        const lost = { answer: failed("fix"), asking: false };
        const names = moved(shown, { names: lost });
        expect(names.names).not.toBe(before.names);
        expect(names.said).not.toBe(before.said);
        const said = moved(shown, { said: lost });
        expect(said.names).toBe(before.names);
        expect(said.said).not.toBe(before.said);
    });

    it("is another once the results are others, or are for other words", () => {
        for (const now of [
            { ...shown, names: names.slice(0, 1) },
            { ...shown, words: "fix the" },
        ]) {
            expect(moved(now).names).not.toBe(before.names);
            expect(moved(now).said).not.toBe(before.said);
        }
    });

    it("is another for what was said alone as that joins or changes under the names", () => {
        const first = moved({ ...shown, said: null });
        expect(first.names).toBe(before.names);
        expect(first.said).not.toBe(before.said);
        const more = moved({ ...shown, said: [hit(1, "fix it"), hit(2, "fix that")] });
        expect(more.names).toBe(before.names);
        expect(more.said).not.toBe(before.said);
    });

    it("is another for what was said as the line that more have the name comes over it", () => {
        const many = Array.from({ length: MOST_PER_SECTION + 1 }, (_, at) => task(`fix-${at}`));
        const fits = moved({ ...shown, names: many.slice(0, MOST_PER_SECTION) });
        const over = moved({ ...shown, names: many });
        expect(over.names).toBe(fits.names);
        expect(over.said).not.toBe(fits.said);
    });

    it("is another once a tap on a result does something else, in the part it stands in", () => {
        const without = (gone: (id: number) => boolean) => ({
            ...around,
            projects: around.projects.map((project) => ({
                ...project,
                tasks: project.tasks.map((one) => ({
                    ...one,
                    sessions: one.sessions.filter(({ id }) => !gone(id)),
                })),
            })),
        });
        const closed = moved(shown, { at: without((id) => id === 1) });
        expect(closed.names).not.toBe(before.names);
        expect(closed.said).not.toBe(before.said);
        // The task has none open any more: a tap leads to New. The hit elsewhere does what it did.
        const elsewhere = { ...shown, said: [] };
        const none = moved(elsewhere, { at: without(() => true) });
        expect(none.names).not.toBe(moved(elsewhere).names);
        expect(none.said).toBe(moved(elsewhere).said);
    });
});

describe("the words found, on a line that is cut off at its end", () => {
    it("stand near its start, after a whole word or two", () => {
        const snippet = "…the export of last month did not have the VAT column in it, so";
        expect(nearMatch(snippet, "vat")).toBe("…did not have the VAT column in it, so");
    });

    it("are left as they are where they stand there already, or are not found", () => {
        expect(nearMatch("Why does the VAT go?", "VAT")).toBe("Why does the VAT go?");
        expect(nearMatch("Why does it go away, and where to?", "VAT")).toBe(
            "Why does it go away, and where to?",
        );
    });

    it("start the line where no word before them does", () => {
        expect(nearMatch(`${"a".repeat(60)}needle in hay`, "needle")).toBe("…needle in hay");
    });
});
