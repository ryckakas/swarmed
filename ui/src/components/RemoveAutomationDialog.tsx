import { useEffect, useState } from "react";
import { api } from "../api";
import { useStore } from "../store";
import { Dialog } from "./Dialog";

/** The automation selected for removal in the schedules and watches list. */
export interface Removal {
    kind: "schedule" | "watch";
    id: number;
    prompt: string;
    where: string;
}

interface Props {
    target: Removal;
    onClose(): void;
}

function matchesRemoval(state: ReturnType<typeof useStore.getState>, target: Removal) {
    const items = target.kind === "schedule" ? state.schedules : state.watches;
    const found = items?.find((item) => item.id === target.id);
    return found?.prompt === target.prompt && found.where === target.where;
}

/** Confirms the selected schedule or watch and keeps a failed removal open for retry. */
export function RemoveAutomationDialog({ target, onClose }: Props) {
    const { kind, id, prompt, where } = target;
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const current = useStore((state) => matchesRemoval(state, target));
    const unanswered = !busy && problem === null;
    // Withdraw a stale question, but keep the outcome visible once a removal has begun.
    useEffect(() => {
        if (!current && unanswered) {
            onClose();
        }
    }, [current, unanswered, onClose]);
    const remove = async () => {
        if (busy || !matchesRemoval(useStore.getState(), target)) {
            return;
        }
        setBusy(true);
        setProblem(null);
        try {
            const { readSchedules, readWatches } = useStore.getState();
            if (kind === "schedule") {
                await readSchedules(api, api.scheduleRemove(id));
            } else {
                await readWatches(api, api.watchRemove(id));
            }
            onClose();
        } catch (error) {
            setProblem(String(error));
            setBusy(false);
        }
    };
    return (
        <Dialog
            title={`Remove this ${kind}?`}
            size="small"
            closeOnBackdrop
            onClose={onClose}
            dismiss="Cancel"
            busy={busy}
            keepOpenWhileBusy
            problem={problem}
            actions={
                <button
                    type="button"
                    className="button button-danger"
                    disabled={!current}
                    onClick={() => void remove()}
                >
                    {busy ? "Removing…" : `Remove ${kind}`}
                </button>
            }
        >
            <dl className="facts">
                <dt>Prompt</dt>
                <dd>{prompt}</dd>
                <dt>Destination</dt>
                <dd>{where}</dd>
            </dl>
            <p>
                {kind === "schedule"
                    ? "Removing this schedule stops its future scheduled runs."
                    : "Removing this watch stops it from starting runs for new GitHub events."}
            </p>
        </Dialog>
    );
}
