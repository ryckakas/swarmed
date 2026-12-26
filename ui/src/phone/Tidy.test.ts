import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import type { Session, Task } from "../api/types";
import { Touch } from "../components/touch";
import { useStore } from "../store";
import type { Tidying } from "../tidying";
import { wordsFor } from "../wording";
import { SheetRoom } from "./Sheet";
import { NewTitle, SnoozeUntil, Tidy } from "./Tidy";

// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const words = wordsFor(undefined);

function drawn(node: ReactNode): string {
    const inRoom = createElement(SheetRoom, { value: {} as HTMLElement }, node);
    return renderToStaticMarkup(createElement(Touch, { value: true }, inRoom));
}

/** The sheet for `tidying`, as markup. */
function sheet(tidying: Tidying): string {
    initial.tidying = tidying;
    return drawn(createElement(Tidy));
}

/** The sheet's rows from the top down: what each is called, what it says under that, and if it is off. */
function rows(html: string): { label: string; said: string | undefined; off: boolean }[] {
    const found = html.matchAll(/<button[^>]*class="phone-sheet-row"([^>]*)>(.*?)<\/button>/gs);
    return Array.from(found, ([, attributes = "", inside = ""]) => {
        const [label = "", said] = Array.from(
            inside.matchAll(/<span(?: class="phone-row-note")?>([^<]+)</g),
            ([, words]) => words,
        );
        return { label, said, off: attributes.includes("disabled") };
    });
}

const labels = (html: string) => rows(html).map(({ label }) => label);

/** The first session of a task `which` holds for, and that task. */
function found(which: (task: Task, session: Session) => boolean): [Session, Task] {
    for (const task of initial.projects.flatMap((project) => project.tasks)) {
        const session = task.sessions.find((one) => which(task, one));
        if (session) {
            return [session, task];
        }
    }
    throw new Error("the sample has none");
}

describe("the sheet of an open session", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
        // Before any snooze of the sample ends.
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("has the same choices in the same order for every one, none of them off", () => {
        const chats = new Set(
            initial.projects.filter((one) => one.chats).flatMap((one) => one.tasks),
        );
        const [finished, of] = found((task) => task.done_at === null && !chats.has(task));
        of.done_at = 1_800_000_000;
        const kinds = [
            found((task) => task.done_at === null && !chats.has(task)),
            found((task) => chats.has(task)),
            found((_task, session) => session.parent !== null),
            [finished],
        ];
        for (const [session] of kinds) {
            const html = sheet({ open: session.id });
            const pin = session.pinned ? "Unpin" : "Pin";
            expect(labels(html)).toEqual([pin, "Snooze", "Rename"]);
            expect(rows(html).some(({ off }) => off)).toBe(false);
            // What cannot be taken back stays on the Mac.
            expect(html).not.toMatch(/Delete|Remove/);
        }
    });

    it("says whose it is, and where", () => {
        const [session, task] = found((one) => one.done_at === null);
        const html = sheet({ open: session.id });
        expect(html).toMatch(new RegExp(`<h2[^>]*>${session.title}<`));
        expect(html).toMatch(new RegExp(`phone-sheet-about"[^>]*>[^<]* / ${task.name}<`));
    });

    it("takes the pin off one that has it, and says until when one sleeps", () => {
        const [session] = found((task) => task.done_at === null);
        session.pinned = true;
        session.snoozed_until = Math.floor(Date.now() / 1000) + 3600;
        const [pin, snooze] = rows(sheet({ open: session.id }));
        expect(pin?.label).toBe("Unpin");
        const wake = words.wake.toLowerCase();
        expect(snooze?.said).toMatch(
            new RegExp(`^Until \\d.*: ${wake} it, or choose another time$`),
        );
    });

    it("goes with its session", () => {
        expect(sheet({ open: -1 })).toBe("");
        initial.tidying = null;
        expect(drawn(createElement(Tidy))).toBe("");
    });
});

describe("the sheet of a closed session", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("reopens it, and says that a finished task comes back with it", () => {
        const [closed, task] = found((one) => one.done_at === null);
        const [reopen, ...more] = rows(sheet({ closed }));
        expect(more).toEqual([]);
        expect(reopen).toMatchObject({ label: words.reopen, off: false });
        expect(reopen?.said).not.toContain(words.terms.task);
        task.done_at = 1_800_000_000;
        expect(rows(sheet({ closed }))[0]?.said).toContain(`${words.terms.task} comes back too`);
    });

    it("cannot open an interactive helper again, and says so in words", () => {
        const [session] = found(() => true);
        const [reopen] = rows(sheet({ closed: { ...session, interactive: true } }));
        expect(reopen).toMatchObject({ label: words.reopen, off: true });
        expect(reopen?.said).toContain("not opened again");
    });
});

describe("what the sheet asks", () => {
    const asked = (session: Session) => ({
        session,
        busy: false,
        run: () => Promise.resolve(),
        onDone: () => undefined,
    });

    beforeEach(() => {
        initial.projects = sampleProjects();
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    it("of a snooze says that the agent goes on, and offers to wake only one that sleeps", () => {
        const [session] = found((task) => task.done_at === null);
        const awake = drawn(createElement(SnoozeUntil, asked(session)));
        expect(awake).toMatch(/is\s+not stopped/);
        expect(awake).not.toContain("sidebar");
        expect(awake).not.toContain(" now<");
        const until = Math.floor(Date.now() / 1000) + 3600;
        const asleep = { ...session, snoozed_until: until };
        expect(drawn(createElement(SnoozeUntil, asked(asleep)))).toContain(" now<");
    });

    it("of a title starts with the one it has", () => {
        const [session] = found((task) => task.done_at === null);
        const html = drawn(createElement(NewTitle, asked({ ...session, title: "The old one" })));
        expect(html).toContain('value="The old one"');
        expect(html).toMatch(/<button type="submit"(?![^>]*disabled)/);
        const none = drawn(createElement(NewTitle, asked({ ...session, title: "" })));
        expect(none).toMatch(/<button type="submit"[^>]*disabled/);
        expect(none).toContain("A title needs a letter or more");
    });
});
