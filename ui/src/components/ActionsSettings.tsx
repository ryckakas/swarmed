import { type FormEvent, useEffect, useState } from "react";
import {
    ACTION_ICONS,
    type ActionDraft,
    type ActionKind,
    actionLabel,
    actionOf,
    draftOf,
    NEW_ACTION,
    pickedIcon,
} from "../actionbar";
import { api } from "../api";
import type { Action } from "../api/types";
import { repositoriesOf } from "../chats";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, withArticle } from "../wording";
import { Picker } from "./Picker";
import { Row } from "./SettingsRow";

/** Where the actions on screen belong: every repository, or one, by its name. */
const EVERYWHERE = "";

/**
 * Buttons of the user's own, shown on a task: each sends a prompt to the agent or runs a command
 * in the task's worktree, typed into the session's terminal or out of sight in the background.
 * Kept for every repository or for one.
 */
export function ActionsSettings() {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const report = useStore((state) => state.report);
    const noteChanged = useStore((state) => state.noteActionsChanged);
    const [scope, setScope] = useState(EVERYWHERE);
    const [actions, setActions] = useState<Action[]>([]);
    const [draft, setDraft] = useState<ActionDraft | null>(null);
    const project = scope === EVERYWHERE ? null : scope;

    useEffect(() => {
        let current = true;
        api.actions(project)
            .then((offered) => current && setActions(offered))
            .catch(useStore.getState().report);
        return () => {
            current = false;
        };
    }, [project]);

    const took = (offered: Action[]) => {
        setActions(offered);
        setDraft(null);
        noteChanged();
    };
    const save = async (saved: ActionDraft) => {
        try {
            let now = await api.actionSave(project, actionOf(saved, project !== null));
            // Saved under a new name, the old one goes: it was renamed, not copied.
            if (saved.editing !== null && saved.editing !== saved.name.trim()) {
                now = await api.actionRemove(project, saved.editing);
            }
            took(now);
        } catch (error) {
            report(error);
        }
    };
    const move = (name: string, by: -1 | 1) =>
        api
            .actionMove(project, name, by)
            .then((offered) => {
                setActions(offered);
                noteChanged();
            })
            .catch(report);
    const remove = (name: string) => api.actionRemove(project, name).then(took).catch(report);
    // A repository's page lists its own; the general ones are changed on the general page.
    const own = actions.filter((action) => action.of_project === (project !== null));

    return (
        <section className="settings-group" aria-label={words.actions}>
            <h3>{words.actions}</h3>
            <p className="settings-hint">
                Buttons of your own, shown on every task in the order they stand here, those for
                every repository first. Each sends a prompt to the agent of the session on screen,
                or runs a command in the task's worktree: typed into that session's terminal, or out
                of sight in the background, where the {words.terms.task}&apos;s {words.background}{" "}
                list shows what it printed and stops it. They are kept as plain text in{" "}
                <code>actions.toml</code> in Swarmed&apos;s data folder, and a repository&apos;s own
                in <code>projects/NAME.actions.toml</code>, so you can also write them by hand, or
                ask an agent in any session to add one: it has a tool for that.
            </p>
            <div className="settings-row">
                <p className="settings-label">Shown in</p>
                <Picker
                    label="Where the actions are shown"
                    value={scope}
                    onChange={(chosen) => {
                        setScope(chosen);
                        setDraft(null);
                    }}
                    options={[
                        [EVERYWHERE, `Every ${words.terms.repository}`],
                        ...repositoriesOf(projects).map((one): [string, string] => [
                            one.name,
                            one.name,
                        ]),
                    ]}
                />
            </div>
            {own.map((action, at) => (
                <div key={action.name} className="settings-row">
                    <div>
                        <p className="settings-label">{actionLabel(action)}</p>
                        {action.command === "" ? (
                            <p className="settings-hint template-preview">{action.prompt}</p>
                        ) : (
                            <>
                                {action.background && (
                                    <p className="settings-hint">Runs in the background</p>
                                )}
                                <p className="settings-hint template-preview mono">
                                    $ {action.command}
                                </p>
                            </>
                        )}
                    </div>
                    <span className="action-row-buttons">
                        <span className="status-piece-moves">
                            <button
                                type="button"
                                className="status-piece-move"
                                aria-label={`Move ${action.name} earlier`}
                                title="Earlier"
                                disabled={at === 0}
                                onClick={() => void move(action.name, -1)}
                            >
                                ↑
                            </button>
                            <button
                                type="button"
                                className="status-piece-move"
                                aria-label={`Move ${action.name} later`}
                                title="Later"
                                disabled={at === own.length - 1}
                                onClick={() => void move(action.name, 1)}
                            >
                                ↓
                            </button>
                        </span>
                        <button
                            type="button"
                            className="button"
                            onClick={() => setDraft(draftOf(action))}
                        >
                            Edit
                        </button>
                    </span>
                </div>
            ))}
            {draft ? (
                <ActionForm
                    draft={draft}
                    onChange={setDraft}
                    onSave={() => void save(draft)}
                    onRemove={
                        draft.editing === null ? null : () => void remove(draft.editing ?? "")
                    }
                    onCancel={() => setDraft(null)}
                />
            ) : (
                <button type="button" className="button" onClick={() => setDraft(NEW_ACTION)}>
                    {words.addAction}
                </button>
            )}
        </section>
    );
}

