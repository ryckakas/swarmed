import { describe, expect, it, vi } from "vitest";
import { type LinkCause, LinkError } from "./client";
import { changes, Standing } from "./linkStanding";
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

    it("lets go nothing pressed before it went down, though it is up again", () => {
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
});

describe("an error of the link", () => {
    it("reads as what is said, with nothing before it", () => {
        expect(String(new LinkError())).toBe("The Mac did not answer.");
    });
});
