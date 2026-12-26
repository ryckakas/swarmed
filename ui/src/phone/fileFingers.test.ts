import { createElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import { CONVERSATION_SHOWN, type FileShown, useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { findSession } from "../tree";
import type { DiffRead } from "../useChanges";
import { FilePage } from "./FilePage";
import { Fingers } from "./hold";
import { OnGlass } from "./useHold";

// What an open file tells of itself to what listens to the fingers (`hold.ts`), whose rules have
// tests of their own: when something else came under them, and which box a tap may only stop.

// With effects that run, as only those tell it.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));
vi.mock("./useFocusBack", () => ({ useFocusBack: () => undefined }));
const reads = vi.hoisted(() => ({ said: null as object | null }));
vi.mock("../useKeptRead", async (original) => ({
    ...(await original<typeof import("../useKeptRead")>()),
    useKeptRead: () => reads.said,
}));
// The foot is one or the other, and what is drawn is to ask for the same hooks each time.
vi.mock("./ReviewFoot", () => ({ ReviewFoot: () => null }));
vi.mock("./CommentPanel", () => ({ CommentPanel: () => null }));

type Does = Record<string, unknown>;

/** The box of the lines, as far as the file asks anything of it. */
const BOX = {
    scrollTop: 0,
    scrollLeft: 0,
    clientHeight: 0,
    scrollTo: () => undefined,
    querySelector: () => null,
};

// No page is there: what the parts hand to React is noted as they are drawn, and the box put where
// React would.
const parts: { tag: unknown; does: Does }[] = [];
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.push({ tag, does });
            if (does.className === "phone-file-box") {
                (does.ref as { current: unknown }).current = BOX;
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const SESSION = 1;
const FILE: FileShown = {
    taskId: 1,
    source: { kind: "task", project: "storefront", task: "fix-login-redirect" },
    path: "src/auth/login.ts",
    at: null,
};
const read = (version: number, lines: string): DiffRead => ({
    version,
    diff: { text: `@@ -0,0 +1,2 @@\n${lines}`, truncated: false, ignored: false },
});

const fileNow = () => useStore.getState().phoneShows[SESSION]?.file ?? null;

let fingers: Fingers;

/** Draws the file as the store has it by now, until nothing of it changes any more. */
function drawn(): string {
    const session = findSession(useStore.getInitialState().projects, SESSION);
    const file = fileNow();
    if (session === undefined || file === null) {
        throw new Error("no file is open");
    }
    const page = createElement(FilePage, { session, file });
    const draw = () => {
        parts.length = 0;
        return drawnAgain(createElement(OnGlass, { value: fingers }, page));
    };
    draw();
    return draw();
}

/** What the last part drawn that `is` the one meant was handed. */
function part(is: (does: Does) => boolean): Does {
    const found = parts.filter(({ does }) => is(does)).at(-1);
    if (found === undefined) {
        throw new Error("nothing such is drawn");
    }
    return found.does;
}
const press = (is: (does: Does) => boolean) => (part(is).onClick as () => void)();
const line = (kind: string) => (does: Does) => does.className === `phone-file-line diff-${kind}`;

beforeEach(() => {
    forgotten();
    vi.stubGlobal("document", new EventTarget());
    useStore.getInitialState().projects = sampleProjects();
    useStore.setState({ phoneShows: { [SESSION]: { ...CONVERSATION_SHOWN, file: FILE } } });
    reads.said = read(0, "+one\n two");
    fingers = new Fingers();
});

describe("an open file", () => {
    it("has a tap that stops its lines from gliding pick none, in their box alone", () => {
        const stopsOnly = vi.spyOn(fingers, "stopsOnly");
        drawn();
        expect(stopsOnly.mock.calls).toEqual([[BOX]]);
    });

    it("has the second tap of a double tap press nothing once a line was picked", () => {
        const changed = vi.spyOn(fingers, "changed");
        drawn();
        expect(changed).not.toHaveBeenCalled();
        press(line("added"));
        drawn();
        expect(fileNow()?.at).toMatchObject({ code: "one" });
        expect(changed).toHaveBeenCalledTimes(1);
        // The panel stays for another one, and that is scrolled into view just the same.
        press(line("context"));
        drawn();
        expect(fileNow()?.at).toMatchObject({ code: "two" });
        expect(changed).toHaveBeenCalledTimes(2);
    });

    it("has it press nothing as the panel closes and bares what it lay over", () => {
        drawn();
        press(line("added"));
        drawn();
        const changed = vi.spyOn(fingers, "changed");
        (part((does) => "onSay" in does).onClose as () => void)();
        drawn();
        expect(fileNow()?.at).toBeNull();
        expect(changed).toHaveBeenCalledTimes(1);
    });

    it("has it press nothing once a newer diff took the place of what was shown", () => {
        const changed = vi.spyOn(fingers, "changed");
        drawn();
        reads.said = read(1, "+zero\n+one");
        expect(drawn()).not.toContain("zero");
        expect(changed).not.toHaveBeenCalled();
        press((does) => does.children === "Changed since. Show it now");
        expect(drawn()).toContain("zero");
        expect(changed).toHaveBeenCalledTimes(1);
    });
});
