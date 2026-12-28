import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { type LinkCause, LinkError } from "./client";
import { type Attempt, changes, LIMITS, LinkKeeper, Standing } from "./linkStanding";
import { SERVED, SHELL } from "./mockPairing";

describe("what goes through while the link is down", () => {
    /** All the Mac serves that is refused meanwhile. A command added there belongs in one of both. */
    const REFUSED = [
        "session_send",
        "session_enqueue",
        "session_queue_edit",
        "session_queue_hold",
        "session_queue_let_go",
        "session_send_queued",
        "session_send_now",
        "session_message_now",
        "session_tell_now",
        "session_mark_read",
        "session_allow",
        "session_deny",
        "session_answer",
        "session_command_answer",
        "config_answer",
        "browser_site_answer",
        "session_interrupt",
        "session_configure",
        "session_new",
        "task_name_for",
        "task_new",
        "task_start",
        "task_setup",
        "task_setup_stop",
        "task_start_anyway",
        "session_rename",
        "session_pin",
        "session_snooze",
        "session_close",
        "session_reopen",
        "task_done",
        "task_undone",
        "session_app_call",
        "session_images_keep",
        "terminal_open",
        "terminal_write",
        "claude_terminal_open",
        "claude_terminal_write",
        "claude_terminal_close",
        "helper_terminal_open",
        "browser_open",
        "browser_stop",
        "browser_mouse",
        "browser_key",
        "browser_text",
        "browser_go",
        "browser_tab_new",
        "browser_tab_close",
        "browser_dialog",
        "browser_pick",
        "browser_pick_end",
        "device_open",
        "device_stop",
        "device_touch",
        "device_key",
        "device_text",
        "device_wheel",
    ];

    it("is what reads, by name, and nothing that changes something", () => {
        expect([...SERVED, ...SHELL].filter(changes).sort()).toEqual([...REFUSED].sort());
    });

    it("is nothing the Mac serves one day and this page does not know", () => {
        expect(changes("session_forget_everything")).toBe(true);
    });
});

describe("how the link stands", () => {
    it("is told only as it changes", () => {
        const standing = new Standing(() => null);
        const told = vi.fn();
        const stop = standing.on(told);
        standing.up();
        expect(told).not.toHaveBeenCalled();
        standing.down({ trying: true, proven: false });
        standing.down({ trying: true, proven: true });
        expect(told).toHaveBeenCalledTimes(1);
        standing.down({ trying: false, proven: true });
        standing.up();
        expect(told).toHaveBeenCalledTimes(3);
        stop();
        standing.down({ trying: true, proven: true });
        expect(told).toHaveBeenCalledTimes(3);
    });

    it("still lets go what is pressed while the link is only asked about", () => {
        const standing = new Standing(() => null);
        const early = standing.press();
        standing.asked();
        const meanwhile = standing.press();
        expect(standing.now()).toMatchObject({ up: false, trying: true });
        expect([early(), meanwhile()]).toEqual([true, true]);
        standing.down({ trying: true, proven: true });
        standing.up();
        expect([early(), meanwhile()]).toEqual([false, false]);
    });

    it("lets go nothing pressed before it was lost, though it is up again", () => {
        const standing = new Standing(() => null);
        const early = standing.press();
        expect(early()).toBe(true);
        standing.down({ trying: true, proven: false });
        const meanwhile = standing.press();
        expect([early(), meanwhile()]).toEqual([false, false]);
        standing.up();
        expect([early(), meanwhile()]).toEqual([false, false]);
        expect(standing.press()()).toBe(true);
    });

    it("names what this device knows once the Mac is out of reach, and as it changes", () => {
        let cause: LinkCause | null = "offline";
        const standing = new Standing(() => cause);
        standing.down({ trying: true, proven: false });
        expect(standing.now()).toMatchObject({ kind: "silent" });
        standing.down({ trying: false, proven: true });
        expect(standing.now()).toMatchObject({ kind: "offline" });
        cause = null;
        standing.down({ trying: true, proven: true });
        expect(standing.now()).toMatchObject({ kind: "silent" });
    });

    it("names it at once where the link is held on this device, also while it is asked about", () => {
        for (const speaks of [
            (standing: Standing) => standing.asked(),
            (standing: Standing) => standing.down({ trying: true, proven: false }),
        ]) {
            const standing = new Standing(() => "connecting", true);
            speaks(standing);
            expect(standing.now()).toMatchObject({ up: false, kind: "connecting" });
        }
    });
});

