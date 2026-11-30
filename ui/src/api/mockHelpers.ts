// Interactive helpers in the sample (`helpers.rs`): `helper`, sent to a sample session, has its
// agent start one to read a claude.ai artifact (`MockAgent.startHelper`). The helper's pretend
// Claude Code waits on its permission prompt, so the sidebar shows it waiting. Enter or `1` in
// its terminal allows it: it reads the artifact, reports to the session that started it and
// ends its turn, as the core hears it from Claude Code's hooks. `2` refuses, and it goes on
// waiting at its prompt.

import type { AgentEvent, SessionStatus, TerminalOpened, TerminalOutput } from "./types";

/** The link a sample helper is to read. */
const ARTIFACT = "https://claude.ai/artifact/sample-pricing";

/** What a sample helper is asked to do. */
export const HELPER_ASKED = `Read the pricing table artifact at ${ARTIFACT} and save a copy as docs/pricing.html.`;

/** What a sample helper is called. */
export const HELPER_TITLE = "Read the pricing artifact";

/**
 * What a sample helper's session holds once it started for session `parent`: its first message,
 * with what the core adds to the prompt, and that it waits for the user.
 */
export function sampleHelperEvents(parent: number): AgentEvent[] {
    const prompt = `${HELPER_ASKED}

(You were started by session ${parent}, another agent session of the same user, working in this same worktree. When you are done, report what you did and found to it with the \`send_message\` tool, to session ${parent}.)`;
    return [
        { type: "user_message", text: prompt, from_session: parent },
        { type: "helper_state", waiting: true },
    ];
}

const BOLD = "\u001b[1m";
const DIM = "\u001b[2m";
const PLAIN = "\u001b[0m";

/** The pretend Claude Code's screen as it starts: its permission prompt. */
const ASKING = [
    `${BOLD}✻ Claude Code${PLAIN} ${DIM}(sample)${PLAIN}`,
    "",
    `> ${HELPER_ASKED}`,
    "",
    `● Artifact(read ${ARTIFACT})`,
    "",
    `${BOLD}Do you want to let Claude read this artifact?${PLAIN}`,
    "❯ 1. Yes",
    "  2. No, and tell Claude what to do differently (esc)",
    "",
].join("\r\n");

/** What it prints once it is allowed, having reported to session `parent`. */
function allowed(parent: number): string {
    return [
        "",
        "  ⎿ Read the pricing table: three tiers, prices with VAT",
        "",
        "● Write(docs/pricing.html)",
        "  ⎿ Wrote 84 lines",
        "",
        `● swarmed - send_message (MCP)(session_id: ${parent})`,
        "  ⎿ Delivered: that session has started on it.",
        "",
        `● Saved the pricing table to docs/pricing.html and told session ${parent}.`,
        "",
        "> ",
    ].join("\r\n");
}

/** What it prints once it is refused. */
const REFUSED = "\r\n  ⎿ Refused. What should Claude do instead?\r\n\r\n> ";

/** Its report, as the session it works for is left it. */
function report(id: number): string {
    return `Message from session ${id} ("${HELPER_TITLE}"), another agent session of the same user:

Saved the pricing table from ${ARTIFACT} to docs/pricing.html: three tiers, prices with VAT.`;
}

/** Where a sample helper tells what becomes of it, as the core publishes it. */
export interface HelperHost {
    publish(id: number, event: AgentEvent, status: SessionStatus | null): void;
}

/** One sample helper's screen, and whom it works for. */
interface Helper {
    parent: number;
    printed: string;
    answered: boolean;
}

/** The sample helpers' terminals, heard on the same stream as Claude Code's screens. */
export class MockHelperTerminals {
    readonly listeners = new Set<(output: TerminalOutput) => void>();
    private readonly helpers = new Map<number, Helper>();

    constructor(private readonly host: HelperHost) {}

    /** Starts the screen of helper `id`, which works for `parent`. */
    start(id: number, parent: number) {
        this.helpers.set(id, { parent, printed: ASKING, answered: false });
    }

    /** Whether session `id` is a sample helper. */
    has(id: number): boolean {
        return this.helpers.has(id);
    }

    open(id: number): TerminalOpened {
        const helper = this.helpers.get(id);
        if (helper === undefined) {
            throw new Error("that session is no interactive helper");
        }
        return { replay: helper.printed, end: helper.printed.length, run: 0, ended: false };
    }

    type(id: number, data: string) {
        const helper = this.helpers.get(id);
        if (helper === undefined || helper.answered) {
            return;
        }
        if (data.includes("\r") || data === "1") {
            this.allow(id, helper);
        } else if (data === "2" || data === "\u001b") {
            helper.answered = true;
            this.print(id, helper, REFUSED);
        }
    }

    private allow(id: number, helper: Helper) {
        helper.answered = true;
        this.host.publish(id, { type: "helper_state", waiting: false }, "working");
        this.print(id, helper, allowed(helper.parent));
        setTimeout(() => {
            const left: AgentEvent = { type: "user_message", text: report(id), from_session: id };
            this.host.publish(helper.parent, left, null);
            const done: AgentEvent = {
                type: "turn_done",
                is_error: false,
                result: null,
                cost_usd: null,
                duration_ms: null,
            };
            this.host.publish(id, done, "idle");
        }, 1200);
    }

    private print(id: number, helper: Helper, data: string) {
        const offset = helper.printed.length;
        helper.printed += data;
        for (const listener of this.listeners) {
            listener({ session_id: id, data, offset, ended: false, run: 0 });
        }
    }
}
