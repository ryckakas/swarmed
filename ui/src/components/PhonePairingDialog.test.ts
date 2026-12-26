import { createElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import type { PhonePairingEvent } from "../api/types";
import { drawnWords } from "../drawnWords";
import { SAFE_AFTER_MS } from "../safePress";
import { drawnAgain, forgotten } from "../testHooks";
import { PhonePairingDialog } from "./PhonePairingDialog";

// What the dialog keeps from one stage to the next is what this is about.
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

// What keeps something of its own is left out, but for Refuse and Pair: they are drawn last, so
// that they can come and go (`testHooks.ts`).
vi.mock("./Dialog", () => ({
    Dialog: ({ title, children }: { title: string; children: ReactNode }) => [title, children],
}));
vi.mock("./Copyable", () => ({ Copyable: ({ children }: { children: ReactNode }) => children }));
vi.mock("../useNow", () => ({ useNow: () => NOW }));
const NOW = 1_000_000;

// What the parts hand to React is noted as they are drawn, which stands in for a pointer.
type Does = Record<string, unknown>;
type Part = { tag: unknown; does: Does };
const parts = vi.hoisted(() => ({ drawn: [] as Part[] }));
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

const CODE = "SWARMED1-ABC";
const PHONE = { name: "Pixel <b>9</b>", until: NOW / 1000 + 90 };
const CONNECTING: PhonePairingEvent = { id: 7, stage: "connecting", said: "It connects." };
const NO_WAY_IN: PhonePairingEvent = { id: 7, stage: "no_way_in", said: "No relay answered." };
const WAITS: PhonePairingEvent = {
    id: 7,
    stage: "waits",
    until: NOW / 1000 + 300,
    said: "Show it to nobody.",
};
const SCANNED: PhonePairingEvent = { id: 7, stage: "scanned", ...PHONE, said: "It was scanned." };
const ASKS: PhonePairingEvent = {
    id: 7,
    stage: "asks",
    ...PHONE,
    number: "0482",
    said: "Go by the number alone.",
};
const PAIRED: PhonePairingEvent = { id: 7, stage: "paired", name: PHONE.name, said: "Paired it." };
const OVER: PhonePairingEvent = { id: 7, stage: "over", said: "It was ended." };

let hear: (event: PhonePairingEvent) => void;
let now = 0;
const settled = () => new Promise((done) => setTimeout(done, 0));

function drawn(): string {
    parts.drawn = [];
    return drawnAgain(createElement(PhonePairingDialog, { onClose: () => undefined }));
}

/** The dialog once `events` were told, one after another, each drawn. */
function told(...events: PhonePairingEvent[]): string {
    let html = "";
    for (const event of events) {
        hear(event);
        html = drawn();
    }
    return html;
}

/** The buttons drawn last, by what they say, with whether each can be pressed. */
const buttons = () =>
    parts.drawn
        .filter(({ tag }) => tag === "button")
        .map(({ does }) => [does.children, does.disabled !== true]);

/** Presses the button that says `said`, as the browser would: only what nothing stops, and is on. */
function press(said: string) {
    const event = {
        timeStamp: now,
        stopped: false,
        preventDefault: () => undefined,
        stopPropagation: () => {
            event.stopped = true;
        },
    };
    act(({ does }) => does.className === "request-safe", "onClickCapture", event);
    const isButton = ({ tag, does }: Part) => tag === "button" && does.children === said;
    if (!event.stopped && parts.drawn.find(isButton)?.does.disabled !== true) {
        act(isButton, "onClick", event);
    }
}

/** Does what the part drawn that `is` the one meant does `on` something. */
function act(is: (part: Part) => boolean, on: string, event: unknown) {
    const does = parts.drawn.find(is)?.does[on];
    if (typeof does !== "function") {
        throw new Error(`nothing drawn does anything ${on}`);
    }
    does(event);
}

beforeEach(async () => {
    now = 5000;
    vi.spyOn(performance, "now").mockImplementation(() => now);
    vi.stubGlobal("document", {
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
    });
    vi.spyOn(api, "onPhonePairing").mockImplementation(async (listener) => {
        hear = listener;
        return () => undefined;
    });
    vi.spyOn(api, "phonePairingStart").mockResolvedValue({ id: 7, code: CODE, qr: ["10", "01"] });
    vi.spyOn(api, "phonePairingAnswer").mockResolvedValue(null);
    vi.spyOn(api, "phonePairingEnd").mockResolvedValue(undefined);
    drawn();
    await settled();
});
afterEach(() => {
    forgotten();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
});

describe("the dialog that pairs the phone app", () => {
    it("draws the code while it waits for a phone, and at no other stage", () => {
        const html = told(CONNECTING, WAITS);
        expect(drawnWords(html, " ")).toContain(CODE);
        expect(html).toContain("QR code for the phone app to scan");
        expect(html).toContain("Show it to nobody.");
        expect(drawnWords(html)).toContain("Good for 5:00");
        for (const event of [NO_WAY_IN, SCANNED, ASKS, PAIRED, OVER]) {
            const other = told(event);
            expect(other, event.stage).not.toContain(CODE);
            expect(other, event.stage).not.toContain('<svg class="pairing-qr');
            expect(other, event.stage).toContain(event.said);
        }
    });

    it("has Refuse and Pair only while a phone asks, and then nothing else to press", () => {
        for (const event of [CONNECTING, NO_WAY_IN, WAITS, SCANNED, PAIRED]) {
            told(event);
            expect(buttons(), event.stage).toEqual([]);
        }
        told(ASKS);
        expect(buttons()).toEqual([
            ["Refuse", true],
            ["Pair", true],
        ]);
        told(OVER);
        expect(buttons()).toEqual([["New code", true]]);
    });

    it("keeps the square, the text and the room for both answers at every stage", () => {
        const frame = (html: string) =>
            [
                ...html.matchAll(
                    /class="(phone-pairing(?:-(?:square|column|said|answers|refused))?)"/g,
                ),
            ].map(([, name]) => name);
        const stages = [CONNECTING, NO_WAY_IN, WAITS, SCANNED, ASKS, PAIRED, OVER];
        for (const event of stages) {
            expect(frame(told(event)), event.stage).toEqual([
                "phone-pairing",
                "phone-pairing-square",
                "phone-pairing-column",
                "phone-pairing-said",
                "phone-pairing-refused",
                "phone-pairing-answers",
            ]);
        }
    });

    it("says of the phone's name that the phone calls itself that, as text alone", () => {
        for (const event of [SCANNED, ASKS, PAIRED]) {
            expect(told(event), event.stage).toContain(
                "It calls itself: <bdi>Pixel &lt;b&gt;9&lt;/b&gt;</bdi>",
            );
        }
    });

    it("gives no part of its own the keyboard as it opens or changes", () => {
        for (const event of [CONNECTING, WAITS, SCANNED, ASKS, PAIRED, OVER]) {
            expect(told(event), event.stage).not.toMatch(/data-dialog-start|autofocus|<input/i);
        }
    });

    it("takes no answer in the first moment, and one after it", () => {
        told(WAITS, ASKS);
        press("Pair");
        press("Refuse");
        now += SAFE_AFTER_MS - 1;
        press("Pair");
        expect(api.phonePairingAnswer).not.toHaveBeenCalled();
        now += 1;
        press("Pair");
        expect(vi.mocked(api.phonePairingAnswer).mock.calls).toEqual([[7, true]]);
    });

    it("takes none in the first moment again when the question comes again", () => {
        told(ASKS);
        now += 10_000;
        told(NO_WAY_IN, ASKS);
        press("Pair");
        expect(api.phonePairingAnswer).not.toHaveBeenCalled();
        now += SAFE_AFTER_MS;
        press("Refuse");
        expect(vi.mocked(api.phonePairingAnswer).mock.calls).toEqual([[7, false]]);
    });

    it("takes none in the first moment of another number either", () => {
        told(ASKS);
        now += 10_000;
        expect(told({ ...ASKS, number: "7731" })).toContain("7731");
        press("Pair");
        expect(api.phonePairingAnswer).not.toHaveBeenCalled();
    });

    it("turns both off until the answer is in, and asks again with the reason", async () => {
        vi.mocked(api.phonePairingAnswer).mockResolvedValue("Pressed too early.");
        told(ASKS);
        now += SAFE_AFTER_MS;
        press("Pair");
        drawn();
        expect(buttons()).toEqual([
            ["Refuse", false],
            ["Pair", false],
        ]);
        await settled();
        expect(drawn()).toContain('role="alert">Pressed too early.<');
        expect(buttons()).toEqual([
            ["Refuse", true],
            ["Pair", true],
        ]);
        // On again, they are new under the pointer once more.
        press("Pair");
        expect(api.phonePairingAnswer).toHaveBeenCalledTimes(1);
    });

    it("ends the pairing as it goes, and has the code no more when it is opened again", async () => {
        told(WAITS);
        forgotten();
        expect(vi.mocked(api.phonePairingEnd).mock.calls).toEqual([[7]]);
        expect(drawn()).not.toContain(CODE);
    });

    it("draws nothing of what it hears of another pairing", () => {
        const before = told(WAITS);
        expect(told({ ...ASKS, id: 6 })).toBe(before);
        expect(buttons()).toEqual([]);
    });
});
