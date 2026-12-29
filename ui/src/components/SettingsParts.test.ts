import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AgentInfo, AgentSetup } from "../api/types";
import { useStore } from "../store";
import { listedAgents } from "./AgentsSettings";
import { SettingsParts } from "./SettingsParts";

// The row's own key handler, which no page is there to press.
type Does = Record<string, unknown>;
const parts = vi.hoisted(() => ({ drawn: [] as Does[] }));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.drawn.push(does);
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
afterEach(() => void Object.assign(initial, before));

const THREE = [
    ["one", "One"],
    ["two", "Two"],
    ["three", "Three"],
] as const;

function drawn(chosen: string | undefined, given: readonly (readonly [string, string])[] = THREE) {
    parts.drawn = [];
    initial.settingsParts = chosen === undefined ? {} : { sessions: chosen };
    const children = (part: string) => `holds ${part}`;
    const props = { tab: "sessions", parts: given, children } as const;
    return renderToStaticMarkup(createElement(SettingsParts, props));
}

describe("SettingsParts", () => {
    it("draws the part chosen alone, its tab the only Tab stop, and names the panel by it", () => {
        const html = drawn("two");
        expect(html).toContain("holds two");
        expect(html).not.toContain("holds one");
        expect(html.match(/aria-selected="true"/g)).toHaveLength(1);
        expect(html).toMatch(/id="settings-part-1"[^>]*aria-selected="true"[^>]*tabindex="0"/i);
        expect(html).toContain('aria-labelledby="settings-part-1"');
    });

    it("starts at the first, also where the one chosen is gone", () => {
        expect(drawn(undefined)).toContain("holds one");
        expect(drawn("gone")).toContain("holds one");
    });

    it("has no row of tabs for a single part, and nothing for none", () => {
        expect(drawn(undefined, [["one", "One"]])).toBe("holds one");
        expect(drawn(undefined, [])).toBe("");
    });

    it("moves with left and right, round the ends, and leaves up and down to the menu", () => {
        const show = vi.fn();
        const press = (from: string, key: string) => {
            show.mockClear();
            initial.showSettings = show;
            drawn(from);
            const onKeyDown = parts.drawn.find(({ role }) => role === "tablist")?.onKeyDown;
            const focus = vi.fn();
            const preventDefault = vi.fn();
            const currentTarget = { querySelectorAll: () => THREE.map(() => ({ focus })) };
            (onKeyDown as (event: unknown) => void)({ key, preventDefault, currentTarget });
            expect(focus).toHaveBeenCalledTimes(show.mock.calls.length);
            expect(preventDefault).toHaveBeenCalledTimes(show.mock.calls.length);
            return show.mock.calls[0];
        };
        expect(press("one", "ArrowRight")).toEqual([true, "sessions", "two"]);
        expect(press("one", "ArrowLeft")).toEqual([true, "sessions", "three"]);
        expect(press("one", "End")).toEqual([true, "sessions", "three"]);
        expect(press("one", "ArrowDown")).toBeUndefined();
        expect(press("one", "a")).toBeUndefined();
    });
});

describe("listedAgents", () => {
    const setup = (id: string) => ({ id, name: id.toUpperCase() }) as AgentSetup;
    const agent = (id: string) => ({ id, name: id }) as AgentInfo;

    it("has those Swarmed can set up in their order, then those set up by hand", () => {
        const listed = listedAgents(
            [setup("claude"), setup("codex")],
            [agent("mine"), agent("claude")],
        );
        expect(listed.map(({ id }) => id)).toEqual(["claude", "codex", "mine"]);
        expect(listed.map((one) => one.agent !== null)).toEqual([true, false, true]);
        expect(listed.map((one) => one.setup !== null)).toEqual([true, true, false]);
        expect(listed[2]?.name).toBe("mine");
    });
});
