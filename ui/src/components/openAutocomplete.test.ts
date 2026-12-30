import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Choice } from "../autocomplete";
import { drawnWords } from "../drawnWords";
import { drawnAgain, forgotten } from "../testHooks";
import { Autocomplete } from "./Autocomplete";

// An open list whose choices change under it, as a menu of models does once an agent's models were
// read again in the background.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

// What the parts hand to React is noted as they are drawn, which stands in for keys and presses.
type Does = Record<string, unknown>;
const parts = vi.hoisted(() => ({ drawn: [] as { tag: unknown; does: Does }[] }));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.drawn.push({ tag, does });
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const LATEST = "Latest versions";
const PINNED = "Pinned versions";
const model = (value: string, group = LATEST): Choice => ({ value, label: value, group });
const BEFORE = [model("opus"), model("sonnet"), model("fable-5", PINNED), model("opus-5", PINNED)];
const AFTER = [
    model("opus"),
    model("opusplan"),
    model("sonnet"),
    model("fable-5-1", PINNED),
    model("fable-5", PINNED),
    model("opus-5", PINNED),
];

const onChange = vi.fn();

/** Draws the menu on `value` with `choices`, as it is by now. */
function drawn(choices: Choice[], value = "sonnet"): string {
    parts.drawn = [];
    const props = { label: "Model", value, onChange, choices, folded: [PINNED] };
    return drawnAgain(createElement(Autocomplete, props));
}

/** Tells the part drawn with the property `which` names what React would: `on`, with `event`. */
function told(which: Does, on: string, event?: unknown) {
    const [[name, value] = []] = Object.entries(which);
    const part = parts.drawn.find(({ does }) => name !== undefined && does[name] === value);
    const hears = part?.does[on];
    if (typeof hears !== "function") {
        throw new Error(`nothing drawn with ${name} ${value} hears ${on}`);
    }
    hears(event);
}

/** Presses `key` in the search box. */
function press(key: string) {
    told({ role: "combobox" }, "onKeyDown", {
        key,
        nativeEvent: { isComposing: false },
        preventDefault: () => undefined,
        stopPropagation: () => undefined,
    });
}

/** The rows shown, the one the arrows are on in brackets and the chosen one with its tick. */
const rows = (html: string) =>
    [...html.matchAll(/role="option"[^>]*aria-selected="(\w+)"[^>]*>(.*?)<\/div>/g)].map(
        ([, active, said = ""]) => (active === "true" ? `[${drawnWords(said)}]` : drawnWords(said)),
    );

describe("an open list whose choices are read again", () => {
    beforeEach(() => {
        vi.stubGlobal("document", { getElementById: () => null });
        drawn(BEFORE);
        told({ "aria-haspopup": "listbox" }, "onClick");
    });
    afterEach(() => {
        forgotten();
        onChange.mockClear();
        vi.unstubAllGlobals();
    });

    it("shows a new one, stays open, and keeps the one chosen", () => {
        expect(rows(drawn(BEFORE))).toEqual(["opus", "[✓sonnet]", "›Pinned versions (2)"]);
        const html = drawn(AFTER);
        expect(rows(html)).toEqual(["opus", "opusplan", "[✓sonnet]", "›Pinned versions (3)"]);
        expect(html).toContain('aria-label="Model: sonnet"');
        expect(onChange).not.toHaveBeenCalled();
    });

    it("keeps the arrows on the one they were moved to, which Enter then takes", () => {
        drawn(BEFORE);
        press("ArrowUp");
        press("ArrowUp");
        expect(rows(drawn(BEFORE))).toEqual(["[opus]", "✓sonnet", "›Pinned versions (2)"]);
        const first = [model("newest"), ...AFTER];
        expect(rows(drawn(first))[1]).toBe("[opus]");
        press("Enter");
        expect(onChange).toHaveBeenCalledExactlyOnceWith("opus");
    });

    it("keeps them on a folded group's row, and on the first of one just opened", () => {
        drawn(BEFORE);
        press("ArrowDown");
        drawn(BEFORE);
        expect(rows(drawn(AFTER)).at(-1)).toBe("[›Pinned versions (3)]");
        press("Enter");
        expect(rows(drawn(AFTER)).slice(3)).toEqual(["[fable-5-1]", "fable-5", "opus-5"]);
        expect(onChange).not.toHaveBeenCalled();
    });

    it("leaves them in their place where the one they were on is gone", () => {
        drawn(BEFORE);
        press("ArrowUp");
        const html = drawn([model("sonnet"), model("haiku")]);
        expect(rows(html)).toEqual(["[✓sonnet]", "haiku"]);
    });
});
