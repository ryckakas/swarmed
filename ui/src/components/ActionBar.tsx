import { useEffect } from "react";
import { actionLabel, actionTooltip, isStarting, splitActions } from "../actionbar";
import { pressAction } from "../actions";
import { api } from "../api";
import type { Action, Project } from "../api/types";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { FoldBody, FoldButton, usePanelFolded } from "./PanelFold";
import { Picker } from "./Picker";

/** No actions: one list, so that a repository with none read yet draws the same each time. */
const NONE: Action[] = [];

/**
 * The user's own buttons for the session on screen: those kept for every repository and those
 * of this one. However many there are, the first few are buttons, on as many lines as they
 * need, and the rest are in a menu. Nothing at all while the user has made none. A background
 * action waits, its button and its line in the menu disabled, while its run is being started, a
 * few seconds at most (`actionsStarting`); the message box stays as it is. They fold away under
 * their name, for every task of the repository at once.
 */
export function ActionBar({ project: { id, name: project } }: { project: Project }) {
    const words = useWords();
    const sessionId = useStore((state) => state.selectedSessionId);
    const changed = useStore((state) => state.actionsChanged);
    const starting = useStore((state) => state.actionsStarting);
    // Kept in the store, where the palette finds them too as it opens.
    const actions = useStore((state) => state.actionsOf[project]) ?? NONE;
    const folded = usePanelFolded("actions", id);

    // biome-ignore lint/correctness/useExhaustiveDependencies: read again when the actions were changed
    useEffect(() => {
        void useStore.getState().readActions(api, project);
    }, [project, changed]);

    if (actions.length === 0) {
        return null;
    }
    const waits = (action: Action) => isStarting(starting, sessionId, action.name);
    const run = (action: Action) => {
        if (sessionId !== null) {
            pressAction(sessionId, action);
        }
    };
    const [shown, rest] = splitActions(actions);
    return (
        <fieldset className="panel-actions action-bar" aria-label={words.actions}>
            <FoldButton part="actions" id={id} what={words.actions.toLowerCase()}>
                {words.actions}
            </FoldButton>
            <FoldBody folded={folded}>
                {shown.map((action) => (
                    <button
                        key={`${action.of_project}-${action.name}`}
                        type="button"
                        className="button action-button"
                        title={actionTooltip(action, words)}
                        disabled={sessionId === null || waits(action)}
                        aria-busy={waits(action)}
                        onClick={() => run(action)}
                    >
                        {action.icon !== "" && <span aria-hidden="true">{action.icon}</span>}
                        {action.name}
                    </button>
                ))}
                {rest.length > 0 && (
                    <Picker
                        label={words.moreActions}
                        value=""
                        disabledOptions={rest.filter(waits).map((action) => action.name)}
                        onChange={(name) => {
                            const chosen = rest.find((action) => action.name === name);
                            if (chosen) {
                                run(chosen);
                            }
                        }}
                        options={[
                            ["", words.moreActions],
                            ...rest.map((action): [string, string] => [
                                action.name,
                                actionLabel(action),
                            ]),
                        ]}
                    />
                )}
            </FoldBody>
        </fieldset>
    );
}
