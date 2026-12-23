import { lazy, Suspense } from "react";
import type { AgentEvent, Session } from "../api/types";
import { helperNote } from "../interactive";
import { useWords } from "../useWords";
import { OnTheMac, onMacOnly } from "./OnTheMac";

// The terminal emulator is a large library; it is only fetched when a terminal is first shown.
const TerminalBox = lazy(async () => {
    const module = await import("./TerminalBox");
    return { default: module.TerminalBox };
});

/**
 * An interactive helper in the place of a transcript and a message box: its live terminal, where
 * the user watches its Claude Code and answers its prompts and questions, and its last screen
 * once it has ended. Nothing of it is sent to an agent.
 */
export function HelperView({ session, events }: { session: Session; events: AgentEvent[] }) {
    const words = useWords();
    return (
        <section className="helper-view" aria-label="Interactive helper">
            <p className="helper-note">{helperNote(session, events, words.session)}</p>
            {onMacOnly("helper_terminal_open") ? (
                <OnTheMac
                    said="The helper's terminal is in Swarmed on the Mac."
                    className="terminal-box helper-on-the-mac"
                />
            ) : (
                <Suspense fallback={<div className="terminal-box" />}>
                    <TerminalBox sessionId={session.id} claude={undefined} helper />
                </Suspense>
            )}
        </section>
    );
}
