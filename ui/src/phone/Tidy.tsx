import { type FormEvent, useState } from "react";
import { pinRow, pressBringBack, reopenSession, type TaskPlace } from "../actions";
import { api } from "../api";
import type { Session } from "../api/types";
import { placeName } from "../chats";
import {
    BoxIcon,
    EndIcon,
    PinIcon,
    ReloadIcon,
    RenameIcon,
    SnoozeIcon,
} from "../components/IconButton";
import { NeedsHost, useHostOff } from "../components/NeedsHost";
import { usePutAway } from "../components/PutAway";
import { type SaidHere, useSaidHere } from "../components/useSaidHere";
import { useSnooze } from "../components/useSnooze";
import { sessionKept } from "../pinned";
import { BRINGS_BACK, PUTTING_AWAY } from "../putAway";
import { fieldTime, snoozed, wakeTime } from "../snooze";
import { saveTitle, useStore } from "../store";
import { type Tidying, titleTyped } from "../tidying";
import { titleDraft } from "../titles";
import { findSession, findSessionHome } from "../tree";
import { useWords } from "../useWords";
import { Sheet, SheetRow, type SheetRowProps } from "./Sheet";

/**
 * The sheet of what can be done with a session, where there is neither a pointer for what a row
 * offers nor a window's menus: opened by a long press on the session in a list, or by the three dots
 * of its conversation. There once, at the screens' root: a row it was opened from goes as the list
 * moves, and is out of reach while a sheet is open, with all that is drawn in it.
 *
 * Every open session has the same choices in the same order, one that is off saying why. What acts
 * at once closes the sheet first, and says at the top of the screen what went wrong. Snoozing and
 * renaming go on in the sheet, and say it there, with what was typed kept. Closing the session and
 * putting its task away stop what runs, so each asks in the desktop's own dialog, which takes the
 * sheet's place: the sheet never comes back from under it.
 */
export function Tidy() {
    const tidying = useStore((state) => state.tidying);
    const projects = useStore((state) => state.projects);
    if (tidying === null) {
        return null;
    }
    const session = "closed" in tidying ? tidying.closed : findSession(projects, tidying.open);
    const home = session && findSessionHome(projects, session);
    if (!(session && home)) {
        return null;
    }
    const place = { project: home.project.name, task: home.task };
    // Opened for another, it starts again: nothing typed for the last carries over.
    return (
        <TidySession
            key={session.id}
            tidying={tidying}
            session={session}
            place={place}
            chat={home.project.chats}
        />
    );
}

/** Closes the sheet opened for `tidying` alone: what it asked for may come after the next is open. */
function closeSheet(tidying: Tidying) {
    const { tidying: open, askToTidy } = useStore.getState();
    if (open === tidying) {
        askToTidy(null);
    }
}

interface SessionProps {
    tidying: Tidying;
    session: Session;
    place: TaskPlace;
    /** Whether its task is a chat, which is never put away. */
    chat: boolean;
}

/** One session's sheet, or the question before its task is put away in the sheet's place. */
function TidySession({ tidying, session, place, chat }: SessionProps) {
    const words = useWords();
    const close = () => closeSheet(tidying);
    const { kept, does, busy, press, question } = usePutAway(place, { onEnd: close });
    if (question) {
        return question;
    }
    const { project, task } = place;
    const away = {
        icon: <BoxIcon />,
        label: busy ? PUTTING_AWAY : `Put this ${words.terms.task} away`,
        note: does,
        off: kept,
        command: "task_done",
        onPress: () => void press(),
    };
    const back = {
        icon: <BoxIcon />,
        label: `Bring this ${words.terms.task} back`,
        note: BRINGS_BACK,
        command: "task_undone",
        onPress: () => {
            close();
            void pressBringBack(place);
        },
    };
    const last = task.done_at === null ? away : back;
    const sheet = {
        session,
        about: `${placeName(project, words)} / ${task.name}`,
        busy,
        taskRows: chat ? [] : [last],
        onClose: close,
    };
    return "closed" in tidying ? (
        <TidyClosed {...sheet} putAway={task.done_at !== null} />
    ) : (
        <TidyOpen {...sheet} />
    );
}

interface SheetProps {
    session: Session;
    /** The repository and the task it is in, as the head of its conversation has them. */
    about: string;
    /** Whether the Mac is being asked who else works for the task: nothing else is pressed then. */
    busy: boolean;
    /** What can be done with its task, after all that can be done with the session. */
    taskRows: SheetRowProps[];
    onClose(): void;
}

