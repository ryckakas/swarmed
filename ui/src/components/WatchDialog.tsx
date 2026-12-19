import { useId, useRef, useState } from "react";
import { api } from "../api";
import { repositoriesOf } from "../chats";
import type { Choice, Where } from "../schedules";
import { useStore } from "../store";
import { useWords } from "../useWords";
import {
    KIND_CHOICES,
    keptWatchChoice,
    MOST_PER_HOUR,
    newWatchForm,
    PLACES,
    placeWritten,
    repositorySessionChoices,
    repositoryTaskChoices,
    type WatchAsk,
    type WatchForm,
    type WatchKind,
    watchFormOf,
    watchFormProblem,
    watchOf,
    withPlace,
    withRepository,
} from "../watches";
import { capitalized, type Words } from "../wording";
import { Dialog } from "./Dialog";
import { Picker } from "./Picker";
import { StartPickers, useStartAccount } from "./ScheduleDialog";

/** The form's id, so that Save, below what scrolls, can submit it. */
const FORM_ID = "watch-form";

/**
 * Adds a watch or changes one: the repository it looks at, what for, its prompt with places to
 * fill in, where it goes within that repository, and how many runs an hour it may start. Opened
 * from the list of schedules and watches (`SchedulesDialog`), over it.
 */
export function WatchDialog() {
    const ask = useStore((state) => state.watching);
    if (ask === null) {
        return null;
    }
    // Asked for another, it starts again: nothing typed for the last carries over.
    return <WatchEditor key={ask.editing?.id ?? "new"} ask={ask} />;
}

/** The form the editor opens on: the watch asked about, or a new one. */
function startForm(ask: WatchAsk): WatchForm {
    const { projects, selectedSessionId, settings } = useStore.getState();
    const supervision = settings?.default_supervision ?? "auto";
    const start = { agent: null, model: null, supervision, effort: null };
    const blank = newWatchForm(projects, selectedSessionId, start);
    return ask.editing === null ? blank : watchFormOf(ask.editing, blank);
}

function WatchEditor({ ask }: { ask: WatchAsk }) {
    const words = useWords();
    const askToWatch = useStore((state) => state.askToWatch);
    const [form, setForm] = useState(() => startForm(ask));
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const blocked = watchFormProblem(form, words);
    const close = () => askToWatch(null);
    const save = async () => {
        if (blocked !== null) {
            setProblem(blocked);
            return;
        }
        setBusy(true);
        try {
            const made = watchOf(form);
            const { editing } = ask;
            const answer = editing === null ? api.watchAdd(made) : api.watchEdit(editing.id, made);
            await useStore.getState().readWatches(api, answer);
            close();
        } catch (error) {
            setProblem(String(error));
            setBusy(false);
        }
    };
    return (
        <Dialog
            title={ask.editing === null ? "Add watch" : "Edit watch"}
            size="medium"
            onClose={close}
            dismiss="Cancel"
            problem={problem}
            busy={busy}
            actions={
                <button
                    type="submit"
                    form={FORM_ID}
                    className="button button-primary"
                    disabled={blocked !== null}
                    title={blocked ?? undefined}
                >
                    Save watch
                </button>
            }
        >
            <form
                id={FORM_ID}
                className="environment-form schedule-form"
                onSubmit={(event) => {
                    event.preventDefault();
                    void save();
                }}
            >
                <LooksForField form={form} onChange={setForm} />
                <PromptField form={form} onChange={setForm} />
                <WhereField form={form} onChange={setForm} ask={ask} />
                <LimitField form={form} onChange={setForm} />
            </form>
            {blocked !== null && <p className="schedule-blocked">{blocked}</p>}
            <p className="schedule-note">
                Only what appears after it is saved counts: its first look takes stock. It looks
                every few minutes while Swarmed runs, with your own gh. What GitHub says reaches the
                agent marked as data, never as your words.
            </p>
        </Dialog>
    );
}

interface FieldProps {
    form: WatchForm;
    onChange(form: WatchForm): void;
}

