import { createElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import type { Session, Task } from "../api/types";
import { Touch } from "../components/touch";
import { groupPutAwaySaid, groupTaskOf } from "../groups";
import { sessionKept, taskKept } from "../pinned";
import { BRINGS_BACK, PUTTING_AWAY, putAwayDoes } from "../putAway";
import { useStore } from "../store";
import type { Tidying } from "../tidying";
import { wordsFor } from "../wording";
import { SheetRoom } from "./Sheet";
import { NewTitle, SnoozeUntil, Tidy } from "./Tidy";

// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));

// How putting a task away stands, which nothing pressed can change in what is drawn to text.
const putting = vi.hoisted(() => ({
    now: {} as { busy?: boolean; question?: ReactNode },
    onEnd: undefined as (() => void) | undefined,
}));
vi.mock("../components/PutAway", async (importOriginal) => {
    const real = await importOriginal<typeof import("../components/PutAway")>();
    const usePutAway: typeof real.usePutAway = (place, told) => {
        putting.onEnd = told.onEnd;
        return { ...real.usePutAway(place, told), ...putting.now } as ReturnType<
            typeof real.usePutAway
        >;
    };
    return { ...real, usePutAway };
});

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

const PUT_AWAY = `Put this ${words.terms.task} away`;
const BRING_BACK = `Bring this ${words.terms.task} back`;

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
        vi.useRealTimers();
    });

    it("has the same choices in the same order for every one, its task's last", () => {
        const chats = new Set(
            initial.projects.filter((one) => one.chats).flatMap((one) => one.tasks),
        );
        const free = (task: Task) => task.done_at === null && !chats.has(task) && !task.pinned;
        const [finished, of] = found(free);
        of.done_at = 1_800_000_000;
        const kinds: [Session, string[]][] = [
            [found(free)[0], [PUT_AWAY]],
            // A chat is never put away.
            [found((task) => chats.has(task))[0], []],
            [found((_task, session) => session.parent !== null)[0], [PUT_AWAY]],
            [finished, [BRING_BACK]],
        ];
        for (const [session, last] of kinds) {
            const html = sheet({ open: session.id });
            expect(labels(html)).toEqual(["Pin", "Snooze", "Rename", words.closeSession, ...last]);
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
        // At midday, as late in the evening an hour on is tomorrow, which is said with its day.
        vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 5, 10, 12) });
        initial.snoozeNow = Date.now();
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

    it("can neither be closed nor have its task put away while pinned, and says so in words", () => {
        const [session, task] = found((one) => one.done_at === null && !one.pinned);
        session.pinned = true;
        const [, , , close, away] = rows(sheet({ open: session.id }));
        expect(close).toEqual({
            label: words.closeSession,
            said: sessionKept(session),
            off: true,
        });
        expect(away).toEqual({ label: PUT_AWAY, said: taskKept(task, words), off: true });
    });

    it("says what putting its task away does, and of a group's member that all of it goes", () => {
        const [session, task] = found((one) => one.done_at === null && !one.pinned);
        const does = putAwayDoes(null);
        expect(rows(sheet({ open: session.id })).at(-1)).toEqual({
            label: PUT_AWAY,
            said: does,
            off: false,
        });
        const [chats] = initial.projects.filter((one) => one.chats);
        const [whole] = chats?.tasks ?? [];
        if (!(chats && whole)) {
            throw new Error("the sample has no chat");
        }
        Object.assign(chats, { chats: false, group: true, name: "shop" });
        task.group_task = whole.id;
        const home = groupTaskOf(initial.projects, task);
        if (!home) {
            throw new Error("it is no member");
        }
        const said = `${groupPutAwaySaid(home, words)} ${does}`;
        expect(rows(sheet({ open: session.id })).at(-1)?.said).toBe(said);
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
        const [closed, task] = found((one) => one.done_at === null && !one.pinned);
        const [reopen] = rows(sheet({ closed }));
        expect(reopen).toMatchObject({ label: words.reopen, off: false });
        expect(reopen?.said).not.toContain(words.terms.task);
        task.done_at = 1_800_000_000;
        expect(rows(sheet({ closed }))[0]?.said).toContain(`${words.terms.task} comes back too`);
    });

    it("puts its task away or brings it back all the same, but for a chat", () => {
        const [closed, task] = found((one) => one.done_at === null && !one.pinned);
        expect(labels(sheet({ closed }))).toEqual([words.reopen, PUT_AWAY]);
        task.done_at = 1_800_000_000;
        const html = sheet({ closed });
        expect(labels(html)).toEqual([words.reopen, BRING_BACK]);
        expect(rows(html).at(-1)?.said).toBe(BRINGS_BACK);
        const [chat] = initial.projects.filter((one) => one.chats).flatMap((one) => one.tasks);
        const [said] = chat?.sessions ?? [];
        if (!said) {
            throw new Error("the sample has no chat");
        }
        expect(labels(sheet({ closed: said }))).toEqual([words.reopen]);
    });

    it("cannot open an interactive helper again, and says so in words", () => {
        const [session] = found(() => true);
        const [reopen] = rows(sheet({ closed: { ...session, interactive: true } }));
        expect(reopen).toMatchObject({ label: words.reopen, off: true });
        expect(reopen?.said).toContain("not opened again");
    });
});

describe("putting a task away from its session's sheet", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
        initial.snoozeNow = Date.now();
    });
    afterEach(() => {
        Object.assign(initial, before);
        putting.now = {};
        useStore.setState({ tidying: null });
    });

    it("takes no other press while the Mac is asked who else works for it", () => {
        const [session] = found((task) => task.done_at === null && !task.pinned);
        putting.now = { busy: true };
        const asked = rows(sheet({ open: session.id }));
        expect(asked.map(({ off }) => off)).not.toContain(false);
        expect(asked.at(-1)?.label).toBe(PUTTING_AWAY);
    });

    it("draws the question in the sheet's place, never over it", () => {
        const [session] = found((task) => task.done_at === null && !task.pinned);
        putting.now = { question: "Sure?" };
        expect(sheet({ open: session.id })).toBe("Sure?");
        expect(sheet({ closed: session })).toBe("Sure?");
    });

    it("leaves neither once there is nothing to ask, but a sheet opened since", () => {
        const [session] = found((task) => task.done_at === null && !task.pinned);
        const tidying = { open: session.id };
        sheet(tidying);
        const { onEnd } = putting;
        useStore.setState({ tidying });
        onEnd?.();
        expect(useStore.getState().tidying).toBeNull();
        const next = { open: session.id };
        useStore.setState({ tidying: next });
        onEnd?.();
        expect(useStore.getState().tidying).toBe(next);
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
