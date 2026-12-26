import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { PhonePairingEvent } from "./api/types";
import {
    ASKED,
    answered,
    answering,
    begun,
    heardOf,
    type Pairing,
    Pairings,
    shownOf,
} from "./phonePairing";

const START = { id: 7, code: "SWARMED1-ABC", qr: ["10", "01"] };
const CODE = { code: START.code, qr: START.qr };
const PHONE = { name: "Pixel", until: 1000 };

const CONNECTING: PhonePairingEvent = { id: 7, stage: "connecting", said: "connects" };
const NO_WAY_IN: PhonePairingEvent = { id: 7, stage: "no_way_in", said: "no relay" };
const WAITS: PhonePairingEvent = { id: 7, stage: "waits", until: 900, said: "show it to nobody" };
const SCANNED: PhonePairingEvent = { id: 7, stage: "scanned", ...PHONE, said: "scanned" };
const ASKS: PhonePairingEvent = {
    id: 7,
    stage: "asks",
    ...PHONE,
    number: "0482",
    said: "compare",
};
const PAIRED: PhonePairingEvent = { id: 7, stage: "paired", name: "Pixel", said: "paired" };
const OVER: PhonePairingEvent = { id: 7, stage: "over", said: "ended" };

/** A pairing known from the start that then heard `events`. */
const having = (...events: PhonePairingEvent[]): Pairing =>
    events.reduce(heardOf, begun(ASKED, START));

describe("what a pairing is known to be", () => {
    it("takes what was heard before the app said which one it is, and only of that one", () => {
        const other: PhonePairingEvent = { ...OVER, id: 6 };
        const early = [CONNECTING, WAITS, other].reduce(heardOf, ASKED);
        expect(shownOf(early)).toMatchObject({ square: "coming", said: null, code: null });
        const known = begun(early, START);
        expect(known).toMatchObject({ id: 7, heard: WAITS, code: CODE, early: [] });
    });

    it("leaves what another pairing's event says", () => {
        const waits = having(CONNECTING, WAITS);
        for (const event of [OVER, ASKS, PAIRED]) {
            expect(heardOf(waits, { ...event, id: 6 })).toBe(waits);
            expect(heardOf(waits, { ...event, id: 8 })).toBe(waits);
        }
    });

    it("keeps the code while no phone can connect, not drawn, and shows it again after", () => {
        const away = having(WAITS, NO_WAY_IN);
        expect(away.code).toEqual(CODE);
        expect(shownOf(away)).toMatchObject({ square: "coming", code: null, said: "no relay" });
        expect(shownOf(heardOf(away, WAITS))).toMatchObject({ square: "code", code: CODE });
    });

    it("drops the code for good once a phone used it or the pairing is over", () => {
        for (const event of [SCANNED, ASKS, PAIRED, OVER]) {
            const used = having(WAITS, event);
            expect(used.code, event.stage).toBeNull();
            expect(shownOf(heardOf(used, WAITS)).code, event.stage).toBeNull();
        }
    });

    it("drops the code of a pairing that was over before the app said which one it is", () => {
        expect(begun([CONNECTING, OVER].reduce(heardOf, ASKED), START).code).toBeNull();
    });
});

