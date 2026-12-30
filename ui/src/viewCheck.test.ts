import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import checked from "../../crates/core/src/views/check.html?raw";

// The check of whether a browser keeps a view off the network, with its script run as a browser runs
// it. The core hands it out and reads its word (`views/rule.rs`); `viewRule.ts` loads it.

/** How long it waits before it takes silence for a no. */
const GIVES_UP = 2000;
const ITS_OWN = "http://192.0.2.7:24288/0123456789abcdef0123456789abcdef";
const YES = { swarmedViewListHeld: true };
const NO = { swarmedViewListHeld: false };

/** A browser that runs the check. */
interface Browser {
    /** What comes of the one fetch. */
    fetched: () => Promise<unknown>;
    /** What making a peer connection does, before there is one. */
    connects?: () => void;
    /** What making an offer does. */
    offers?: () => Promise<object>;
}

/** The browser kept the check from its own server, as one that heeds the list does. */
const kept = () => Promise.reject(new TypeError("Failed to fetch"));

/** What Chromium 149 refused a connection with that the list does not let through. */
const NOT_ALLOWED = new DOMException("Blocked by Connection-Allowlist", "NotAllowedError");

/** Refuses to make a peer connection, with `why`. */
const throwing = (why: unknown) => () => {
    throw why;
};

/** Runs the check in `browser`, and gives what it asked for and what it said. */
async function run({ fetched, connects = () => {}, offers = async () => ({}) }: Browser) {
    const asked: unknown[] = [];
    const said: unknown[] = [];
    /** Only what the check may ask of a connection is there: no way to open a channel. */
    class Peer {
        static made: Peer[] = [];
        iceConnectionState = "new";
        oniceconnectionstatechange = () => {};
        closed = false;
        described: object | null = null;
        constructor() {
            connects();
            Peer.made.push(this);
        }
        createOffer = offers;
        setLocalDescription = async (offer: object) => {
            this.described = offer;
        };
        close = () => {
            this.closed = true;
        };
        /** The connection comes to `state`. */
        becomes(state: string) {
            this.iceConnectionState = state;
            this.oniceconnectionstatechange();
        }
    }
    const own = {
        location: { href: ITS_OWN },
        parent: { postMessage: (word: unknown, to: string) => said.push([word, to]) },
        fetch: (address: string, how: object) => {
            asked.push([address, how]);
            return fetched();
        },
        RTCPeerConnection: Peer,
    };
    const script = checked.split("<script>")[1]?.split("</script>")[0];
    new Function(...Object.keys(own), script as string)(...Object.values(own));
    await vi.advanceTimersByTimeAsync(0);
    expect(asked).toEqual([[ITS_OWN, { mode: "no-cors" }]]);
    return { said, made: Peer.made };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe("the check of whether a browser keeps a view in", () => {
    it("says no to any answer of its server, and connects to nobody then", async () => {
        const { said, made } = await run({ fetched: async () => ({ status: 403 }) });
        expect(said).toEqual([[NO, "*"]]);
        expect(made).toEqual([]);
    });

    it("says yes once its server is kept from it and a connection has failed", async () => {
        const { said, made } = await run({ fetched: kept });
        expect(said).toEqual([]);
        expect(made).toHaveLength(1);
        expect(made[0]?.described).toEqual({});
        made[0]?.becomes("failed");
        expect(said).toEqual([[YES, "*"]]);
        expect(made[0]?.closed).toBe(true);
    });

    it.each(["checking", "connected", "completed", "disconnected", "closed", "new"])(
        "never says yes to a connection that is %s",
        async (state) => {
            const { said, made } = await run({ fetched: kept });
            made[0]?.becomes(state);
            made[0]?.becomes("failed");
            await vi.advanceTimersByTimeAsync(GIVES_UP);
            expect(said).toEqual([[NO, "*"]]);
        },
    );

    it("says yes where its server is kept from it and a connection is not allowed", async () => {
        const { said, made } = await run({ fetched: kept, connects: throwing(NOT_ALLOWED) });
        expect(said).toEqual([[YES, "*"]]);
        expect(made).toEqual([]);
    });

    it("never says yes to that alone, with an answer of its server or none", async () => {
        for (const fetched of [async () => ({ status: 403 }), () => new Promise(() => {})]) {
            const { said } = await run({ fetched, connects: throwing(NOT_ALLOWED) });
            await vi.advanceTimersByTimeAsync(GIVES_UP);
            expect(said).toEqual([[NO, "*"]]);
        }
    });

    it("says no where a connection cannot be made for another reason", async () => {
        const others = [
            new ReferenceError("RTCPeerConnection is not defined"),
            new TypeError("not a constructor"),
            new DOMException("Too many", "UnknownError"),
            Object.assign(new Error("Not one of the browser's"), { name: "NotAllowedError" }),
            null,
            "NotAllowedError",
        ];
        for (const why of others) {
            const { said } = await run({ fetched: kept, connects: throwing(why) });
            expect(said).toEqual([[NO, "*"]]);
        }
        // Once there is a connection, only one that fails counts.
        for (const why of [NOT_ALLOWED, ...others]) {
            const { said } = await run({ fetched: kept, offers: () => Promise.reject(why) });
            expect(said).toEqual([[NO, "*"]]);
        }
    });

    it("says no once its time is over, with no word from the browser", async () => {
        for (const fetched of [kept, () => new Promise(() => {})]) {
            const { said } = await run({ fetched });
            await vi.advanceTimersByTimeAsync(GIVES_UP - 1);
            expect(said).toEqual([]);
            await vi.advanceTimersByTimeAsync(1);
            expect(said).toEqual([[NO, "*"]]);
        }
    });

    it("speaks once, and asks nothing more after that", async () => {
        let keep = (_why: Error) => {};
        const late = new Promise((_done, fail) => {
            keep = fail;
        });
        const silent = await run({ fetched: () => late });
        await vi.advanceTimersByTimeAsync(GIVES_UP);
        keep(new TypeError("Failed to fetch"));
        await vi.runAllTimersAsync();
        expect(silent.said).toEqual([[NO, "*"]]);
        expect(silent.made).toEqual([]);

        const held = await run({ fetched: kept });
        held.made[0]?.becomes("failed");
        held.made[0]?.becomes("closed");
        await vi.runAllTimersAsync();
        expect(held.said).toEqual([[YES, "*"]]);
    });
});