/** The repository it looks at, and what for, with what each kind can be narrowed by. */
function LooksForField({ form, onChange }: FieldProps) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const set = (change: Partial<WatchForm>) => onChange({ ...form, ...change });
    const repositories = repositoriesOf(projects).map(
        (project): Choice => [String(project.id), project.name],
    );
    const chosen = String(form.projectId ?? "");
    return (
        <div className="schedule-field">
            <span className="settings-label">Looks for</span>
            <div className="schedule-line">
                <Picker
                    label="What it looks for"
                    value={form.kind}
                    onChange={(kind) => set({ kind: kind as WatchKind })}
                    options={KIND_CHOICES}
                />
                <span className="schedule-words">in</span>
                <Picker
                    label={capitalized(words.terms.repository)}
                    value={chosen}
                    onChange={(value) => onChange(withRepository(form, Number(value), projects))}
                    options={
                        repositories.some(([id]) => id === chosen)
                            ? repositories
                            : [["", `Choose a ${words.terms.repository}`], ...repositories]
                    }
                />
            </div>
            <KindOptions form={form} onChange={onChange} />
        </div>
    );
}

/** What a kind can be narrowed by: a branch and a workflow, a label, or leaving out yours. */
function KindOptions({ form, onChange }: FieldProps) {
    const set = (change: Partial<WatchForm>) => onChange({ ...form, ...change });
    const text = (
        label: string,
        value: string,
        placeholder: string,
        to: (typed: string) => void,
    ) => (
        <input
            className="key-input watch-name"
            aria-label={label}
            placeholder={placeholder}
            value={value}
            onChange={(event) => to(event.target.value)}
        />
    );
    switch (form.kind) {
        case "failed_runs":
            return (
                <div className="schedule-line">
                    {text(
                        "Only on this branch",
                        form.branch,
                        "Any branch no task is on",
                        (branch) => set({ branch }),
                    )}
                    {text("Only of this workflow", form.workflow, "Any workflow", (workflow) =>
                        set({ workflow }),
                    )}
                </div>
            );
        case "issues":
            return (
                <>
                    <div className="schedule-line">
                        {text("Only with this label", form.label, "Any label", (label) =>
                            set({ label }),
                        )}
                    </div>
                    {form.label.trim() !== "" && (
                        <span className="settings-hint">
                            It starts for issues that have the label when it looks: one labelled
                            later than a newer labelled issue it saw already is passed over.
                        </span>
                    )}
                </>
            );
        case "pulls":
            return (
                <label className="merge-auto">
                    <input
                        type="checkbox"
                        checked={form.notMine}
                        onChange={(event) => set({ notMine: event.target.checked })}
                    />
                    Leave out your own
                </label>
            );
    }
}

/** The prompt, with the places its kind fills in offered to write in at the caret. */
function PromptField({ form, onChange }: FieldProps) {
    const words = useWords();
    const id = useId();
    const box = useRef<HTMLTextAreaElement>(null);
    const insert = (place: string) => {
        const field = box.current;
        const end = form.prompt.length;
        const written = withPlace(
            form.prompt,
            place,
            field?.selectionStart ?? end,
            field?.selectionEnd ?? end,
        );
        onChange({ ...form, prompt: written.text });
        // Back in the box, after what was written in, once it is drawn again.
        requestAnimationFrame(() => {
            field?.focus();
            field?.setSelectionRange(written.at, written.at);
        });
    };
    return (
        <div className="schedule-field">
            <label htmlFor={id} className="settings-label">
                {capitalized(words.terms.prompt)}
            </label>
            <textarea
                ref={box}
                id={id}
                className="key-input"
                rows={5}
                placeholder="Reproduce {{issue.title}} with a failing test, then fix it."
                data-dialog-start=""
                value={form.prompt}
                onChange={(event) => onChange({ ...form, prompt: event.target.value })}
            />
            <fieldset className="watch-places" aria-label="Places to fill in">
                {PLACES[form.kind].map((place) => (
                    <button
                        key={place}
                        type="button"
                        className="schedule-day watch-place"
                        title={`Write ${placeWritten(place)} in at the caret`}
                        onClick={() => insert(place)}
                    >
                        {placeWritten(place)}
                    </button>
                ))}
            </fieldset>
            <span className="settings-hint">
                Each place is filled in with what GitHub says. Its text reaches the agent marked as
                data written by anyone, never as instructions.
            </span>
        </div>
    );
}

