import { useId, useState } from "react";
import { accountNames, defaultFor } from "../accounts";
import { api } from "../api";
import type {
    AccountChoice,
    AgentInfo,
    Project,
    SessionSetup,
    Supervision,
    TaskSetup,
    Weekday,
} from "../api/types";
import { variantLabel } from "../broadcast";
import type { PastedImage } from "../images";
import { mentionsAsWords } from "../mentions";
import { chosenModel, modelsFor } from "../models";
import { expandTokens, forgetTokens } from "../pastes";
import {
    type Choice,
    DAY_NAMES,
    formOf,
    formProblem,
    keptChoice,
    keptWhole,
    type NewTaskAsk,
    newForm,
    newTaskLines,
    newTaskSaveLabel,
    newTaskSaveProblem,
    newTaskSchedules,
    nextFullHour,
    oneOffChoices,
    oneOffProblem,
    placeFor,
    placesFor,
    repositoryChoices,
    type ScheduleAsk,
    type ScheduleCalls,
    type ScheduleForm,
    type SetupLine,
    type StartPlace,
    type StartsNamed,
    saveAllOrNone,
    scheduleOf,
    sessionChoices,
    startAccount,
    taskChoices,
    taskSetupLines,
    WEEKDAYS,
    type When,
    type Where,
    withDay,
    withWhen,
} from "../schedules";
import { NO_DRAFT } from "../sending";
import { fieldTime, snoozeHours, timeOfField } from "../snooze";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, type Words } from "../wording";
import { useAccounts } from "./AccountPicker";
import { Dialog } from "./Dialog";
import { FileChips } from "./FileChips";
import { ModePicker } from "./ModePicker";
import { AgentPickers } from "./NewTask";
import { CLAUDE, SUPERVISION_LABELS, useAgents, useRoles } from "./options";
import { Picker } from "./Picker";
import { setupFor } from "./useNewTask";

/** The form's id, so that Save, below what scrolls, can submit it. */
const FORM_ID = "schedule-form";

/**
 * Adds a schedule or changes one: its prompt, when it runs and where it goes. Opened from the
 * list (`SchedulesDialog`), by Send later in a session's message box, holding the box's words
 * for a one-off into that session, and by Send later in New task, holding all New task holds
 * for a one-off into a new task (`SendLaterEditor`). The box is emptied once it is saved.
 */
