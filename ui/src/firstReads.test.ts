import { describe, expect, it } from "vitest";
import { FirstReads } from "./firstReads";

type Name = "settings" | "stylesheet";

/** Reads that are answered by hand, in the order they were asked, with what was asked and said. */
function asked() {
    const asks: { name: Name; done(): void; failed(why: unknown): void }[] = [];
    const said: unknown[] = [];
    const read = (name: Name) => () =>
        new Promise<void>((done, failed) => asks.push({ name, done, failed }));
    const reads = new FirstReads<Name>(
        { settings: read("settings"), stylesheet: read("stylesheet") },
        (why) => said.push(why),
    );
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
    /** Settles the ask made `at`, by its place among all of them. */
    const settle = async (at: number, how: "done" | "failed") => {
        const ask = asks[at];
        if (ask === undefined) {
            throw new Error(`nothing was asked ${at}`);
        }
        ask[how](`${ask.name} ${at}`);
        await settled();
    };
    return { reads, said, names: () => asks.map((ask) => ask.name), settle };
}

describe("what a window reads once", () => {
    it("is read once, however often the link comes up after it", async () => {
        const { reads, said, names, settle } = asked();
        reads.begin(["settings", "stylesheet"]);
        await settle(0, "done");
        await settle(1, "done");
        reads.linkCameUp();
        reads.linkCameUp();
        expect(names()).toEqual(["settings", "stylesheet"]);
        expect(said).toEqual([]);
    });

    it("goes again as the link comes up where it failed, and nothing else with it", async () => {
        const { reads, said, names, settle } = asked();
        reads.begin(["settings", "stylesheet"]);
        await settle(0, "done");
        await settle(1, "failed");
        expect(said).toEqual(["stylesheet 1"]);
        expect(names()).toHaveLength(2);
        reads.linkCameUp();
        expect(names()).toEqual(["settings", "stylesheet", "stylesheet"]);
        await settle(2, "done");
        reads.linkCameUp();
        expect(names()).toHaveLength(3);
    });

    it("is not asked twice while it is under way, and goes again if it fails after the link is back", async () => {
        const { reads, said, names, settle } = asked();
        reads.begin(["settings"]);
        reads.linkCameUp();
        expect(names()).toEqual(["settings"]);
        await settle(0, "failed");
        expect(names()).toEqual(["settings", "settings"]);
        // It goes again by itself, so nobody is told that it failed.
        expect(said).toEqual([]);
        await settle(1, "done");
        reads.linkCameUp();
        expect(names()).toHaveLength(2);
    });

    it("does not go round where it always fails: once for each time the link comes up", async () => {
        const { reads, said, names, settle } = asked();
        reads.begin(["settings"]);
        reads.linkCameUp();
        await settle(0, "failed");
        await settle(1, "failed");
        expect(names()).toHaveLength(2);
        expect(said).toEqual(["settings 1"]);
        reads.linkCameUp();
        await settle(2, "failed");
        expect(names()).toHaveLength(3);
    });

    it("counts as read by an answer to a later ask of it, whatever became of the first", async () => {
        const { reads, said, names, settle } = asked();
        reads.begin(["settings"]);
        reads.begin(["settings"]);
        await settle(1, "done");
        await settle(0, "failed");
        reads.linkCameUp();
        expect(names()).toHaveLength(2);
        expect(said).toEqual([]);
    });

    it("goes again where the ask after a change failed, though it was read before", async () => {
        const { reads, names, settle } = asked();
        reads.begin(["settings"]);
        reads.begin(["settings"]);
        await settle(0, "done");
        await settle(1, "failed");
        reads.linkCameUp();
        expect(names()).toHaveLength(3);
    });
});