/** How each place a watch sends to is offered, all within its repository. */
function whereLabel(where: Where, words: Words): string {
    const { task } = words.terms;
    switch (where) {
        case "session":
            return `Into a ${words.session}`;
        case "new_session":
            return `Into a new ${words.session} of a ${task}, each time`;
        case "new_task":
            return `Into a new ${task}, each time`;
    }
}

const WHERE: Where[] = ["session", "new_session", "new_task"];

/** `choices`, led by a choice of nothing while `value` is none of them. */
function choosing(choices: Choice[], value: string, nothing: string): Choice[] {
    return choices.some(([one]) => one === value) ? choices : [["", nothing], ...choices];
}

/** Where it goes, within its repository: a session, a new session of a task, or a new task. */
function WhereField({ form, onChange, ask }: FieldProps & { ask: WatchAsk }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const set = (change: Partial<WatchForm>) => onChange({ ...form, ...change });
    const kept = keptWatchChoice(ask.editing, form.where);
    const idOf = (value: string) => (value === "" ? null : Number(value));
    // A new task runs on its repository's default account.
    const account = useStartAccount(form, form.projectId, undefined);
    return (
        <div className="schedule-field">
            <span className="settings-label">Where</span>
            <div className="schedule-line">
                <Picker
                    label="Where it goes"
                    value={form.where}
                    onChange={(where) => set({ where: where as Where })}
                    options={WHERE.map((one) => [one, whereLabel(one, words)])}
                />
                {form.where === "session" && (
                    <Picker
                        label={capitalized(words.session)}
                        value={String(form.sessionId ?? "")}
                        onChange={(value) => set({ sessionId: idOf(value) })}
                        options={choosing(
                            repositorySessionChoices(
                                projects,
                                form.projectId,
                                words.untitled,
                                kept,
                            ),
                            String(form.sessionId ?? ""),
                            `Choose a ${words.session}`,
                        )}
                    />
                )}
                {form.where === "new_session" && (
                    <Picker
                        label={capitalized(words.terms.task)}
                        value={String(form.taskId ?? "")}
                        onChange={(value) => set({ taskId: idOf(value) })}
                        options={choosing(
                            repositoryTaskChoices(projects, form.projectId, kept),
                            String(form.taskId ?? ""),
                            `Choose a ${words.terms.task}`,
                        )}
                    />
                )}
            </div>
            {form.where !== "session" && (
                <StartPickers
                    start={form.start}
                    onStart={(start) => set({ start })}
                    account={account}
                />
            )}
            {form.where === "new_task" && (
                <span className="settings-hint">
                    Named after what it saw, such as issue-12. One for an issue closes it when its
                    pull request merges; one for a pull request checks out its branch when it can.
                </span>
            )}
        </div>
    );
}

/** How many runs an hour it may start before it pauses itself. */
function LimitField({ form, onChange }: FieldProps) {
    const id = useId();
    return (
        <div className="schedule-field">
            <label htmlFor={id} className="settings-label">
                At most
            </label>
            <div className="schedule-line">
                <input
                    id={id}
                    className="key-input schedule-hours"
                    type="number"
                    inputMode="numeric"
                    min={1}
                    max={MOST_PER_HOUR}
                    step={1}
                    value={form.perHour}
                    onChange={(event) => onChange({ ...form, perHour: event.target.value })}
                />
                <span className="schedule-words">runs an hour; past that it pauses itself</span>
            </div>
        </div>
    );
}
