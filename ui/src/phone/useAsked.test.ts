import { describe, expect, it } from "vitest";
import type { AgentEvent } from "../api/types";
import { askedNow, inTurn } from "./useAsked";

/** A read that ends when `end` is called, and notes in `started` that it was begun. */
function read(started: string[], name: string) {
    let end: (error?: Error) => void = () => undefined;
    const ended = new Promise<void>((resolve, reject) => {
        end = (error) => (error ? reject(error) : resolve());
    });
    const begin = () => {
        started.push(name);
        return ended;
    };
    return { begin, end: (error?: Error) => end(error) };
}

const settled = () => new Promise((resolve) => setTimeout(resolve));

describe("inTurn", () => {
    it("reads what sessions ask at once, and anything else after it", async () => {
        const started: string[] = [];
        const [one, two, other] = ["one", "two", "other"].map((name) => read(started, name));
        const reads = [
            inTurn(one?.begin ?? fails, true),
            // The rows are drawn together, whichever stands first.
            inTurn(other?.begin ?? fails, false),
            inTurn(two?.begin ?? fails, true),
        ];
        await settled();
        expect(started).toEqual(["one", "two"]);
        one?.end();
        two?.end();
        await settled();
        expect(started).toEqual(["one", "two", "other"]);
        other?.end();
        await Promise.all(reads);
    });

    it("goes on after one that failed, which only its own asker hears of", async () => {
        const started: string[] = [];
        const [one, other] = ["one", "other"].map((name) => read(started, name));
        const first = inTurn(one?.begin ?? fails, true);
        const later = inTurn(other?.begin ?? fails, false);
        one?.end(new Error("no link"));
        await expect(first).rejects.toThrow("no link");
        other?.end();
        await expect(later).resolves.toBeUndefined();
        expect(started).toEqual(["one", "other"]);
    });
});

describe("askedNow", () => {
    const old: AgentEvent[] = [{ type: "text", text: "old" }];
    const now: AgentEvent[] = [{ type: "text", text: "now" }];

    it("goes by the last it had after a new link, until it is read again", () => {
        expect(askedNow(undefined, false, undefined)).toEqual({ state: "reading" });
        expect(askedNow(old, false, undefined)).toEqual({ state: "read", events: old });
        expect(askedNow(undefined, false, old)).toEqual({ state: "read", events: old });
        expect(askedNow(now, false, old)).toEqual({ state: "read", events: now });
    });

    it("says that a read failed, even where it had something before", () => {
        expect(askedNow(undefined, true, undefined)).toEqual({ state: "failed" });
        expect(askedNow(undefined, true, old)).toEqual({ state: "failed" });
    });
});

function fails(): never {
    throw new Error("not made");
}
