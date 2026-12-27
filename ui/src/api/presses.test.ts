import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnswerGone, AnswerLost, LinkError, NotSent } from "./client";
import { changes, LIMITS } from "./linkStanding";
import { SERVED, SHELL } from "./mockPairing";
import {
    ANSWER_UNUSED,
    type Asks,
    type Came,
    cameOf,
    findOut,
    isPress,
    namedBy,
    newKey,
    refusedPress,
    Sought,
    settledBy,
    UNKNOWN,
} from "./presses";

/** What became of `run`, which may throw. */
function outcome(run: () => unknown): unknown {
    try {
        return { answered: run() };
    } catch (error) {
        return error;
    }
}

describe("which calls are a press", () => {
    /** All the Mac serves that is named. A command added there belongs in one of both lists. */
    const NAMED = [
        "session_send",
        "session_enqueue",
        "session_queue_edit",
        "session_send_queued",
        "session_send_now",
        "session_message_now",
        "session_tell_now",
        "session_allow",
        "session_deny",
        "session_answer",
        "session_command_answer",
        "config_answer",
        "browser_site_answer",
        "session_interrupt",
        "session_configure",
        "session_new",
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
        "terminal_open",
        "claude_terminal_open",
        "claude_terminal_close",
        "helper_terminal_open",
        "browser_open",
        "browser_stop",
        "browser_go",
        "browser_tab_new",
        "browser_tab_close",
        "browser_dialog",
        "browser_pick",
        "browser_pick_end",
        "device_open",
        "device_stop",
    ];
    /** All that changes something and still is none. */
    const UNNAMED = [
        "terminal_write",
        "claude_terminal_write",
        "browser_mouse",
        "browser_key",
        "browser_text",
        "device_touch",
        "device_key",
        "device_text",
        "device_wheel",
        "session_images_keep",
        "task_name_for",
        "session_queue_hold",
        "session_mark_read",
        "session_queue_let_go",
    ];
    const served = [...SERVED, ...SHELL];

    it("is told of each command the Mac serves that changes something", () => {
        expect(served.filter(isPress).sort()).toEqual([...NAMED].sort());
        const others = served.filter((command) => changes(command) && !isPress(command));
        expect(others.sort()).toEqual([...UNNAMED].sort());
    });

    it("is one the Mac serves one day and this page does not know", () => {
        expect(isPress("session_forget_everything")).toBe(true);
    });

    it("is none of what only reads", () => {
        expect(isPress("overview")).toBe(false);
        expect(isPress("session_events")).toBe(false);
    });

    it("has only presses among those the screens show the end of by themselves", () => {
        expect([...ANSWER_UNUSED].filter((command) => !NAMED.includes(command))).toEqual([]);
    });

    it("has every other told apart, as each that takes words along, for its caller to look", () => {
        const used = NAMED.filter((command) => !ANSWER_UNUSED.has(command));
        expect(used.sort()).toEqual([
            "browser_open",
            "browser_pick",
            "browser_site_answer",
            "browser_stop",
            "browser_tab_new",
            "claude_terminal_open",
            "config_answer",
            "device_open",
            "helper_terminal_open",
            "session_allow",
            "session_answer",
            "session_app_call",
            "session_close",
            "session_command_answer",
            "session_configure",
            "session_deny",
            "session_enqueue",
            "session_message_now",
            "session_new",
            "session_queue_edit",
            "session_rename",
            "session_send",
            "session_send_now",
            "session_send_queued",
            "session_tell_now",
            "task_done",
            "task_new",
            "task_start",
            "task_undone",
            "terminal_open",
        ]);
    });
});

describe("a press's key", () => {
    it("is of a form the Mac takes, and another each time", () => {
        const keys = Array.from({ length: 200 }, newKey);
        for (const key of keys) {
            expect(key).toMatch(/^[0-9a-f]{32}$/);
        }
        expect(new Set(keys).size).toBe(200);
    });

    it("is made without what a page over http has not", () => {
        const spied = vi.spyOn(crypto, "randomUUID").mockImplementation(() => {
            throw new TypeError("crypto.randomUUID is not a function");
        });
        expect(newKey()).toHaveLength(32);
        spied.mockRestore();
    });

    it("goes into the two headers alone", () => {
        const press = { key: "k".repeat(32), run: "r1", token: "t0k" };
        expect(namedBy(press)).toEqual({ "Swarmed-Press": press.key, "Swarmed-Run": "r1" });
        expect(namedBy(null)).toEqual({});
    });
});

