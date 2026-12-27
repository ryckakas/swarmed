import { describe, expect, it, vi } from "vitest";
import { AnswerGone, AnswerLost, NotSent } from "./api/client";
import type { TerminalOpened } from "./api/types";
import { NOT_TYPED, openedInTime, typedOnceOpen } from "./terminalOpening";
import { losing } from "./testLost";

const OPENED = { output: "$ " } as unknown as TerminalOpened;

/** A terminal being opened, with a command that waits to be typed into it. */
function opening() {
    const { remote, call } = losing();
    const going = call<TerminalOpened>();
    const terminal = { open: () => going.answer, opened: vi.fn(), failed: vi.fn() };
    const terminalWrite = vi.fn(async () => undefined);
    const opens = openedInTime({ remote }, Promise.resolve(), terminal);
    const typed = typedOnceOpen({ terminalWrite }, 3, "make test", opens);
    return { going, terminal, terminalWrite, typed };
}
const turn = () => new Promise((next) => setTimeout(next));

describe("a command that waits for its terminal", () => {
    it("is typed once that is open", async () => {
        const { going, terminal, terminalWrite, typed } = opening();
        await turn();
        expect(terminalWrite).not.toHaveBeenCalled();
        going.give(OPENED);
        await typed;
        expect(terminal.opened).toHaveBeenCalledExactlyOnceWith(OPENED);
        expect(terminalWrite).toHaveBeenCalledExactlyOnceWith(3, "make test\n");
    });

    it("is not typed into one found open only later, which is shown all the same", async () => {
        const { going, terminal, terminalWrite, typed } = opening();
        await turn();
        going.lose();
        going.give(OPENED);
        await expect(typed).rejects.toBe(NOT_TYPED);
        expect(terminal.opened).toHaveBeenCalledExactlyOnceWith(OPENED);
        expect(terminalWrite).not.toHaveBeenCalled();
    });

    it.each([new NotSent(), new AnswerLost(), new AnswerGone()])(
        "is not typed where it is not known to have opened, %#",
        async (error) => {
            const { going, terminal, terminalWrite, typed } = opening();
            going.refuse(error);
            await expect(typed).rejects.toBe(NOT_TYPED);
            expect(terminal.failed).toHaveBeenCalledExactlyOnceWith(error);
            expect(terminalWrite).not.toHaveBeenCalled();
        },
    );

    it("is typed where the Mac could not open it, as that starts a shell again", async () => {
        const { going, terminal, terminalWrite, typed } = opening();
        going.refuse("the shell ended");
        await typed;
        expect(terminal.failed).toHaveBeenCalledExactlyOnceWith("the shell ended");
        expect(terminalWrite).toHaveBeenCalledOnce();
    });
});
