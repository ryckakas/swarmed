import { useStore } from "../store";
import { awaySaid, type Line } from "./linkSaid";

/**
 * That the Mac cannot be reached, and why, with a way to try at once; and for a while after, that
 * it answers again (`linkSaid.ts`). All it has said since it came keeps its room, unseen, so that
 * it is as high the whole time.
 */
export function LinkLine({ line: { says, last } }: { line: Line }) {
    const link = useStore((state) => state.link);
    const retryLink = useStore((state) => state.retryLink);
    const trying = !link.up && link.trying;
    return (
        <div className="phone-link" data-says={says}>
            {/* There from the start, so that a screen reader tells what comes into it. */}
            <div className="phone-link-said" role="status">
                {last !== null && <p className="phone-link-away">{awaySaid(last, new Date())}</p>}
                {/* Not while it is being looked at once more. */}
                {says === "back" && link.up && (
                    <p className="phone-link-back">The Mac answers again.</p>
                )}
            </div>
            {last !== null && (
                <button
                    type="button"
                    className="button phone-link-try"
                    data-trying={trying}
                    onClick={retryLink}
                >
                    <span>Try again</span>
                    <span>Trying…</span>
                </button>
            )}
        </div>
    );
}
