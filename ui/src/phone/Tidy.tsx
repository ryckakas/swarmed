import { type FormEvent, useState } from "react";
import { pinRow, reopenSession } from "../actions";
import { api } from "../api";
import type { Project, Session } from "../api/types";
import { placeName } from "../chats";
import { PinIcon, ReloadIcon, RenameIcon, SnoozeIcon } from "../components/IconButton";
import { NeedsHost, useHostOff } from "../components/NeedsHost";
import { type SaidHere, useSaidHere } from "../components/useSaidHere";
import { useSnooze } from "../components/useSnooze";
import { fieldTime, snoozed, wakeTime } from "../snooze";
import { useStore } from "../store";
import { titleTyped } from "../tidying";
import { findSession, findSessionHome } from "../tree";
import { useWords } from "../useWords";
import type { Words } from "../wording";
import { Sheet, SheetRow } from "./Sheet";

/**
 * The sheet of what can be done with a session, where there is neither a pointer for what a row
 * offers nor a window's menus: opened by a long press on the session in a list, or by the three dots
 * of its conversation. There once, at the screens' root: a row it was opened from goes as the list
 * moves, and is out of reach while a sheet is open, with all that is drawn in it.
 *
 * Every open session has the same choices in the same order, one that is off saying why. What acts
 * at once closes the sheet first, and says at the top of the screen what went wrong. Snoozing and
 * renaming go on in the sheet, and say it there, with what was typed kept.
 */
export function Tidy() {
    const tidying = useStore((state) => state.tidying);
    const projects = useStore((state) => state.projects);
    if (tidying === null) {
        return null;
    }
    if ("closed" in tidying) {
        return <TidyClosed session={tidying.closed} />;
    }
    const session = findSession(projects, tidying.open);
    // Opened for another, it starts again: nothing typed for the last carries over.
    return session ? <TidyOpen key={session.id} session={session} /> : null;
}

/** The repository and the task `session` is in, as the head of its conversation has them. */
function placeSaid(projects: Project[], session: Session, words: Words): string {
    const home = findSessionHome(projects, session);
    return home ? `${placeName(home.project.name, words)} / ${home.task.name}` : "";
}

function TidyOpen({ session }: { session: Session }) {
    const words = useWords();
    const askToTidy = useStore((state) => state.askToTidy);
    const place = useStore((state) => placeSaid(state.projects, session, words));
    const asleep = useStore((state) => snoozed(session, state.snoozeNow));
    const [view, setView] = useState<"choices" | "snooze" | "rename">("choices");
    const { busy, problem, run } = useSaidHere();
    const close = () => askToTidy(null);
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
                onClose={close}
            >
                <SnoozeUntil session={session} busy={busy} run={run} onDone={close} />
            </Sheet>
        );
    }
    if (view === "rename") {
        return (
            <Sheet
                title="Rename"
                about={title}
                view={view}
                problem={problem}
                local={true}
                onClose={close}
            >
                <NewTitle session={session} busy={busy} run={run} onDone={close} />
            </Sheet>
        );
    }
    const { pinned } = session;
    const until = asleep ? wakeTime(session.snoozed_until ?? 0, new Date()) : null;
    return (
        <Sheet title={title} about={place} view={view} moved={`${pinned} ${until}`} onClose={close}>
            <SheetRow
                icon={<PinIcon />}
                label={pinned ? "Unpin" : "Pin"}
                note={pinned ? "Back among the others" : "Above the others, and kept open"}
                command="session_pin"
                onPress={() => {
                    close();
                    void pinRow({ kind: "session", id: session.id }, !pinned);
                }}
            />
            <SheetRow
                icon={<SnoozeIcon />}
                label="Snooze"
                note={
                    until === null
                        ? "Out of the lists until a time you choose"
                        : `Until ${until}: ${words.wake.toLowerCase()} it, or choose another time`
                }
                command="session_snooze"
                onPress={() => setView("snooze")}
            />
            <SheetRow
                icon={<RenameIcon />}
                label="Rename"
                command="session_rename"
                onPress={() => setView("rename")}
            />
        </Sheet>
    );
}

/** A closed session's sheet: it has no conversation on screen, and only this to be done with it. */
function TidyClosed({ session }: { session: Session }) {
    const words = useWords();
    const askToTidy = useStore((state) => state.askToTidy);
    const place = useStore((state) => placeSaid(state.projects, session, words));
    const putAway = useStore(
        (state) => (findSessionHome(state.projects, session)?.task.done_at ?? null) !== null,
    );
    const close = () => askToTidy(null);
    return (
        <Sheet
            title={session.title || words.untitled}
            about={place}
            moved={String(putAway)}
            onClose={close}
        >
            <SheetRow
                icon={<ReloadIcon />}
                label={words.reopen}
                note={
                    putAway
                        ? `With its conversation, and its ${words.terms.task} comes back too`
                        : "With its conversation as it was"
                }
                off={
                    session.interactive
                        ? "It ran in a terminal of its own, which is not opened again"
                        : null
                }
                command="session_reopen"
                onPress={() => {
                    close();
                    void reopenSession(session.id);
                }}
            />
        </Sheet>
    );
}

interface AskedProps extends Pick<SaidHere, "busy" | "run"> {
    session: Session;
    onDone(): void;
}

/** What the desktop asks in `SnoozeDialog`, with nothing off but what needs the Mac. */
export function SnoozeUntil({ session, busy, run, onDone }: AskedProps) {
    const words = useWords();
    const { asleep, now, choices, own, setOwn, ownAt, ownPast, snooze } = useSnooze(
        session,
        run,
        onDone,
    );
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
                        onClick={() => snooze(null)}
                    >
                        {words.wake} now
                    </button>
                )}
                <ul className="snooze-choices">
                    {choices.map((choice) => (
                        <li key={choice.label}>
                            <button
                                type="button"
                                className="snooze-choice"
                                disabled={busy}
                                onClick={() => snooze(choice.at)}
                            >
                                <span>{choice.label}</span>
                                <span className="snooze-when">{wakeTime(choice.at, now)}</span>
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
                        onClick={() => ownAt !== null && snooze(ownAt)}
                    >
                        Snooze
                    </button>
                </NeedsHost>
            </div>
        </div>
    );
}

/** Another title. The field has the keyboard from the start, since it was asked for to type in. */
export function NewTitle({ session, busy, run, onDone }: AskedProps) {
    const words = useWords();
    const off = useHostOff();
    const [typed, setTyped] = useState(session.title);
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
            await api.sessionRename(session.id, wanted);
            onDone();
        });
    };
    return (
        <form className="phone-sheet-asks phone-sheet-form" onSubmit={save}>
            <label className="snooze-own-label">
                {wanted === null
                    ? "A title needs a letter or more"
                    : `Title of the ${words.session}`}
                <input
                    className="key-input"
                    value={typed}
                    maxLength={120}
                    enterKeyHint="done"
                    // biome-ignore lint/a11y/noAutofocus: the user just asked to type here
                    autoFocus
                    onFocus={(event) => event.currentTarget.select()}
                    onChange={(event) => setTyped(event.target.value)}
                />
            </label>
            <NeedsHost>
                <button
                    type="submit"
                    className="button button-primary"
                    disabled={busy || wanted === null}
                >
                    Save
                </button>
            </NeedsHost>
        </form>
    );
}