describe("what the Mac says came of a press", () => {
    it("is read by its known words alone", () => {
        const done = { press: "done", status: 200, answer: null };
        expect(cameOf(done)).toEqual(done);
        const refused = { press: "done", status: 400, answer: { error: "no" } };
        expect(cameOf({ ...refused, more: 1 })).toEqual(refused);
        expect(cameOf({ press: "not_done" })).toEqual({ press: "not_done" });
        expect(cameOf({ press: "answer_gone" })).toEqual({ press: "answer_gone" });
    });

    it.each([
        { press: "another_run" },
        { press: "half_done" },
        { press: "half_done", status: 200, answer: null },
        { press: "done" },
        { press: "done", status: 200 },
        { press: "done", status: "200", answer: null },
        { press: 7 },
        { error: "Nothing is here." },
        "not_done",
        null,
        undefined,
    ])("is unknown for %j", (body) => {
        expect(cameOf(body)).toEqual(UNKNOWN);
    });

    it("is read from its refusal of a call, too", () => {
        const word = (press: unknown) => refusedPress({ error: "No.", press });
        expect(word("void")).toEqual({ press: "not_done" });
        expect(word("answer_gone")).toEqual({ press: "answer_gone" });
        expect(word("another_run")).toEqual(UNKNOWN);
        expect(word("not_this")).toEqual(UNKNOWN);
        expect(word("later")).toEqual(UNKNOWN);
        expect(word(7)).toEqual(UNKNOWN);
    });

    it("leaves a refusal its own words that is about something else", () => {
        expect(refusedPress({ error: "No." })).toBeNull();
        expect(refusedPress({ error: "No.", press: null })).toBeNull();
        expect(refusedPress(null)).toBeNull();
    });
});

describe("what a call settles as", () => {
    const by = (came: Came, command = "session_new", ask?: () => Promise<unknown>) =>
        outcome(() => settledBy(command, came, ask));

    it("is the press's own answer, or its own refusal", () => {
        expect(by({ press: "done", status: 200, answer: { id: 3 } })).toEqual({
            answered: { id: 3 },
        });
        expect(by({ press: "done", status: 400, answer: { error: "no such task" } })).toBe(
            "no such task",
        );
        expect(by({ press: "done", status: 500, answer: null })).toBe("The Mac answered 500");
    });

    it("is not sent where the Mac did not get it", () => {
        const error = by({ press: "not_done" });
        expect(error).toBeInstanceOf(NotSent);
        expect(String(error)).toBe("Not sent: the Mac did not get this.");
    });

    it("is only got where the answer is no longer kept, and says so to who has to look", () => {
        const gone: Came = { press: "answer_gone" };
        expect(by(gone, "session_interrupt")).toEqual({ answered: undefined });
        const error = by(gone, "session_send");
        expect(error).toBeInstanceOf(AnswerGone);
        // Its words are shown however the link stands.
        expect(error).not.toBeInstanceOf(LinkError);
        expect(String(error)).toBe("The Mac got this, but no longer knows what came of it.");
    });

    it("stays unknown otherwise, with a way to ask later where there is one", () => {
        const ask = async () => null;
        const lost = by(UNKNOWN, "session_new", ask);
        expect(lost).toBeInstanceOf(AnswerLost);
        expect((lost as AnswerLost).ask).toBe(ask);
        expect((by(UNKNOWN) as AnswerLost).ask).toBeUndefined();
    });
});

