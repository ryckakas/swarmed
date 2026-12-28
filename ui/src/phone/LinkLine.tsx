import { TryAgain } from "../components/TryAgain";
import { useOwnScreen } from "../phoneApp";
import { useStore } from "../store";
import { awaySaid, type Line } from "./linkSaid";

/**
 * That the Mac cannot be reached, and why, with a way to try at once; and for a while after, that
 * it answers again (`linkSaid.ts`). What it said last keeps its room meanwhile, unseen. So does that
 * the Mac does not answer, from the start: it is what mostly comes of "Connecting to the Mac.", and
 * longer, and with larger text it would push the buttons down. Only what is said of an app that is
 * too old is longer still, and that is rare, and stays.
 *
 * Inside the phone app it also leads to the app's own screen, where the phone can be paired again:
 * with the Mac gone for good, nothing else on the page does.
 */
export function LinkLine({ line: { says, last } }: { line: Line }) {
    const link = useStore((state) => state.link);
    const retryLink = useStore((state) => state.retryLink);
    const showOwnScreen = useOwnScreen();
    const now = new Date();
    return (
        <div className="phone-link" data-says={says}>
            {/* There from the start, so that a screen reader tells what comes into it. */}
            <div className="phone-link-said" role="status">
                {last !== null && (
                    <>
                        <p className="phone-link-room" aria-hidden="true">
                            {awaySaid({ ...last, kind: "silent" }, now)}
                        </p>
                        <p className="phone-link-away">{awaySaid(last, now)}</p>
                    </>
                )}
                {/* Not while it is being looked at once more. */}
                {says === "back" && link.up && (
                    <p className="phone-link-back">The Mac answers again.</p>
                )}
            </div>
            {last !== null && (
                <div className="phone-link-ways">
                    <TryAgain trying={!link.up && link.trying} onTry={retryLink} />
                    {showOwnScreen !== null && (
                        <button
                            type="button"
                            className="button phone-link-app"
                            onClick={showOwnScreen}
                        >
                            Phone app
                        </button>
                    )}
                </div>
            )}
        </div>
    );
}
