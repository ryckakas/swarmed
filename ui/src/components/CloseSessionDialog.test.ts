import { createElement, isValidElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { sampleProjects } from "../api/mock";
import { useStore } from "../store";
import { wordsFor } from "../wording";
import { CloseSessionDialog } from "./CloseSessionDialog";
import { Touch } from "./touch";

// Drawn to text, nothing is kept from one drawing to the next. What a press changes is what this is
// about, so the state is kept here, by the order in which it is asked for.
const kept = vi.hoisted(() => ({ states: [] as unknown[], next: 0 }));
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    useState: (first: unknown) => {
        const at = kept.next;
        kept.next += 1;
        if (!(at in kept.states)) {
            kept.states[at] = typeof first === "function" ? first() : first;
        }
        const keep = (now: unknown) => {
            kept.states[at] = now;
        };
        return [kept.states[at], keep];
    },
}));

vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote") };
});

// The one button that needs the Mac, so that a test without a page can press it.
const needsHost = vi.hoisted(() => ({ button: undefined as unknown }));
vi.mock("./NeedsHost", async (importOriginal) => ({
    ...(await importOriginal<typeof import("./NeedsHost")>()),
    NeedsHost: ({ children }: { children: ReactNode }) => {
        needsHost.button = children;
        return children;
    },
}));

const words = wordsFor(undefined);
const initial = useStore.getInitialState();
const before = { ...initial };

function drawn(touch: boolean): string {
    kept.next = 0;
    const dialog = createElement(CloseSessionDialog);
    return renderToStaticMarkup(createElement(Touch, { value: touch }, dialog));
}

/** The words of the footer's buttons of `html` that can be pressed, and of those that cannot. */
function buttons(html: string): { on: string[]; off: string[] } {
    const foot = html.slice(html.indexOf("<footer"));
    const off = [...foot.matchAll(/<fieldset[^>]* disabled="">(.*?)<\/fieldset>/g)].join();
    const said = [...foot.matchAll(/<button[^>]*>([^<]*)<\/button>/g)].map(([, one = ""]) => one);
    return {
        on: said.filter((one) => !off.includes(`>${one}</button>`)),
        off: said.filter((one) => off.includes(`>${one}</button>`)),
    };
}

function press() {
    if (!isValidElement<{ onClick(): void }>(needsHost.button)) {
        throw new Error("no button alone in NeedsHost");
    }
    needsHost.button.props.onClick();
}

const settled = () => new Promise((done) => setTimeout(done, 0));

describe("the question whether to close a session, while the Mac is asked", () => {
    let answer: { yes(gone: number[]): void; no(why: Error): void };

    beforeEach(() => {
        kept.states = [];
        initial.projects = sampleProjects();
        initial.closing = 3;
        useStore.setState({ projects: initial.projects, closing: 3, problem: null });
        vi.spyOn(api, "sessionClose").mockReturnValue(
            new Promise((yes, no) => {
                answer = { yes, no };
            }),
        );
    });
    afterEach(() => {
        Object.assign(initial, before);
        useStore.setState({ projects: [], closing: null, problem: null });
        vi.restoreAllMocks();
    });

    it("says that it closes, and takes no second press but the way out", () => {
        expect(buttons(drawn(true))).toEqual({ on: ["Keep it", words.archiveSession], off: [] });
        press();
        expect(buttons(drawn(true))).toEqual({ on: ["Keep it"], off: ["Closing…"] });
        expect(api.sessionClose).toHaveBeenCalledExactlyOnceWith(3, false);
    });

    it("does so with a pointer too, where deleting is off for as long", () => {
        drawn(false);
        press();
        const { on, off } = buttons(drawn(false));
        expect(on).toEqual(["Keep it"]);
        expect(off).toEqual([words.deleteSession, "Closing…"]);
    });

    it("can be answered again once it was refused, and says why under a finger", async () => {
        drawn(true);
        press();
        answer.no(new Error("it runs elsewhere"));
        await settled();
        const html = drawn(true);
        expect(buttons(html).on).toEqual(["Keep it", words.archiveSession]);
        expect(html).toContain('role="alert">Error: it runs elsewhere<');
        expect(drawn(false)).not.toContain('role="alert"');
    });

    it("does not come up again if it was closed meanwhile, whatever the answer", async () => {
        drawn(true);
        press();
        useStore.getState().askToClose(null);
        answer.no(new Error("it runs elsewhere"));
        await settled();
        const { closing, tidying, problem } = useStore.getState();
        expect({ closing, tidying }).toEqual({ closing: null, tidying: null });
        // Said at the top then, as nothing else is left to say it.
        expect(problem).toBe("Error: it runs elsewhere");
    });
});
