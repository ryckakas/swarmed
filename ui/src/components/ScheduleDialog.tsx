import { useId, useState } from "react";
import { api } from "../api";
import type { Project, SessionSetup, Supervision, Weekday } from "../api/types";
import { expandTokens, forgetTokens } from "../pastes";
import {
    type Choice,
    DAY_NAMES,
    formOf,
    formProblem,
    keptChoice,
    newForm,
    placeFor,
    placesFor,
    repositoryChoices,
    type ScheduleAsk,
    type ScheduleForm,
    scheduleOf,
    sessionChoices,
    taskChoices,
    WEEKDAYS,
    type When,
    type Where,
    withDay,
    withWhen,
} from "../schedules";
import { fieldTime } from "../snooze";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, type Words } from "../wording";
import { Dialog } from "./Dialog";
import { ModePicker } from "./ModePicker";
import { AgentPickers, setupFor } from "./NewTask";
import { CLAUDE, useAgents } from "./options";
import { Picker } from "./Picker";

/** The form's id, so that Save, below what scrolls, can submit it. */
const FORM_ID = "schedule-form";

/**
 * Adds a schedule or changes one: its prompt, when it runs and where it goes. Opened from the
 * list (`SchedulesDialog`), and by Send later in a session's message box, holding the box's
 * words for a one-off into that session; the box is emptied once it is saved.
 */
export function ScheduleDialog() {
    const ask = useStore((state) => state.scheduling);
    if (ask === null) {
        return null;
    }
    // Asked for another, it starts again: nothing typed for the last carries over.
    const key = ask.editing === null ? `new-${ask.fromBox?.sessionId ?? ""}` : ask.editing.id;
    return <ScheduleEditor key={key} ask={ask} />;
}

/** The form the editor opens on: the schedule asked about, or a new one going to `selected`. */
function startForm(
    ask: ScheduleAsk,
    projects: Project[],
    selected: number | null,
    supervision: Supervision,
): ScheduleForm {
    const start = { agent: null, model: null, supervision, effort: null };
    const place = placeFor(projects, ask.fromBox?.sessionId ?? selected);
    const prompt = ask.fromBox ? expandTokens(ask.fromBox.text.trim()) : "";
    const blank = newForm(new Date(), place, start, prompt);
    return ask.editing === null ? blank : formOf(ask.editing, blank);
}

/** What the editor is called, by what it was opened for. */
function titleOf(ask: ScheduleAsk): string {
    if (ask.editing !== null) {
        return "Edit schedule";
    }
    return ask.fromBox === null ? "Add schedule" : "Send later";
}

function ScheduleEditor({ ask }: { ask: ScheduleAsk }) {
    const words = useWords();
    const askToSchedule = useStore((state) => state.askToSchedule);
    const [form, setForm] = useState(() => {
        const { projects, selectedSessionId, settings } = useStore.getState();
        const supervision = settings?.default_supervision ?? "auto";
        return startForm(ask, projects, selectedSessionId, supervision);
    });
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const blocked = formProblem(form, Date.now(), words);
    const close = () => askToSchedule(null);
    const save = async () => {
        if (blocked !== null) {
            setProblem(blocked);
            return;
        }
        setBusy(true);
        try {
            const made = scheduleOf(form);
            const { editing, fromBox } = ask;
            const answer =
                editing === null ? api.scheduleAdd(made) : api.scheduleEdit(editing.id, made);
            await useStore.getState().readSchedules(api, answer);
            if (fromBox !== null) {
                emptyBox(fromBox);
            }
            close();
        } catch (error) {
            setProblem(String(error));
            setBusy(false);
        }
    };
    return (
        <Dialog
            title={titleOf(ask)}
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
                    Save schedule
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
                <PromptField form={form} onChange={setForm} startsHere={ask.fromBox === null} />
                <WhenField form={form} onChange={setForm} startsHere={ask.fromBox !== null} />
                <WhereField form={form} onChange={setForm} ask={ask} />
            </form>
            {blocked !== null && <p className="schedule-blocked">{blocked}</p>}
            <p className="schedule-note">
                It runs while Swarmed runs. Into a busy {words.session} it waits its turn; a run due
                while the previous one is still busy is skipped and counted as missed, and a one-off
                more than a day late is missed, not sent.
            </p>
        </Dialog>
    );
}