describe("what the dialog shows at each stage", () => {
    const DRAWN: [string, Pairing, object][] = [
        ["asked for", ASKED, { square: "coming", said: null, answers: false }],
        ["connecting", having(CONNECTING), { square: "coming", answers: false }],
        ["no way in", having(NO_WAY_IN), { square: "coming", answers: false }],
        ["waits", having(WAITS), { square: "code", code: CODE, answers: false }],
        ["scanned", having(SCANNED), { square: "number_coming", name: "Pixel", answers: false }],
        ["asks", having(ASKS), { square: "number", number: "0482", name: "Pixel", answers: true }],
        ["paired", having(ASKS, PAIRED), { square: "paired", name: "Pixel", answers: false }],
        ["over", having(OVER), { square: "again", answers: false }],
    ];

    it.each(DRAWN)("%s", (_, pairing, shows) => {
        const shown = shownOf(pairing);
        expect(shown).toMatchObject(shows);
        const stage = pairing.heard?.stage;
        // The code only in `waits`, the number only in `asks`.
        expect(shown.code !== null).toBe(stage === "waits");
        expect(shown.number !== null).toBe(stage === "asks");
    });

    it("says how long the code and the question are good for, and of nothing else", () => {
        expect(shownOf(having(WAITS)).until?.at).toBe(900);
        expect(shownOf(having(ASKS)).until?.at).toBe(1000);
        for (const event of [CONNECTING, NO_WAY_IN, SCANNED, PAIRED, OVER]) {
            expect(shownOf(having(event)).until, event.stage).toBeNull();
        }
    });

    it("says why no pairing was started, with a new one to ask for", () => {
        const shown = shownOf({ ...ASKED, failed: "remote access is off" });
        expect(shown).toMatchObject({ square: "again", said: "remote access is off" });
    });
});

describe("the user's answer", () => {
    it("takes no second one while the first is on its way, nor once it counted", () => {
        const sent = answering(having(ASKS));
        expect(shownOf(sent).answers).toBe(false);
        expect(shownOf(answered(sent, null)).answers).toBe(false);
        // Told again meanwhile, it is still the question that was answered.
        expect(shownOf(heardOf(sent, ASKS)).answers).toBe(false);
    });

    it("asks again with the reason when it did not count and the question still stands", () => {
        const again = answered(answering(having(ASKS)), "pressed too early");
        expect(again.refused).toBe("pressed too early");
        expect(shownOf(again)).toMatchObject({ number: "0482", answers: true });
        expect(answering(again).refused).toBeNull();
    });

    it("says that it came too late, whether the end is heard before the reason or after", () => {
        const LATE = "Your yes came too late: no phone used the code in time.";
        const sent = answering(having(ASKS));
        for (const end of [OVER, PAIRED]) {
            const before = answered(heardOf(sent, end), LATE);
            const behind = heardOf(answered(sent, LATE), end);
            expect(before.refused).toBe(LATE);
            expect(behind.refused).toBe(LATE);
            expect(shownOf(before)).toEqual(shownOf(behind));
        }
    });

    it("drops a reason that it is asked again once the pairing ends, and not before", () => {
        const asked = answered(answering(having(ASKS)), "It did not count. You are asked again.");
        for (const event of [NO_WAY_IN, ASKS]) {
            expect(heardOf(asked, event).refused, event.stage).toBe(asked.refused);
        }
        for (const end of [OVER, PAIRED]) {
            expect(heardOf(asked, end).refused, end.stage).toBeNull();
        }
    });

    it("leaves the end that was heard before a yes that counted was said to", () => {
        const paired = heardOf(answering(having(ASKS)), PAIRED);
        expect(answered(paired, null)).toBe(paired);
    });
});