interface FormProps {
    draft: ActionDraft;
    onChange(draft: ActionDraft): void;
    onSave(): void;
    /** `null` for an action that is not saved yet. */
    onRemove: (() => void) | null;
    onCancel(): void;
}

function ActionForm({ draft, onChange, onSave, onRemove, onCancel }: FormProps) {
    const words = useWords();
    const submit = (event: FormEvent) => {
        event.preventDefault();
        onSave();
    };
    const isPrompt = draft.kind === "prompt";
    return (
        <form className="environment-form" onSubmit={submit}>
            <label>
                <span className="settings-label">Name</span>
                <span className="settings-hint">What the button says.</span>
                <input
                    className="key-input"
                    aria-label="Name of the action"
                    placeholder="Run the tests"
                    maxLength={40}
                    required
                    value={draft.name}
                    onChange={(event) => onChange({ ...draft, name: event.target.value })}
                />
            </label>
            <div>
                <p className="settings-label">Icon</p>
                <p className="settings-hint">
                    Pick one, or type any emoji or a letter of your own. It can be left empty.
                </p>
                <fieldset className="icon-choices" aria-label="Icons to pick from">
                    {ACTION_ICONS.map(([icon, meaning]) => (
                        <button
                            key={icon}
                            type="button"
                            className="icon-choice"
                            title={meaning}
                            aria-label={meaning}
                            aria-pressed={draft.icon.trim() === icon}
                            onClick={() =>
                                onChange({ ...draft, icon: pickedIcon(draft.icon, icon) })
                            }
                        >
                            {icon}
                        </button>
                    ))}
                </fieldset>
                <input
                    className="key-input action-icon-input"
                    aria-label="Icon of the action"
                    placeholder="🧪"
                    maxLength={8}
                    value={draft.icon}
                    onChange={(event) => onChange({ ...draft, icon: event.target.value })}
                />
            </div>
            <div className="settings-row">
                <p className="settings-label">When pressed</p>
                <Picker
                    label="What the action does"
                    value={draft.kind}
                    onChange={(kind) => onChange({ ...draft, kind: kind as ActionKind })}
                    options={[
                        [
                            "prompt",
                            `Send ${withArticle(words.terms.prompt)} to the ${words.terms.agent}`,
                        ],
                        ["command", "Run a command"],
                    ]}
                />
            </div>
            {!isPrompt && (
                <Row
                    label="Run in the background"
                    hint={`Started out of sight, without the terminal. It gets no input. What it prints is yours alone, under the ${words.terms.task}'s ${words.background}.`}
                >
                    <input
                        type="checkbox"
                        aria-label="Run the command in the background"
                        checked={draft.background}
                        onChange={(event) =>
                            onChange({ ...draft, background: event.target.checked })
                        }
                    />
                </Row>
            )}
            <label>
                <span className="settings-label">
                    {isPrompt ? capitalized(words.terms.prompt) : "Command"}
                </span>
                <textarea
                    className={isPrompt ? "key-input" : "key-input mono"}
                    aria-label={isPrompt ? `The ${words.terms.prompt}` : "The command"}
                    placeholder={
                        isPrompt
                            ? "Run the end-to-end tests and mark this session green if they pass."
                            : "nix develop"
                    }
                    rows={isPrompt ? 6 : 3}
                    spellCheck={isPrompt}
                    required
                    value={draft.text}
                    onChange={(event) => onChange({ ...draft, text: event.target.value })}
                />
            </label>
            <div className="form-actions">
                {onRemove && (
                    <button type="button" className="button environment-remove" onClick={onRemove}>
                        Remove
                    </button>
                )}
                <button type="button" className="button" onClick={onCancel}>
                    Cancel
                </button>
                <button type="submit" className="button button-primary">
                    Save action
                </button>
            </div>
        </form>
    );
}