/** Empties the message box a schedule's prompt was taken from, once it is saved. */
function emptyBox(fromBox: { sessionId: number; text: string }) {
    const { editDraft, noteRecall } = useStore.getState();
    // Its files and images stay: a schedule sends words alone.
    editDraft(fromBox.sessionId, { text: "" });
    noteRecall(fromBox.sessionId, null);
    forgetTokens(fromBox.text);
}

interface FieldProps {
    form: ScheduleForm;
    onChange(form: ScheduleForm): void;
    /** Whether the keyboard starts in this field as the dialog opens. */
    startsHere: boolean;
}

/** The prompt, which one of the user's own prompts can fill in. */
function PromptField({ form, onChange, startsHere }: FieldProps) {
    const words = useWords();
    const templates = useStore((state) => state.templates);
    const id = useId();
    const fill = (name: string) => {
        const chosen = templates.find((template) => template.name === name);
        if (chosen) {
            onChange({ ...form, prompt: chosen.text });
        }
    };
    return (
        <div className="schedule-field">
            <div className="schedule-field-head">
                <label htmlFor={id} className="settings-label">
                    {capitalized(words.terms.prompt)}
                </label>
                {templates.length > 0 && (
                    <Picker
                        label={`Fill in one of your ${words.terms.prompts}`}
                        value=""
                        onChange={fill}
                        options={[
                            ["", `Your ${words.terms.prompts}…`],
                            ...templates.map((template): Choice => [template.name, template.name]),
                        ]}
                    />
                )}
            </div>
            <textarea
                id={id}
                className="key-input"
                rows={5}
                placeholder="Run the flaky tests three times and tell me which ones failed."
                data-dialog-start={startsHere ? "" : undefined}
                value={form.prompt}
                onChange={(event) => onChange({ ...form, prompt: event.target.value })}
            />
            <span className="settings-hint">
                Sent as you would send it: it can call a {words.terms.skill} with /name.
            </span>
        </div>
    );
}

/** How each kind of rule is offered. */
const WHEN_CHOICES: Choice[] = [
    ["once", "Once, at a date and time"],
    ["every", "Every few hours"],
    ["daily", "Daily, at a time"],
    ["weekdays", "On chosen weekdays, at a time"],
];

/** When it runs: once at a time, every N hours from a first one, daily or on weekdays at a time. */
function WhenField({ form, onChange, startsHere }: FieldProps) {
    const set = (change: Partial<ScheduleForm>) => onChange({ ...form, ...change });
    const soonest = fieldTime(Date.now() / 1000);
    const at = (label: string) => (
        <input
            className="key-input schedule-at"
            type="datetime-local"
            aria-label={label}
            data-dialog-start={startsHere ? "" : undefined}
            min={form.when === "once" ? soonest : undefined}
            value={form.at}
            onChange={(event) => set({ at: event.target.value })}
        />
    );
    return (
        <div className="schedule-field">
            <span className="settings-label">When</span>
            <div className="schedule-line">
                <Picker
                    label="When it runs"
                    value={form.when}
                    onChange={(when) => onChange(withWhen(form, when as When))}
                    options={WHEN_CHOICES}
                />
                {form.when === "once" && at("Date and time to send it at")}
                {form.when === "every" && (
                    <>
                        <input
                            className="key-input schedule-hours"
                            type="number"
                            inputMode="numeric"
                            min={1}
                            max={168}
                            step={1}
                            aria-label="Every how many hours"
                            value={form.hours}
                            onChange={(event) => set({ hours: event.target.value })}
                        />
                        <span className="schedule-words">hours, first at</span>
                        {at("When it runs first")}
                    </>
                )}
                {(form.when === "daily" || form.when === "weekdays") && (
                    <input
                        className="key-input schedule-time"
                        type="time"
                        aria-label="Time of day"
                        value={form.time}
                        onChange={(event) => set({ time: event.target.value })}
                    />
                )}
            </div>
            {form.when === "weekdays" && (
                <Days chosen={form.days} onToggle={(day) => onChange(withDay(form, day))} />
            )}
        </div>
    );
}