function TidyOpen({ session, about, busy: asking, taskRows, onClose }: SheetProps) {
    const words = useWords();
    const askToClose = useStore((state) => state.askToClose);
    const asleep = useStore((state) => snoozed(session, state.snoozeNow));
    const editTitle = useStore((state) => state.editTitle);
    // One typed before that could not be saved is what the sheet shows first: nothing else says
    // where it is, and a newer page waits for it.
    const [view, setView] = useState<"choices" | "snooze" | "rename">(() =>
        useStore.getState().titleDrafts[session.id] === undefined ? "choices" : "rename",
    );
    const { busy, problem, run } = useSaidHere();
    const title = session.title || words.untitled;
    if (view === "snooze") {
        return (
            <Sheet
                title="Snooze until"
                about={title}
                view={view}
                problem={problem}
                moved={String(asleep)}
                local={true}
                onClose={onClose}
            >
                <SnoozeUntil session={session} busy={busy} run={run} onDone={onClose} />
            </Sheet>
        );
    }
    if (view === "rename") {
        const over = () => {
            editTitle(session.id, null);
            onClose();
        };
        return (
            <Sheet
                title="Rename"
                about={title}
                view={view}
                problem={problem}
                local={true}
                onClose={over}
            >
                <NewTitle session={session} busy={busy} run={run} onDone={over} />
            </Sheet>
        );
    }
    const { pinned } = session;
    const until = asleep ? wakeTime(session.snoozed_until ?? 0, new Date()) : null;
    const rows: SheetRowProps[] = [
        {
            icon: <PinIcon />,
            label: pinned ? "Unpin" : "Pin",
            note: pinned ? "Back among the others" : "Above the others, and kept open",
            command: "session_pin",
            onPress: () => {
                onClose();
                void pinRow({ kind: "session", id: session.id }, !pinned);
            },
        },
        {
            icon: <SnoozeIcon />,
            label: "Snooze",
            note:
                until === null
                    ? "Out of the lists until a time you choose"
                    : `Until ${until}: ${words.wake.toLowerCase()} it, or choose another time`,
            command: "session_snooze",
            onPress: () => setView("snooze"),
        },
        {
            icon: <RenameIcon />,
            label: "Rename",
            command: "session_rename",
            onPress: () => setView("rename"),
        },
        {
            icon: <EndIcon />,
            label: words.closeSession,
            off: sessionKept(session),
            command: "session_close",
            onPress: () => askToClose(session.id),
        },
        ...taskRows,
    ];
    return (
        <Sheet title={title} about={about} view={view} moved={saidIn(rows)} onClose={onClose}>
            <Rows rows={rows} busy={asking} />
        </Sheet>
    );
}

/** A closed session's sheet: it has no conversation on screen, and little to be done with it. */
function TidyClosed({
    session,
    about,
    busy,
    taskRows,
    onClose,
    putAway,
}: SheetProps & { putAway: boolean }) {
    const words = useWords();
    const rows: SheetRowProps[] = [
        {
            icon: <ReloadIcon />,
            label: words.reopen,
            note: putAway
                ? `With its conversation, and its ${words.terms.task} comes back too`
                : "With its conversation as it was",
            off: session.interactive
                ? "It ran in a terminal of its own, which is not opened again"
                : null,
            command: "session_reopen",
            onPress: () => {
                onClose();
                void reopenSession(session.id);
            },
        },
        ...taskRows,
    ];
    return (
        <Sheet
            title={session.title || words.untitled}
            about={about}
            moved={saidIn(rows)}
            onClose={onClose}
        >
            <Rows rows={rows} busy={busy} />
        </Sheet>
    );
}

/** All that `rows` say, which moves them as it changes. */
function saidIn(rows: SheetRowProps[]): string {
    return rows.map(({ label, note, off }) => `${label} ${off ?? note}`).join(" ");
}

function Rows({ rows, busy }: { rows: SheetRowProps[]; busy: boolean }) {
    return rows.map((row) => <SheetRow key={row.command} {...row} busy={busy} />);
}

/**
 * What a button says, and `meanwhile` in its place while the answer to it is `out`: in the room of
 * the longer of the two all along, so that nothing beside it moves.
 */
function Says({ out, meanwhile, children }: { out: boolean; meanwhile: string; children: string }) {
    return (
        <span className="phone-says">
            <span data-said={!out}>{children}</span>
            <span data-said={out}>{meanwhile}</span>
        </span>
    );
}

