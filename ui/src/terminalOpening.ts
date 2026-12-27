import { AnswerGone, type Api, LinkError } from "./api/client";
import type { TerminalOpened } from "./api/types";
import { andLate } from "./foundLate";

// Opening a session's terminal, and typing the command into it that an action asked for. The
// command waits for the terminal, and goes nowhere where that was opened late, its answer lost with
// the link: it would run long after the press.

/** Said of a command that was to run in a shell the Mac only opened late. */
export const NOT_TYPED = "The command was not run: the terminal did not open in time.";

interface Terminal {
    /** Calls the Mac to open it. */
    open(): Promise<TerminalOpened>;
    opened(as: TerminalOpened): void;
    failed(error: unknown): void;
}

/**
 * Opens a terminal once `listening` to it, and tells it what came of that. Resolves to whether
 * something may still be typed into it by itself: also where it could not be opened, by the Mac's
 * own word, as a shell is started again by what is typed.
 */
export async function openedInTime(
    api: Pick<Api, "remote">,
    listening: Promise<unknown>,
    { open, opened, failed }: Terminal,
): Promise<boolean> {
    try {
        await listening;
        const { answer, late } = await andLate(api, open());
        opened(answer);
        return !late;
    } catch (error) {
        failed(error);
        return !(error instanceof LinkError || error instanceof AnswerGone);
    }
}

/** Types `command` into the shell of session `id`, as if the user had, once that `opens` in time. */
export async function typedOnceOpen(
    api: Pick<Api, "terminalWrite">,
    id: number,
    command: string,
    opens: Promise<boolean>,
): Promise<void> {
    if (!(await opens)) {
        throw NOT_TYPED;
    }
    await api.terminalWrite(id, `${command}\n`);
}