/** The days of a schedule on weekdays, each a toggle. */
function Days({ chosen, onToggle }: { chosen: Weekday[]; onToggle(day: Weekday): void }) {
    return (
        <fieldset className="schedule-days" aria-label="Days it runs on">
            {WEEKDAYS.map((day) => (
                <button
                    key={day}
                    type="button"
                    className="schedule-day"
                    aria-pressed={chosen.includes(day)}
                    onClick={() => onToggle(day)}
                >
                    {DAY_NAMES[day]}
                </button>
            ))}
        </fieldset>
    );
}

/** How each place a schedule goes is offered: a new task only for a one-off. */
function whereLabel(where: Where, words: Words): string {
    const { task, repository } = words.terms;
    switch (where) {
        case "session":
            return `Into a ${words.session}`;
        case "new_session":
            return `Into a new ${words.session} of a ${task}, each run`;
        case "new_task":
            return `Into a new ${task} of a ${repository}`;
    }
}

/** `choices`, led by a choice of nothing while `value` is none of them. */
function choosing(choices: Choice[], value: string, nothing: string): Choice[] {
    return choices.some(([one]) => one === value) ? choices : [["", nothing], ...choices];
}

/** Where it goes: a session, a new session of a task, or, for a one-off, a new task. */
function WhereField({
    form,
    onChange,
    ask,
}: Omit<FieldProps, "startsHere"> & { ask: ScheduleAsk }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const set = (change: Partial<ScheduleForm>) => onChange({ ...form, ...change });
    const kept = keptChoice(ask.editing, form.where);
    const idOf = (value: string) => (value === "" ? null : Number(value));
    return (
        <div className="schedule-field">
            <span className="settings-label">Where</span>
            <div className="schedule-line">
                <Picker
                    label="Where it goes"
                    value={form.where}
                    onChange={(where) => set({ where: where as Where })}
                    options={placesFor(form.when).map((one) => [one, whereLabel(one, words)])}
                />
                {form.where === "session" && (
                    <Picker
                        label={capitalized(words.session)}
                        value={String(form.sessionId ?? "")}
                        onChange={(value) => set({ sessionId: idOf(value) })}
                        options={choosing(
                            sessionChoices(projects, words.untitled, kept),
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
                            taskChoices(projects, kept),
                            String(form.taskId ?? ""),
                            `Choose a ${words.terms.task}`,
                        )}
                    />
                )}
                {form.where === "new_task" && (
                    <Picker
                        label={capitalized(words.terms.repository)}
                        value={String(form.projectId ?? "")}
                        onChange={(value) => set({ projectId: idOf(value) })}
                        options={choosing(
                            repositoryChoices(projects, kept),
                            String(form.projectId ?? ""),
                            `Choose a ${words.terms.repository}`,
                        )}
                    />
                )}
            </div>
            {form.where !== "session" && (
                <StartPickers start={form.start} onStart={(start) => set({ start })} />
            )}
            {form.where === "new_task" && (
                <span className="settings-hint">
                    Named as a new {words.terms.task} is, and set up in the {words.terms.repository}
                    's default environment.
                </span>
            )}
        </div>
    );
}

/**
 * How a new session a schedule or a watch starts runs: its supervision, agent, model, effort and
 * fast mode.
 */
export function StartPickers({
    start,
    onStart,
}: {
    start: SessionSetup;
    onStart(start: SessionSetup): void;
}) {
    const agents = useAgents();
    const agentId = start.agent ?? CLAUDE;
    const model = start.model ?? "";
    const fast = start.fast ?? false;
    const with_ = (change: {
        agentId?: string;
        model?: string;
        supervision?: Supervision;
        effort?: typeof start.effort;
        fast?: boolean;
    }) => {
        const setup = setupFor(
            change.agentId ?? agentId,
            change.model ?? model,
            change.supervision ?? start.supervision,
            change.effort === undefined ? start.effort : change.effort,
            change.fast ?? fast,
        );
        onStart({ ...setup, role: start.role ?? null });
    };
    return (
        <div className="schedule-line schedule-start">
            <ModePicker
                value={start.supervision}
                agentId={agentId}
                onChange={(supervision) => with_({ supervision })}
            />
            <AgentPickers
                agents={agents}
                agentId={agentId}
                model={model}
                onAgent={(value) => with_({ agentId: value, model: "" })}
                onModel={(value) => with_({ model: value })}
                effort={start.effort}
                onEffort={(effort) => with_({ effort })}
                fast={fast}
                onFast={(value) => with_({ fast: value })}
            />
        </div>
    );
}