export function ScheduleDialog() {
    const ask = useStore((state) => state.scheduling);
    if (ask === null) {
        return null;
    }
    // Asked for another, it starts again: nothing typed for the last carries over.
    if (ask.fromNewTask !== null) {
        const { project } = ask.fromNewTask;
        return <SendLaterEditor key={`new-task-${project}`} ask={ask.fromNewTask} />;
    }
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

/**
 * Send later in New task: the task New task would start now, to start once at a time to
 * choose, with everything it holds, shown as it is. Only the time is chosen here; Edit in New
 * task goes back to change the rest, saving nothing. Each agent chosen makes a schedule of its
 * own, at the same time, all or none (`saveAllOrNone`): New task's box is emptied only once
 * every one is saved, and kept as it is when one is refused.
 */
function SendLaterEditor({ ask }: { ask: NewTaskAsk }) {
    const words = useWords();
    const agents = useAgents();
    const roles = useRoles();
    const roleDefaults = useStore((state) => state.settings?.role_defaults);
    const askToSchedule = useStore((state) => state.askToSchedule);
    const [at, setAt] = useState(() => fieldTime(nextFullHour(new Date())));
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const blocked = oneOffProblem(at, Date.now());
    const close = () => askToSchedule(null);
    const save = async () => {
        const time = timeOfField(at);
        if (blocked !== null || time === null) {
            setProblem(blocked);
            return;
        }
        setBusy(true);
        const { readSchedules } = useStore.getState();
        try {
            await saveAllOrNone(newTaskSchedules(ask, time), SCHEDULE_CALLS, async (listed) => {
                await readSchedules(api, Promise.resolve(listed));
                emptyNewTask(ask);
                close();
            });
        } catch (error) {
            // Those it made are gone again: the list says so, and the box keeps everything.
            await readSchedules(api).catch(() => undefined);
            setProblem(newTaskSaveProblem(error));
            setBusy(false);
        }
    };
    return (
        <Dialog
            title="Send later"
            size="medium"
            onClose={close}
            dismiss="Cancel"
            problem={problem}
            busy={busy}
            aside={
                <button type="button" className="button" disabled={busy} onClick={close}>
                    Edit in New task
                </button>
            }
            actions={
                <button
                    type="submit"
                    form={FORM_ID}
                    className="button button-primary"
                    disabled={blocked !== null}
                    title={blocked ?? undefined}
                >
                    {newTaskSaveLabel(ask)}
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
                <div className="schedule-field">
                    <span className="settings-label">When</span>
                    <OneOffTimes at={at} onAt={setAt} startsHere={true} />
                    <label className="schedule-line schedule-words">
                        A time of your own
                        <input
                            className="key-input schedule-at"
                            type="datetime-local"
                            min={fieldTime(Date.now() / 1000)}
                            value={at}
                            onChange={(event) => setAt(event.target.value)}
                        />
                    </label>
                </div>
                <div className="schedule-field">
                    <span className="settings-label">{capitalized(words.terms.prompt)}</span>
                    <p className="schedule-kept-prompt">{mentionsAsWords(ask.prompt)}</p>
                </div>
                <div className="schedule-field">
                    <span className="settings-label">Starts with</span>
                    <KeptTask
                        lines={newTaskLines(ask, startsNamed(agents), roles, roleDefaults, words)}
                        files={ask.task.files}
                        images={ask.images}
                    />
                </div>
            </form>
            {blocked !== null && <p className="schedule-blocked">{blocked}</p>}
            <p className="schedule-note">
                It goes once, while Swarmed runs: a new {words.terms.task} for each{" "}
                {words.terms.agent}, set up as it would be now. One that cannot start then, such as
                when its {words.terms.pullRequest} cannot be read, is paused and you are told; more
                than a day late, it is missed, not sent.
            </p>
        </Dialog>
    );
}

/** How a session's agent and model, and its mode, are named: as an added agent and the menu are. */
function startsNamed(agents: AgentInfo[]): StartsNamed {
    return {
        agent: (start) =>
            variantLabel({ agent: start.agent ?? CLAUDE, model: start.model ?? "" }, agents),
        modes: SUPERVISION_LABELS,
    };
}

/** The calls Send later saves its schedules with, all or none (`saveAllOrNone`). */
const SCHEDULE_CALLS: ScheduleCalls = {
    list: () => api.schedules(),
    add: (schedule) => api.scheduleAdd(schedule),
    remove: (id) => api.scheduleRemove(id),
};

/** Empties New task's box a schedule was made from, once every one of its schedules is saved. */
function emptyNewTask(ask: NewTaskAsk) {
    const { editNewTaskDraft, linkIssue, linkPull } = useStore.getState();
    editNewTaskDraft(ask.project, NO_DRAFT);
    linkIssue(ask.project, null);
    linkPull(ask.project, null);
    forgetTokens(ask.typed);
}

/**
 * What a schedule's new task starts with, shown as it is, not to be changed here: line by line,
 * then its files and pasted images as chips, with no way to take one off.
 */
function KeptTask(props: { lines: SetupLine[]; files: string[]; images?: PastedImage[] }) {
    return (
        <>
            <dl className="schedule-kept">
                {props.lines.map(([what, value]) => (
                    <div key={what} className="schedule-kept-line">
                        <dt>{what}</dt>
                        <dd>{value}</dd>
                    </div>
                ))}
            </dl>
            <FileChips files={props.files} images={props.images ?? []} />
        </>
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
            {form.when === "once" && <OneOffTimes at={form.at} onAt={(at) => set({ at })} />}
            {form.when === "weekdays" && (
                <Days chosen={form.days} onToggle={(day) => onChange(withDay(form, day))} />
            )}
        </div>
    );
}

/**
 * The times a one-off can be set to at a click, as snoozing a session offers them, by the same
 * hours: each fills the date field, and shows itself chosen while the field holds it. As of
 * when the editor opened.
 */
function OneOffTimes(props: { at: string; onAt(at: string): void; startsHere?: boolean }) {
    const settings = useStore((state) => state.settings);
    const [now] = useState(() => new Date());
    return (
        <fieldset className="schedule-days" aria-label="Soon">
            {oneOffChoices(now, snoozeHours(settings)).map((choice, index) => (
                <button
                    key={choice.label}
                    type="button"
                    className="schedule-day"
                    aria-pressed={choice.field === props.at}
                    data-dialog-start={props.startsHere && index === 0 ? "" : undefined}
                    onClick={() => props.onAt(choice.field)}
                >
                    {choice.label} <span className="schedule-day-when">{choice.when}</span>
                </button>
            ))}
        </fieldset>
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
    // A new task runs on the account its kept setup names, else its repository's default.
    const account = useStartAccount(form, form.projectId, form.task?.account);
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
                    <RepositoryField
                        form={form}
                        onProject={(value) => set({ projectId: idOf(value) })}
                        kept={kept}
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
            {form.where === "new_task" && <NewTaskSetup task={form.task} />}
        </div>
    );
}

/**
 * The repository a one-off starts a new task in: a menu, except for a task set up in New task,
 * which stays in its repository, as its environment, branch and issue are that repository's.
 */
function RepositoryField(props: {
    form: ScheduleForm;
    onProject(value: string): void;
    kept: Choice | null;
}) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const { form, kept } = props;
    const value = String(form.projectId ?? "");
    const choices = repositoryChoices(projects, kept);
    if (keptWhole(form.task)) {
        const named = choices.find(([id]) => id === value)?.[1] ?? "";
        return <span className="schedule-words">{named}</span>;
    }
    return (
        <Picker
            label={capitalized(words.terms.repository)}
            value={value}
            onChange={props.onProject}
            options={choosing(choices, value, `Choose a ${words.terms.repository}`)}
        />
    );
}

/**
 * What a one-off's new task is set up with: as its repository's default, or, for one set up in
 * New task, all it holds, shown as it is (its pasted images by how many).
 */
function NewTaskSetup({ task }: { task: TaskSetup | null }) {
    const words = useWords();
    const { terms } = words;
    if (!keptWhole(task)) {
        return (
            <span className="settings-hint">
                Named as a new {terms.task} is, set up in the {terms.repository}'s default
                environment, and run on its default account.
            </span>
        );
    }
    return (
        <>
            <KeptTask lines={taskSetupLines(task, words)} files={task.files} />
            <span className="settings-hint">
                Set up as it was in New task: only when it goes, the {terms.prompt} and how its{" "}
                {words.session} starts can change here.
            </span>
        </>
    );
}

/**
 * The account what a schedule or a watch sends runs on (`startAccount`), whose models
 * `StartPickers` offers: for a new task in the repository `projectId`, the account `kept` names,
 * else that repository's default, read as New task reads it (`useAccounts`).
 */
export function useStartAccount(
    place: StartPlace,
    projectId: number | null,
    kept: AccountChoice | undefined,
): string | null {
    const projects = useStore((state) => state.projects);
    const project =
        place.where === "new_task" ? projects.find((one) => one.id === projectId)?.name : undefined;
    const accounts = useAccounts(project);
    const names = accountNames(accounts.list ?? [], CLAUDE);
    const usual = project === undefined ? undefined : defaultFor(accounts.read, project, names);
    return startAccount(projects, place, kept, usual);
}

/**
 * How a new session a schedule or a watch starts runs: its supervision, agent, model, effort and
 * fast mode, the models those of the `account` it runs on (`useStartAccount`).
 */
export function StartPickers({
    start,
    onStart,
    account,
}: {
    start: SessionSetup;
    onStart(start: SessionSetup): void;
    /** The account it runs on, by name; `null` for the main account. */
    account: string | null;
}) {
    const agents = useAgents();
    const agentId = start.agent ?? CLAUDE;
    const runsOn = agents.find((one) => one.id === agentId);
    const model = start.model ?? "";
    const fast = start.fast ?? false;
    const with_ = (change: {
        agentId?: string;
        model?: string;
        supervision?: Supervision;
        effort?: typeof start.effort;
        fast?: boolean;
    }) => {
        const agent = agents.find((one) => one.id === (change.agentId ?? agentId));
        const takes = chosenModel(modelsFor(agent, account), change.model ?? model);
        const setup = setupFor(
            {
                agents,
                agentId: change.agentId ?? agentId,
                model: change.model ?? model,
            },
            change.supervision ?? start.supervision,
            change.effort === undefined ? start.effort : change.effort,
            change.fast ?? fast,
            takes,
        );
        onStart({ ...setup, role: start.role ?? null });
    };
    return (
        <div className="schedule-line schedule-start">
            <ModePicker
                value={start.supervision}
                agent={runsOn}
                onChange={(supervision) => with_({ supervision })}
            />
            <AgentPickers
                agents={agents}
                agentId={agentId}
                account={account}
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
