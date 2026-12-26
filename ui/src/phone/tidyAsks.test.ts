import { createElement } from "react";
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
import { NewTitle, SnoozeUntil } from "./Tidy";

vi.mock("react-dom", () => ({ createPortal: () => null }));
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

interface Handlers {
    onClick?(): void;
    onSubmit?(event: { preventDefault(): void }): void;
}

// What was drawn with something to press in it, in its order, so that a test without a page can.
const drawn = vi.hoisted(() => ({ buttons: [] as Handlers[], forms: [] as Handlers[] }));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Handlers, ...more: unknown[]) => {
            if (tag === "button" || tag === "form") {
                (tag === "button" ? drawn.buttons : drawn.forms).push(does);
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

describe("what a sheet says while the Mac is asked", () => {
    let refuse: (why: Error) => void;
    const slow = () =>
        new Promise<never>((_yes, no) => {
            refuse = no;
        });
    const settled = () => new Promise((done) => setTimeout(done, 0));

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
