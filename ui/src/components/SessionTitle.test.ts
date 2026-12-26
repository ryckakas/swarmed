import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { createMockApi } from "../api/mock";
import type { Session } from "../api/types";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { findSession, withSession } from "../tree";
import { SessionTitle } from "./SessionTitle";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

interface Field {
    value: string;
    autoFocus: boolean;
    onFocus(event: { currentTarget: { select(): void } }): void;
    onChange(event: { target: { value: string } }): void;
    onKeyDown(event: { key: string }): void;
    onBlur(): void;
}

// What was drawn last, so that a test without a page can press it and type in it.
const drawn = vi.hoisted(() => ({
    field: null as Field | null,
    rename: null as (() => void) | null,
}));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Field & { onClick(): void }, ...more: unknown[]) => {
            if (tag === "input") {
                drawn.field = does;
            } else if (tag === "button") {
                drawn.rename = does.onClick;
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const store = () => useStore.getState();

function session(id: number): Session {
    const found = findSession(store().projects, id);
    if (!found) {
        throw new Error(`the sample has no session ${id}`);
    }
    return found;
}

/** The field of session `id`'s title as it is drawn now; `null` where the title itself is. */
function field(id = 3): Field | null {
    Object.assign(initial, store());
    drawn.field = null;
    drawnAgain(createElement(SessionTitle, { session: session(id) }));
    return drawn.field;
}

/** Presses Rename, and types `typed` in the field that opens. */
function type(typed: string) {
    field();
    drawn.rename?.();
    field()?.onChange({ target: { value: typed } });
}

const settled = () => new Promise((done) => setTimeout(done, 0));

describe("the title in the header of a conversation", () => {
    beforeEach(async () => {
        forgotten();
        useStore.setState({ titleDrafts: {}, problem: null });
        await store().refresh(createMockApi());
        vi.spyOn(api, "sessionRename").mockImplementation(async (id) => session(id));
    });
    afterEach(() => {
        vi.restoreAllMocks();
        Object.assign(initial, before);
    });

    it("keeps nothing of a field that was only opened", () => {
        const { title } = session(3);
        expect(field()).toBeNull();
        drawn.rename?.();
        expect(field()).toMatchObject({ value: title, autoFocus: true });
        expect(store().titleDrafts).toEqual({});
        field()?.onBlur();
        expect(field()).toBeNull();
        expect(api.sessionRename).not.toHaveBeenCalled();
    });

    it("keeps what is typed while another session is on screen, and takes no keyboard then", () => {
        type("Fix the lo");
        forgotten();
        expect(field(4)).toBeNull();
        forgotten();
        expect(field()).toMatchObject({ value: "Fix the lo", autoFocus: false });
    });

    it("stays open under someone who goes on typing in it, whatever it says", () => {
        const { title } = session(3);
        type("Fix the lo");
        forgotten();
        field()?.onFocus({ currentTarget: { select: () => undefined } });
        field()?.onChange({ target: { value: title } });
        expect(field()).toMatchObject({ value: title });
        expect(store().titleDrafts).toEqual({});
    });

    it("shows what could not be saved until the session is called that, but not under a hand", async () => {
        const { title: was } = session(3);
        const failed = { typed: "Fix the login", was, unsaved: true } as const;
        const saved = () =>
            useStore.setState(({ projects }) => ({
                projects: withSession(projects, { ...session(3), title: "Fix the login" }),
            }));
        store().editTitle(3, failed);
        expect(field()).toMatchObject({ value: "Fix the login", autoFocus: false });
        const { projects } = store();
        saved();
        expect(field()).toBeNull();
        // With the field in use it stays, and says the same: leaving it then changes nothing.
        useStore.setState({ projects });
        store().editTitle(3, failed);
        field()?.onFocus({ currentTarget: { select: () => undefined } });
        saved();
        expect(field()).toMatchObject({ value: "Fix the login" });
        field()?.onBlur();
        expect(field()).toBeNull();
        expect(api.sessionRename).not.toHaveBeenCalled();
    });

    it("saves it once, without the spaces around it, and keeps nothing of it", () => {
        type(" Fix the login ");
        field()?.onKeyDown({ key: "Enter" });
        expect(api.sessionRename).toHaveBeenCalledExactlyOnceWith(3, "Fix the login");
        expect(store().titleDrafts).toEqual({});
        expect(field()).toBeNull();
    });

    it("drops it on Esc", () => {
        type("Fix the login");
        field()?.onKeyDown({ key: "Escape" });
        expect(field()).toBeNull();
        expect(store().titleDrafts).toEqual({});
        expect(api.sessionRename).not.toHaveBeenCalled();
    });

    it("has it back where it could not be saved, without the keyboard", async () => {
        vi.spyOn(api, "sessionRename").mockRejectedValue(new Error("no answer"));
        type("Fix the login");
        field()?.onBlur();
        expect(field()).toBeNull();
        await settled();
        expect(field()).toMatchObject({ value: "Fix the login", autoFocus: false });
        expect(store().problem).toContain("no answer");
    });
});
