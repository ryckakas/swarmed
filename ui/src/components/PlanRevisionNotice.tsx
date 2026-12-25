import type { RefObject } from "react";
import { useStore } from "../store";

/** Says, over a session's message box, that what is written there goes to the plan that waits. */
export function PlanRevisionNotice({
    sessionId,
    input,
}: {
    sessionId: number;
    input: RefObject<HTMLTextAreaElement | null>;
}) {
    const revision = useStore((state) => state.planRevisions[sessionId]);
    const setPlanRevision = useStore((state) => state.setPlanRevision);
    if (revision === undefined) {
        return null;
    }
    // Cancel goes with its notice: the box takes the keyboard, or nothing would have it.
    const cancel = () => {
        setPlanRevision(sessionId, null);
        input.current?.focus();
    };
    return (
        <div className="composer-revision">
            <span>Send feedback to revise this plan. Plan mode stays on.</span>
            <button type="button" className="button" onClick={cancel}>
                Cancel
            </button>
        </div>
    );
}