describe("asking what came of a press", () => {
    beforeEach(() => void vi.useFakeTimers());
    afterEach(() => void vi.useRealTimers());

    const DONE: Came = { press: "done", status: 200, answer: null };
    /** A link that is up, over which the Mac says `answers` one after the other, then nothing. */
    function asking(...answers: (Came | null)[]) {
        const ask = vi.fn(async () => answers.shift() ?? null);
        const asks: Asks = {
            isUp: () => true,
            untilUp: async () => undefined,
            ask,
            limits: LIMITS,
        };
        const ended = new AbortController();
        return { asks, ask, ended, found: () => findOut(asks, ended.signal) };
    }

    /** The same with no link, until `back` is called. */
    function away(...answers: (Came | null)[]) {
        const { asks, ask, ended } = asking(...answers);
        let up = false;
        let back = () => undefined as undefined;
        asks.isUp = () => up;
        asks.untilUp = (over) =>
            new Promise((goOn) => {
                back = () => {
                    up = true;
                    return void goOn();
                };
                over.addEventListener("abort", () => goOn());
            });
        return { ask, back: () => back(), found: () => findOut(asks, ended.signal) };
    }

    it("is asked again a second after no answer", async () => {
        const { ask, found } = asking(null, DONE);
        const came = found();
        await vi.advanceTimersByTimeAsync(999);
        expect(ask).toHaveBeenCalledTimes(1);
        await vi.advanceTimersByTimeAsync(1);
        await expect(came).resolves.toEqual(DONE);
        expect(ask).toHaveBeenCalledTimes(2);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("ends a minute after the loss where the Mac can be asked and does not say", async () => {
        const { ask, found } = asking();
        const settled = vi.fn();
        void found().then(settled);
        await vi.advanceTimersByTimeAsync(59_999);
        expect(settled).not.toHaveBeenCalled();
        await vi.advanceTimersByTimeAsync(1);
        expect(settled).toHaveBeenCalledWith(null);
        expect(ask).toHaveBeenCalledTimes(60);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("ends without a link too, once one that was coming back would be there", async () => {
        const { ask, found } = away();
        const settled = vi.fn();
        void found().then(settled);
        await vi.advanceTimersByTimeAsync(84_999);
        expect(settled).not.toHaveBeenCalled();
        await vi.advanceTimersByTimeAsync(1);
        expect(settled).toHaveBeenCalledWith(null);
        expect(ask).not.toHaveBeenCalled();
        expect(vi.getTimerCount()).toBe(0);
    });

    it("counts the time the page runs, not the clock's, which goes on over a locked phone", async () => {
        const { ask, back, found } = away(DONE);
        const came = found();
        await vi.advanceTimersByTimeAsync(5000);
        // The clock goes on, and no timer does. Then the link takes its time, longer than a call
        // is given whose time is over.
        vi.setSystemTime(Date.now() + 10 * 60_000);
        await vi.advanceTimersByTimeAsync(50_000);
        expect(ask).not.toHaveBeenCalled();
        back();
        await expect(came).resolves.toEqual(DONE);
        expect(ask).toHaveBeenCalledTimes(1);
    });

    it("still asks once over the new link where its timer ends as the page wakes", async () => {
        // Early on that takes one step of the count, and at its very end the count is over.
        for (const ran of [5000, 59_000]) {
            const { ask, back, found } = away(DONE);
            const settled = vi.fn();
            const came = found();
            void came.then(settled);
            await vi.advanceTimersByTimeAsync(ran);
            vi.setSystemTime(Date.now() + 10 * 60_000);
            await vi.advanceTimersToNextTimerAsync();
            // The old link is looked at, and a new one made.
            await vi.advanceTimersByTimeAsync(LIMITS.answer + LIMITS.attempt);
            expect(settled).not.toHaveBeenCalled();
            back();
            await expect(came).resolves.toEqual(DONE);
            expect(ask).toHaveBeenCalledTimes(1);
            expect(vi.getTimerCount()).toBe(0);
        }
    });

    it("ends a question the Mac holds open with it, and no earlier", async () => {
        const { asks, ended } = asking();
        const signals: AbortSignal[] = [];
        const ask = (over: AbortSignal) =>
            new Promise<null>((done) => {
                signals.push(over);
                over.addEventListener("abort", () => done(null));
            });
        const came = findOut({ ...asks, ask }, ended.signal);
        await vi.advanceTimersByTimeAsync(59_999);
        expect(signals.map((signal) => signal.aborted)).toEqual([false]);
        await vi.advanceTimersByTimeAsync(1);
        await expect(came).resolves.toBeNull();
        expect(signals).toHaveLength(1);
        expect(vi.getTimerCount()).toBe(0);
    });

    it("ends at once where the Mac can say nothing of it any more, for good", async () => {
        const { ended, found } = asking();
        const came = found();
        await vi.advanceTimersByTimeAsync(10);
        ended.abort();
        await expect(came).resolves.toEqual(UNKNOWN);
        expect(vi.getTimerCount()).toBe(0);
        await expect(found()).resolves.toEqual(UNKNOWN);
    });
});

describe("who is told that an answer is being looked for", () => {
    it("is the one who holds that very call, once, also where it asks later", async () => {
        const sought = new Sought();
        let say: () => void = () => undefined;
        const call = sought.run((is) => {
            say = is;
            return new Promise<void>(() => undefined);
        });
        const told = vi.fn();
        sought.when(call, told);
        const other = vi.fn();
        sought.when(
            call.then(() => undefined),
            other,
        );
        expect(told).not.toHaveBeenCalled();
        say();
        expect(told).toHaveBeenCalledTimes(1);
        const late = vi.fn();
        sought.when(call, late);
        expect(late).toHaveBeenCalledTimes(1);
        expect(other).not.toHaveBeenCalled();
    });
});