interface AskedProps extends Pick<SaidHere, "busy" | "run"> {
    session: Session;
    onDone(): void;
}

const SNOOZING = "Snoozing…";

/** What the desktop asks in `SnoozeDialog`, with nothing off but what needs the Mac. */
export function SnoozeUntil({ session, busy, run, onDone }: AskedProps) {
    const words = useWords();
    const { asleep, now, choices, own, setOwn, ownAt, ownPast, snooze } = useSnooze(
        session,
        run,
        onDone,
    );
    // By name, as two can be of the same time.
    const [pressed, setPressed] = useState("");
    const press = (which: string, until: number | null) => {
        setPressed(which);
        snooze(until);
    };
    const out = (which: string) => busy && pressed === which;
    return (
        <div className="phone-sheet-asks">
            <p className="phone-sheet-said">
                Out of its {words.terms.task}'s list and of Waiting until then. It comes back early
                when you write to it, it asks for something or it fails. Its {words.terms.agent} is
                not stopped.
            </p>
            <NeedsHost>
                {asleep && (
                    <button
                        type="button"
                        className="button"
                        disabled={busy}
                        onClick={() => press("wake", null)}
                    >
                        <Says out={out("wake")} meanwhile="Waking…">
                            {`${words.wake} now`}
                        </Says>
                    </button>
                )}
                <ul className="snooze-choices">
                    {choices.map((choice) => (
                        <li key={choice.label}>
                            <button
                                type="button"
                                className="snooze-choice"
                                disabled={busy}
                                onClick={() => press(choice.label, choice.at)}
                            >
                                <span>{choice.label}</span>
                                <span className="snooze-when">
                                    <Says out={out(choice.label)} meanwhile={SNOOZING}>
                                        {wakeTime(choice.at, now)}
                                    </Says>
                                </span>
                            </button>
                        </li>
                    ))}
                </ul>
            </NeedsHost>
            <div className="snooze-own">
                <label className="snooze-own-label">
                    {ownPast ? "That time has passed: choose a later one" : "A time of your own"}
                    <input
                        className="key-input"
                        type="datetime-local"
                        value={own}
                        min={fieldTime(now.getTime() / 1000)}
                        onChange={(event) => setOwn(event.target.value)}
                    />
                </label>
                <NeedsHost>
                    <button
                        type="button"
                        className="button"
                        disabled={busy || ownAt === null || ownPast}
                        onClick={() => ownAt !== null && press("own", ownAt)}
                    >
                        <Says out={out("own")} meanwhile={SNOOZING}>
                            Snooze
                        </Says>
                    </button>
                </NeedsHost>
            </div>
        </div>
    );
}

/**
 * Another title. The field has the keyboard from the start, since it was asked for to type in. What
 * is typed is in the store from the first change on (`titleDrafts`), where it counts as unsent.
 */
export function NewTitle({ session, busy, run, onDone }: AskedProps) {
    const words = useWords();
    const off = useHostOff();
    const editTitle = useStore((state) => state.editTitle);
    const draft = useStore((state) => state.titleDrafts[session.id]);
    const [opened] = useState(draft?.was ?? session.title);
    const { typed, was } = draft ?? { typed: opened, was: opened };
    const wanted = titleTyped(typed);
    const save = (event: FormEvent) => {
        event.preventDefault();
        if (off || busy || wanted === null) {
            return;
        }
        if (wanted === session.title) {
            onDone();
            return;
        }
        void run(async () => {
            await saveTitle(api, session.id, wanted);
            onDone();
        });
    };
    return (
        <form className="phone-sheet-asks phone-sheet-form" onSubmit={save}>
            <label className="snooze-own-label">
                <span className="phone-field-label">
                    {wanted === null
                        ? "A title needs a letter or more"
                        : `Title of the ${words.session}`}
                </span>
                <input
                    className="key-input"
                    autoComplete="off"
                    value={typed}
                    maxLength={120}
                    enterKeyHint="done"
                    // biome-ignore lint/a11y/noAutofocus: the user just asked to type here
                    autoFocus
                    onFocus={(event) => event.currentTarget.select()}
                    onChange={(event) => editTitle(session.id, titleDraft(event.target.value, was))}
                />
            </label>
            <NeedsHost>
                <button
                    type="submit"
                    className="button button-primary"
                    disabled={busy || wanted === null}
                >
                    <Says out={busy} meanwhile="Saving…">
                        Save
                    </Says>
                </button>
            </NeedsHost>
        </form>
    );
}
