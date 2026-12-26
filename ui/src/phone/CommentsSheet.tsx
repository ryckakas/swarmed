import { MAYBE_SENT_HINT } from "../components/ReviewBar";
import { useReview } from "../components/useReview";
import { ordered, type ReviewComment } from "../review";
import { useStore } from "../store";
import { type Source, useTurns } from "../useChanges";
import { commentsSaid, countOf, type Lot, openedFrom, showingComment } from "./lots";
import { pickedKey } from "./picked";
import { Sheet } from "./Sheet";
import { useLots } from "./useLots";

interface Props {
    sessionId: number;
    /** Whose changes are on screen; `null` while that is not known yet. */
    source: Source | null;
    onClose(): void;
}

/**
 * Every comment on the task's changes that is not sent yet, where it is and what it says, also
 * where its line is in no diff any more: each leads to its file, at its line. In a group's task
 * they stand under what they are sent with, one repository or the turns. Here alone they are
 * dropped, each lot by itself, and never beside Send.
 *
 * It is drawn by the foot it opens from (`ReviewFoot`), which stays for as long as it is open: as a
 * comment is gone to, sheet and foot make way for the file in one go.
 */
export function CommentsSheet({ sessionId, source, onClose }: Props) {
    const lots = useLots(sessionId);
    const latest = useLatestTurn(sessionId, lots, source);
    const goTo = (lot: Lot, from: Source, comment: ReviewComment) => {
        const { showOnPhone, showTurn } = useStore.getState();
        onClose();
        // So that Back from the file leads to the list it is in, where that is known.
        if (lot.on === "repository") {
            showTurn(sessionId, null);
        } else if (lot.on === "turns" && from.kind === "turn") {
            showTurn(sessionId, from.message);
        }
        showOnPhone(sessionId, showingComment(lot, from, comment));
    };
    return (
        <Sheet
            title="Comments not sent yet"
            // What they say and where is kept here, and so is what drops them.
            local={true}
            moved={lots.map(({ taskId, comments }) => `${taskId}:${comments.length}`).join(" ")}
            onClose={onClose}
        >
            {lots.map((lot) => {
                const from = openedFrom(lot, source, latest);
                return (
                    <LotOf
                        key={lot.taskId}
                        lot={lot}
                        onGoTo={from && ((comment) => goTo(lot, from, comment))}
                        onCleared={() => {
                            if (countOf(lots) === lot.comments.length) {
                                onClose();
                            }
                        }}
                    />
                );
            })}
        </Sheet>
    );
}

/**
 * The latest turn of session `sessionId`, read only where a comment on a turn could not be gone to
 * without it; `null` until then. Where no turn is known, as none is kept or they cannot be read, it
 * is the whole of the lot: that has no diff to show, which the file says over the comment. The
 * first turn in its place would show what the comment was not made on.
 */
function useLatestTurn(sessionId: number, lots: Lot[], source: Source | null): Source | null {
    const onTurns = lots.find(({ on }) => on === "turns");
    const wanted = source?.kind !== "turn" && onTurns !== undefined;
    const turns = useTurns(wanted ? sessionId : null, 0);
    if (!wanted || turns === null) {
        return null;
    }
    const latest = turns.at(-1);
    return latest ? { kind: "turn", session: sessionId, message: latest.message } : onTurns.whole;
}

interface LotProps {
    lot: Lot;
    /** Goes to a comment in its file; `null` while it is not known where that is read. */
    onGoTo: ((comment: ReviewComment) => void) | null;
    /** Called once its comments were dropped. */
    onCleared(): void;
}

/** What is sent together: over it what it is of, in a group's task, and after it what drops it. */
function LotOf({ lot, onGoTo, onCleared }: LotProps) {
    const { maybeSent, discard } = useReview(lot.taskId);
    const { on, repository, comments } = lot;
    const count = comments.length;
    const where = on === "turns" ? "on turns" : `in ${repository}`;
    return (
        <section className="phone-lot">
            {on !== "task" && (
                <h3>
                    {repository ?? "On turns"}
                    <span className="phone-row-note">
                        {" "}
                        {onGoTo === null
                            ? "reading which turn…"
                            : `${commentsSaid(count)}, sent together`}
                    </span>
                </h3>
            )}
            {maybeSent && <p className="phone-lot-maybe">{MAYBE_SENT_HINT}</p>}
            <ul>
                {ordered(comments).map((comment) => (
                    <li key={pickedKey(comment.path, comment)}>
                        <button
                            type="button"
                            className="phone-sheet-row phone-lot-row"
                            disabled={onGoTo === null}
                            onClick={() => onGoTo?.(comment)}
                        >
                            <span className="phone-row-text">
                                <span className="phone-row-note phone-lot-where">
                                    {comment.path}:{comment.line}
                                    {comment.side === "old" && " (removed)"}
                                    {comment.maybeSent && ", maybe sent already"}
                                </span>
                                <span className="phone-lot-said">{comment.text}</span>
                            </span>
                        </button>
                    </li>
                ))}
            </ul>
            <button
                type="button"
                className="button phone-lot-clear"
                onClick={() => {
                    discard();
                    onCleared();
                }}
            >
                {on === "task" ? clearSaid(count) : `Clear ${count} ${where}`}
            </button>
        </section>
    );
}

/** What drops all of a task's comments, of which there may be one. */
function clearSaid(count: number): string {
    return count === 1 ? "Clear it" : `Clear all ${count}`;
}
