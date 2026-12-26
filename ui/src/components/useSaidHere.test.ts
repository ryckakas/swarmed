import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { type SaidHere, useSaidHere } from "./useSaidHere";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

/** What the part drawn last was given. */
const here = {} as { said: SaidHere };

function Asks() {
    here.said = useSaidHere();
    return here.said.problem;
}

const drawn = () => drawnAgain(createElement(Asks));

describe("what went wrong with what a dialog or a sheet was asked for", () => {
    let answer: { yes(): void; no(why: Error): void };
    let done: Promise<void>;

    beforeEach(() => {
        forgotten();
        useStore.setState({ problem: null });
        drawn();
        done = here.said.run(
            () =>
                new Promise((yes, no) => {
                    answer = { yes, no };
                }),
        );
    });
    afterEach(() => useStore.setState({ problem: null }));

    it("is said there while that is open, and there alone, to be asked for again", async () => {
        drawn();
        expect(here.said.busy).toBe(true);
        answer.no(new Error("no such session"));
        await done;
        expect(drawn()).toBe("Error: no such session");
        expect(here.said.busy).toBe(false);
        expect(useStore.getState().problem).toBeNull();
    });

    it("is said where the app says such things once that is gone from the screen", async () => {
        drawn();
        forgotten();
        answer.no(new Error("no such session"));
        await done;
        expect(useStore.getState().problem).toBe("Error: no such session");
    });

    it("is nothing where it went through, and it takes no other press while it goes", async () => {
        answer.yes();
        await done;
        expect(drawn()).toBe("");
        expect(here.said.busy).toBe(true);
        expect(useStore.getState().problem).toBeNull();
    });
});
