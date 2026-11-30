import type { AgentEvent, Session, TerminalOpened } from "./api/types";

// What an interactive helper's view says about it: Claude Code with its own screen, which
// another session's agent started for a tool Claude Code offers only there. Pure, so it can be
// tested.

/** What a helper's terminal shows when its Claude Code ended with a Swarmed that quit. */
export const GONE_WITH_SWARMED =
    "\u001b[2m(Its Claude Code ended when Swarmed quit; nothing of its screen was kept.)\u001b[0m\r\n";

/**
 * A helper's terminal as it is drawn: as it stands, or, ended with nothing kept, a line that
 * says so, since Swarmed keeps a helper's screen only while it runs.
 */
export function helperOpened(opened: TerminalOpened): TerminalOpened {
    if (!opened.ended || opened.replay !== "") {
        return opened;
    }
    return { ...opened, replay: GONE_WITH_SWARMED };
}

/** Whether the helper's Claude Code was heard to end. */
export function helperEnded(events: AgentEvent[]): boolean {
    return events.some((event) => event.type === "exited");
}

/**
 * The line above an interactive helper's terminal: what it is and that what it shows is the
 * user's alone, or that it has ended. `session` is the style's word for a session.
 */
export function helperNote(helper: Session, events: AgentEvent[], session: string): string {
    if (helperEnded(events)) {
        return `Its Claude Code has ended. What it showed stays here until you close this ${session}.`;
    }
    const reports =
        helper.parent === null ? "" : ` It reports to ${session} ${helper.parent} when it is done.`;
    return `Claude Code with its own screen, for a tool it offers only there. Answer its prompts here: nothing it shows is given to an agent.${reports}`;
}
