import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { sampleProjects } from "../api/mock";
import { useStore } from "../store";
import { findSession } from "../tree";
import { MessageBox } from "./MessageBox";

type Paste = (event: { clipboardData: unknown; preventDefault(): void }) => void;
const { boxes } = vi.hoisted(() => ({ boxes: [] as { onPaste: Paste }[] }));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: { onPaste: Paste }, ...more: unknown[]) => {
            if (tag === "textarea") {
                boxes.push(does);
            }
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const SESSION = 2;
const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

/** Pastes a picture into the box of `SESSION`, which is read only after this. */
function paste() {
    const session = findSession(useStore.getState().projects, SESSION);
    if (session === undefined) {
        throw new Error("the sample has no such session");
    }
    renderToStaticMarkup(createElement(MessageBox, { session, asked: false }));
    const files = [new File([PNG], "one.png", { type: "image/png" })];
    const clipboardData = { files, items: [], types: ["Files"], getData: () => "" };
    boxes.at(-1)?.onPaste({ clipboardData, preventDefault: () => undefined });
}

const settled = () => new Promise((done) => setTimeout(done, 20));

beforeEach(() => useStore.setState({ projects: sampleProjects(), drafts: {} }));

describe("a picture pasted into the message box", () => {
    it("goes into the session's draft once it is read", async () => {
        paste();
        expect(useStore.getState().drafts).toEqual({});
        await settled();
        expect(useStore.getState().drafts[SESSION]?.images).toMatchObject([{ format: "png" }]);
    });

    it("makes no draft for a session that went while it was read", async () => {
        paste();
        useStore.setState({ projects: [] });
        await settled();
        expect(useStore.getState().drafts).toEqual({});
    });
});
