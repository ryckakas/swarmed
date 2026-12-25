import type { AgentEvent, Session } from "../api/types";
import { helperEnded, helperNote } from "../interactive";
import { useWords } from "../useWords";
import { LazyTerminal } from "./LazyTerminal";
import { OnTheMac, onMacOnly, useElsewhere } from "./OnTheMac";

/**
 * An interactive helper in the place of a transcript and a message box: its live terminal, where
 * the user watches its Claude Code and answers its prompts and questions, and its last screen
 * once it has ended. Nothing of it is sent to an agent. The phone screens show no terminal, and
 * say where it is.
 */
export function HelperView({ session, events }: { session: Session; events: AgentEvent[] }) {
    const words = useWords();
    const elsewhere = useElsewhere("helper_terminal_open");
    return (
        <section className="helper-view" aria-label="Interactive helper">
            {elsewhere === null && (
                <p className="helper-note">{helperNote(session, events, words.session)}</p>
            )}
            {elsewhere !== null || onMacOnly("helper_terminal_open") ? (
                <OnTheMac
                    said={
                        elsewhere === null
                            ? "The helper's terminal is in Swarmed on the Mac."
                            : saidOnTouch(elsewhere, helperEnded(events))
                    }
                    className="terminal-box helper-on-the-mac"
                />
            ) : (
                <LazyTerminal sessionId={session.id} claude={undefined} helper />
            )}
        </section>
    );
}

/** All the phone screens say of a helper: its note is about a terminal that is not under it. */
function saidOnTouch(elsewhere: string, ended: boolean): string {
    return ended
        ? `This helper's Claude Code has ended. What it showed is in ${elsewhere}.`
        : `This helper is Claude Code in a terminal of its own, in ${elsewhere}. Answer its prompts there.`;
}
