import { useState } from "react";
import { api } from "../api";
import type { Session } from "../api/types";
import { alsoCloseSaid, closeStopsSaid, workerRows } from "../closing";
import { sessionKept, workersKept } from "../pinned";
import { useStore } from "../store";
import { findSession, findSessionHome } from "../tree";
import { useWords } from "../useWords";
import { useAsked, useWorkersKey, WorkersToClose } from "./CloseWorkers";
import { Dialog } from "./Dialog";
import { NeedsHost } from "./NeedsHost";
import { macOnly } from "./OnTheMac";
import { useTouch } from "./touch";
import { useSaidInDialog } from "./useSaidInDialog";

/**
 * Asks what to do with a session whose close button was pressed: keep it, put it away with its
 * conversation kept, or delete it for good. For a session that is put away already, only the
 * last is left to ask. Nothing goes by one stray click.
 *
 * Under a finger there is no deleting, nor a word of it: that is done in Swarmed on the Mac alone.
 */
export function CloseSessionDialog() {
    const closing = useStore((state) => findSession(state.projects, state.closing));
    const deleting = useStore((state) => state.deleting);
    const touch = useTouch();
    // Asked about another, it starts again: nothing ticked for the last carries over.
    if (closing) {
        return <CloseAsk key={`close-${closing.id}`} session={closing} />;
    }
    return deleting && !touch ? (
        <DeleteAsk key={`delete-${deleting.id}`} session={deleting} />
    ) : null;
}

/** Withdraws the question, whichever it was. */
function useWithdraw() {
    const askToClose = useStore((state) => state.askToClose);
    const askToDelete = useStore((state) => state.askToDelete);
    return () => {
        askToClose(null);
        askToDelete(null);
    };
}

/**
 * The button that deletes the session for good, open or closed: off while a pin keeps it, and in
 * a window elsewhere, which can close a session and never delete one.
 */
function DeleteButton({ id, kept = null }: { id: number; kept?: string | null }) {
    const words = useWords();
    const remove = useStore((state) => state.deleteSession);
    return (
        <button
            type="button"
            className="button button-danger"
            disabled={kept !== null}
            title={kept ?? undefined}
            onClick={() => void remove(api, id)}
            {...macOnly("session_delete")}
        >
            {words.deleteSession}
        </button>
    );
}

/** What deleting does, said under either question. */
function DeleteSaid() {
    const words = useWords();
    return (
        <p>
            <strong>{words.deleteSession}</strong> removes the conversation for good, to free the
            room it takes. This cannot be undone. The task and its files stay as they are either
            way.
        </p>
    );
}

/**
 * Closing an open session. When others work for it, however far down and in whichever task,
 * they are listed, read again while the dialog is open whenever who works for whom changes,
 * and a tick box, unticked to begin with, closes them too. A pinned session can be neither
 * closed nor deleted, nor can workers be taken along while one of them is pinned (`pinned.ts`):
 * the buttons, or the tick box, are off, and the dialog says to unpin first.
 */
function CloseAsk({ session }: { session: Session }) {
    const words = useWords();
    const touch = useTouch();
    const withdraw = useWithdraw();
    const close = useStore((state) => state.close);
    const projects = useStore((state) => state.projects);
    const again = useWorkersKey((all) => findSessionHome(all, session)?.project);
    const under = useAsked(String(session.id), again, () =>
        api.sessionDescendants(session.id, false),
    );
    const rows = workerRows(under, projects, session.task_id);
    const [ticked, setTicked] = useState(false);
    const kept = sessionKept(session);
    const held = workersKept(under, words);
    const { problem, busy, after } = useSaidInDialog();
    const withWorkers = ticked && rows.length > 0 && held === null;
    // Putting away is the main button, since it loses no conversation.
    return (
        <Dialog
            title={words.closeAsk}
            size={rows.length > 0 ? "medium" : "small"}
            closeOnBackdrop={!withWorkers}
            busy={busy}
            onClose={withdraw}
            dismiss="Keep it"
            problem={problem}
            moved={`${rows.length} ${held} ${closeStopsSaid(session)}`}
            actions={
                <>
                    {!touch && <DeleteButton id={session.id} kept={kept} />}
                    <NeedsHost>
                        <button
                            type="button"
                            className="button button-primary"
                            disabled={kept !== null}
                            title={kept ?? undefined}
                            onClick={() => void after(close(api, session.id, withWorkers))}
                        >
                            {busy ? "Closing…" : words.archiveSession}
                        </button>
                    </NeedsHost>
                </>
            }
        >
            <p className="dialog-subject">{session.title || words.untitled}</p>
            {kept !== null && <p className="put-away-said">{kept}.</p>}
            {rows.length > 0 && (
                <WorkersToClose
                    heading={`${words.workingFor}:`}
                    rows={rows}
                    label={alsoCloseSaid(rows.length, words)}
                    ticked={ticked}
                    disabled={busy}
                    held={held === null ? null : `${held}.`}
                    onTick={setTicked}
                />
            )}
            <ArchiveSaid session={session} workersStay={rows.length > 0 && !withWorkers} />
            {!touch && <DeleteSaid />}
        </Dialog>
    );
}

/**
 * What putting an open session away does: what it stops, and that it can be brought back, which
 * an interactive helper cannot.
 */
function ArchiveSaid({ session, workersStay }: { session: Session; workersStay: boolean }) {
    const words = useWords();
    const list = useTouch() ? "the list" : "the sidebar";
    const stops = closeStopsSaid(session);
    return (
        <p>
            {stops === null ? "" : `${stops} `}
            <strong>{words.archiveSession}</strong>{" "}
            {session.interactive
                ? `takes the session out of ${list} for good, with its Claude Code: an interactive helper cannot be reopened.`
                : `takes the session out of ${list} and keeps its conversation: it can be brought back from under its task.`}
            {workersStay ? " Those that work for it stay open, working for it." : ""}
        </p>
    );
}

/** Deleting a session that is put away already: the only thing left to ask. */
function DeleteAsk({ session }: { session: { id: number; title: string } }) {
    const words = useWords();
    const withdraw = useWithdraw();
    // There is no main button: the keyboard starts on keeping the session.
    return (
        <Dialog
            title={`${words.deleteSession} this session for good?`}
            size="small"
            closeOnBackdrop={true}
            onClose={withdraw}
            dismiss="Keep it"
            actions={<DeleteButton id={session.id} />}
        >
            <p className="dialog-subject">{session.title || words.untitled}</p>
            <DeleteSaid />
        </Dialog>
    );
}