describe("a try asked for by hand", () => {
    beforeEach(() => void vi.useFakeTimers());
    afterEach(() => void vi.useRealTimers());

    /** A keeper that follows a Mac which takes everything and says nothing. */
    function silent() {
        const tries: Attempt[] = [];
        const asked: AbortSignal[] = [];
        const ended = (signal: AbortSignal) =>
            new Promise<void>((done) => signal.addEventListener("abort", () => done()));
        const keeper = new LinkKeeper(
            {
                stream: (attempt) => {
                    tries.push(attempt);
                    return ended(attempt.signal);
                },
                answers: async (signal) => {
                    asked.push(signal);
                    await ended(signal);
                    return false;
                },
                giveUp: () => undefined,
                overtaken: () => undefined,
                paired: () => true,
                untilPaired: () => new Promise(() => undefined),
            },
            new Standing(() => null),
            LIMITS,
            () => 600_000,
            undefined,
        );
        void keeper.follow();
        return { keeper, tries, asked };
    }

    it("is one, however often it is asked for in a row, until it seems to hang", async () => {
        const { keeper, tries } = silent();
        await vi.advanceTimersByTimeAsync(LIMITS.attempt);
        expect(keeper.standing.now()).toMatchObject({ up: false, trying: false });
        for (const wait of [0, 0, LIMITS.hangs - 1]) {
            await vi.advanceTimersByTimeAsync(wait);
            keeper.retry();
        }
        await vi.advanceTimersByTimeAsync(0);
        expect(tries).toHaveLength(2);
        await vi.advanceTimersByTimeAsync(LIMITS.hangs);
        keeper.retry();
        await vi.advanceTimersByTimeAsync(0);
        expect(tries).toHaveLength(3);
    });

    it("does not put off the word on a link that is being asked about", async () => {
        const { keeper, tries, asked } = silent();
        const [link] = tries;
        if (link === undefined) {
            throw new Error("the keeper tries at once");
        }
        keeper.made(link);
        await vi.advanceTimersByTimeAsync(LIMITS.hangs);
        keeper.doubt();
        await vi.advanceTimersByTimeAsync(LIMITS.answer - 1);
        keeper.retry();
        expect(asked).toHaveLength(1);
        expect(tries).toHaveLength(1);
        await vi.advanceTimersByTimeAsync(1);
        expect(tries).toHaveLength(2);
        // Nor does that word stand in the way of the next, once the link ended by itself.
        const [, next] = tries;
        next?.end();
        await vi.advanceTimersByTimeAsync(0);
        keeper.retry();
        await vi.advanceTimersByTimeAsync(0);
        expect(tries).toHaveLength(3);
    });

    it("begins at once where the link ended while it was being asked about", async () => {
        const { keeper, tries } = silent();
        const [link] = tries;
        if (link === undefined) {
            throw new Error("the keeper tries at once");
        }
        keeper.made(link);
        keeper.doubt();
        link.end();
        await vi.advanceTimersByTimeAsync(0);
        expect(keeper.standing.now()).toMatchObject({ up: false, trying: false });
        keeper.retry();
        await vi.advanceTimersByTimeAsync(0);
        expect(tries).toHaveLength(2);
    });
});

describe("an error of the link", () => {
    it("reads as what is said, with nothing before it", () => {
        expect(String(new LinkError())).toBe("The Mac did not answer.");
    });
});
