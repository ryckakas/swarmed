import { createElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { sampleProjects } from "../api/mock";
import type { Session } from "../api/types";
import { Touch } from "../components/touch";
import { useSaidHere } from "../components/useSaidHere";
import { snoozeChoices, snoozeHours, wakeTime } from "../snooze";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { wordsFor } from "../wording";
import { SheetRoom } from "./Sheet";
import { NewTitle, SnoozeUntil, Tidy } from "./Tidy";

// A portal cannot be drawn without a page: what a sheet holds is drawn where it stands.
vi.mock("react-dom", () => ({ createPortal: (children: ReactNode) => children }));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

interface Handlers {
    onClick?(): void;
    onSubmit?(event: { preventDefault(): void }): void;
    onChange?(event: { target: { value: string } }): void;
    value?: string;
}

// What was drawn with something to press in it, in its order, so that a test without a page can.
const drawn = vi.hoisted(() => ({
    buttons: [] as Handlers[],
    forms: [] as Handlers[],
    inputs: [] as Handlers[],
}));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Handlers, ...more: unknown[]) => {
            if (tag === "button" || tag === "form" || tag === "input") {
                drawn[`${tag}s`].push(does);
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const words = wordsFor(undefined);
const onDone = vi.fn();
let session: Session;
let asks: typeof SnoozeUntil | typeof NewTitle;

/** What the sheet asks, with what it keeps while the Mac is asked. */
function Asked() {
    const { busy, run } = useSaidHere();
    return createElement(asks, { session, busy, run, onDone });
}

/** What each button says now, from the top down, and whether it is off. */
function buttons(): { said: string; off: boolean }[] {
    drawn.buttons = [];
    drawn.forms = [];
    const html = drawnAgain(createElement(Touch, { value: true }, createElement(Asked)));
    const found = html.matchAll(/<button\b([^>]*)>(.*?)<\/button>/gs);
    return Array.from(found, ([, attributes = "", inside = ""]) => ({
        said: inside
            .replace(/<span data-said="false">[^<]*<\/span>/g, "")
            .replace(/<[^>]*>/g, " ")
            .replace(/\s+/g, " ")
            .trim(),
        off: attributes.includes("disabled"),
    }));
}

const saidBy = (all: { said: string }[]) => all.map(({ said }) => said);

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const store = () => useStore.getState();
const settled = () => new Promise((done) => setTimeout(done, 0));

describe("a title half typed in the sheet of its session", () => {
    /** Draws the sheet as the store has it now. */
    const sheet = () => {
        Object.assign(initial, store());
        Object.assign(drawn, { buttons: [], forms: [], inputs: [] });
        const room = createElement(SheetRoom, { value: {} as HTMLElement }, createElement(Tidy));
        return drawnAgain(createElement(Touch, { value: true }, room));
    };
    const rename = (title: string) => {
        const rows = sheet().split("<button").slice(1);
        drawn.buttons[rows.findIndex((row) => row.includes("Rename"))]?.onClick?.();
        sheet();
        drawn.inputs[0]?.onChange?.({ target: { value: title } });
        sheet();
    };
    const close = () => drawn.buttons[0]?.onClick?.();
    const typed = () => store().titleDrafts[3]?.typed;

    beforeEach(() => {
        forgotten();
        vi.stubGlobal("document", {
            addEventListener: () => undefined,
            removeEventListener: () => undefined,
        });
        useStore.setState({
            projects: sampleProjects(),
            snoozeNow: Date.now(),
            titleDrafts: {},
            tidying: { open: 3 },
            problem: null,
        });
    });
    afterEach(() => {
        forgotten();
        vi.restoreAllMocks();
        vi.unstubAllGlobals();
        useStore.setState({ projects: [], titleDrafts: {}, tidying: null, problem: null });
        Object.assign(initial, before);
    });

    it("is kept from its first change on, and dropped as the sheet closes", () => {
        rename("Fix the login");
        expect(typed()).toBe("Fix the login");
        expect(drawn.inputs[0]?.value).toBe("Fix the login");
        close();
        expect(store()).toMatchObject({ titleDrafts: {}, tidying: null });
    });

    it("is dropped once it is saved, and stays with what went wrong where it was not", async () => {
        const saves = vi.spyOn(api, "sessionRename").mockRejectedValueOnce(new Error("no answer"));
        rename("Fix the login");
        drawn.forms[0]?.onSubmit?.({ preventDefault: () => undefined });
        await settled();
        expect(sheet()).toMatch(/role="alert">[^<]*no answer/);
        expect(drawn.inputs[0]?.value).toBe("Fix the login");
        saves.mockResolvedValueOnce({} as Session);
        drawn.forms[0]?.onSubmit?.({ preventDefault: () => undefined });
        await settled();
        expect(store()).toMatchObject({ titleDrafts: {}, tidying: null });
    });

    it("is back, and what the sheet opens on, where it was closed before saving it failed", async () => {
        vi.spyOn(api, "sessionRename").mockRejectedValueOnce(new Error("no answer"));
        rename("Fix the login");
        drawn.forms[0]?.onSubmit?.({ preventDefault: () => undefined });
        close();
        forgotten();
        await settled();
        expect(typed()).toBe("Fix the login");
        expect(store().problem).toContain("no answer");
        store().askToTidy({ open: 3 });
        sheet();
        expect(drawn.inputs[0]?.value).toBe("Fix the login");
        // And of another session it says nothing.
        forgotten();
        store().askToTidy({ open: 4 });
        sheet();
        expect(drawn.inputs).toEqual([]);
    });
});

describe("what a sheet says while the Mac is asked", () => {
    let refuse: (why: Error) => void;
    const slow = () =>
        new Promise<never>((_yes, no) => {
            refuse = no;
        });

    beforeEach(() => {
        forgotten();
        onDone.mockReset();
        const [first] = sampleProjects()
            .flatMap((project) => project.tasks)
            .flatMap((task) => task.sessions);
        if (!first) {
            throw new Error("the sample has no session");
        }
        session = { ...first, title: "The old one" };
        vi.spyOn(api, "sessionSnooze").mockImplementation(slow);
        vi.spyOn(api, "sessionRename").mockImplementation(slow);
    });
    afterEach(() => vi.restoreAllMocks());

    it("of a snooze is said by the choice that was pressed, in place of its time", async () => {
        asks = SnoozeUntil;
        const now = new Date();
        const choices = snoozeChoices(now, snoozeHours(useStore.getInitialState().settings));
        const times = choices.map(({ label, at }) => `${label} ${wakeTime(at, now)}`);
        const before = buttons();
        expect(saidBy(before)).toEqual([...times, "Snooze"]);
        drawn.buttons[1]?.onClick?.();
        const out = buttons();
        expect(saidBy(out)).toEqual([
            times[0],
            `${choices[1]?.label} Snoozing…`,
            ...times.slice(2),
            "Snooze",
        ]);
        expect(out.every(({ off }) => off)).toBe(true);
        refuse(new Error("no such session"));
        await settled();
        expect(buttons()).toEqual(before);
        expect(onDone).not.toHaveBeenCalled();
    });

    it("of a time of one's own is said by its button alone, though a choice has the same", () => {
        asks = SnoozeUntil;
        const before = saidBy(buttons());
        drawn.buttons.at(-1)?.onClick?.();
        expect(saidBy(buttons())).toEqual([...before.slice(0, -1), "Snoozing…"]);
    });

    it("of waking it is said by that button", () => {
        asks = SnoozeUntil;
        session = { ...session, snoozed_until: Math.floor(Date.now() / 1000) + 3600 };
        const [wake, ...others] = saidBy(buttons());
        expect(wake).toBe(`${words.wake} now`);
        drawn.buttons[0]?.onClick?.();
        expect(saidBy(buttons())).toEqual(["Waking…", ...others]);
        expect(api.sessionSnooze).toHaveBeenCalledExactlyOnceWith(session.id, null);
    });

    it("of a title is said by the button that saves it", async () => {
        asks = NewTitle;
        expect(buttons()).toEqual([{ said: "Save", off: false }]);
        session = { ...session, title: "Another meanwhile" };
        buttons();
        drawn.forms[0]?.onSubmit?.({ preventDefault: () => undefined });
        expect(buttons()).toEqual([{ said: "Saving…", off: true }]);
        expect(api.sessionRename).toHaveBeenCalledExactlyOnceWith(session.id, "The old one");
        refuse(new Error("no such session"));
        await settled();
        expect(buttons()).toEqual([{ said: "Save", off: false }]);
    });
});