describe("the pairings of one opening of the dialog", () => {
    const settled = () => new Promise((done) => setTimeout(done, 0));
    let hear: (event: PhonePairingEvent) => void;
    let calls: string[];
    let shown: Pairing[];
    let ids: number;

    const api = {
        onPhonePairing: vi.fn(async (listener: typeof hear) => {
            calls.push("listen");
            hear = listener;
            return () => void calls.push("deaf");
        }),
        phonePairingStart: vi.fn(async () => {
            ids += 1;
            calls.push(`start ${ids}`);
            return { ...START, id: ids };
        }),
        phonePairingAnswer: vi.fn(async (id: number, yes: boolean): Promise<string | null> => {
            calls.push(`answer ${id} ${yes}`);
            return null;
        }),
        phonePairingEnd: vi.fn(async (id: number | null) => void calls.push(`end ${id}`)),
    };
    const report = vi.fn();
    const opened = () => new Pairings(api, { show: (pairing) => void shown.push(pairing), report });

    beforeEach(() => {
        calls = [];
        shown = [];
        ids = 6;
    });
    afterEach(() => void vi.clearAllMocks());

    it("listens before it starts, so that no event is missed", async () => {
        api.phonePairingStart.mockImplementationOnce(async () => {
            calls.push("start 7");
            hear(CONNECTING);
            hear({ ...OVER, id: 6 });
            return START;
        });
        opened();
        await settled();
        expect(calls).toEqual(["listen", "start 7"]);
        expect(shown.at(-1)).toMatchObject({ id: 7, heard: CONNECTING, code: CODE });
    });

    it("ends the pairing as it is closed, and keeps and draws nothing of it", async () => {
        const pairings = opened();
        await settled();
        hear(WAITS);
        const drawn = shown.length;
        pairings.close();
        hear(ASKS);
        await settled();
        expect(calls).toEqual(["listen", "start 7", "end 7", "deaf"]);
        expect(shown).toHaveLength(drawn);
        expect(JSON.stringify(pairings)).not.toContain(START.code);
    });

    it("ends one whose start is answered only after the dialog was closed", async () => {
        let answer: (start: typeof START) => void = () => undefined;
        api.phonePairingStart.mockReturnValueOnce(new Promise((done) => (answer = done)));
        const pairings = opened();
        await settled();
        pairings.close();
        await settled();
        expect(calls).toEqual(["listen", "deaf"]);
        answer(START);
        await settled();
        expect(calls).toEqual(["listen", "deaf", "end 7"]);
        expect(shown).toEqual([]);
        expect(JSON.stringify(pairings)).not.toContain(START.code);
    });

    it("starts none once it was closed before it could listen", async () => {
        opened().close();
        await settled();
        expect(calls).toEqual(["listen", "deaf"]);
    });

    it("answers only the question that is open, and once", async () => {
        const pairings = opened();
        await settled();
        for (const event of [CONNECTING, WAITS, SCANNED]) {
            hear(event);
            pairings.answer(true);
        }
        expect(api.phonePairingAnswer).not.toHaveBeenCalled();
        hear(ASKS);
        pairings.answer(true);
        pairings.answer(false);
        await settled();
        pairings.answer(true);
        expect(api.phonePairingAnswer.mock.calls).toEqual([[7, true]]);
    });

    it("takes another answer once the app said why the first did not count", async () => {
        api.phonePairingAnswer.mockResolvedValueOnce("pressed too early");
        const pairings = opened();
        await settled();
        hear(ASKS);
        pairings.answer(true);
        await settled();
        expect(shown.at(-1)).toMatchObject({ refused: "pressed too early", answer: "none" });
        pairings.answer(false);
        await settled();
        expect(api.phonePairingAnswer.mock.calls).toEqual([
            [7, true],
            [7, false],
        ]);
    });

    it("starts another only once one is over, and leaves what the old one still says", async () => {
        let late: (why: string) => void = () => undefined;
        api.phonePairingAnswer.mockReturnValueOnce(new Promise((done) => (late = done)));
        const pairings = opened();
        await settled();
        hear(ASKS);
        pairings.again();
        pairings.answer(true);
        hear(OVER);
        pairings.again();
        await settled();
        expect(calls).toEqual(["listen", "start 7", "start 8"]);
        late("too late");
        hear(PAIRED);
        await settled();
        expect(shown.at(-1)).toMatchObject({ id: 8, heard: null, refused: null, code: CODE });
    });

    it("says why none was started, and starts again when asked", async () => {
        api.phonePairingStart.mockRejectedValueOnce("remote access is off");
        const pairings = opened();
        await settled();
        expect(shown.at(-1)).toMatchObject({ id: null, failed: "remote access is off" });
        pairings.again();
        await settled();
        expect(shown.at(-1)).toMatchObject({ id: 7, failed: null });
    });

    it("reports an end that failed: the code may still be good", async () => {
        api.phonePairingEnd.mockRejectedValueOnce("no answer");
        const pairings = opened();
        await settled();
        pairings.close();
        await settled();
        expect(report.mock.calls).toEqual([["no answer"]]);
    });
});
