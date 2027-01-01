import { type ReactNode, useContext, useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { AnswerGone } from "../api/client";
import type { Session } from "../api/types";
import { IssueChip, PullChip } from "../components/BoxChips";
import { FileChips } from "../components/FileChips";
import { CloseIcon } from "../components/IconButton";
import { Incubating } from "../components/Incubating";
import { HostAway, NeedsHost, useHostOff } from "../components/NeedsHost";
import { ProviderMark } from "../components/ProviderMark";
import { SafePresses } from "../components/SafePresses";
import { Skeleton } from "../components/Skeleton";
import { TaskIcon } from "../components/TreeParts";
import { note } from "../components/useNewTask";
import type { PastedImage, PhotoInMaking } from "../images";
import type { KeptPlace } from "../keptDrafts";
import { useKeptNotes } from "../keptNotes";
import { draftWithout } from "../lostMessages";
import { type NewStarted, startHeld } from "../phoneNew";
import { agentName, iconForAgent } from "../providerIcons";
import { isMaking } from "../sending";
import { useStore } from "../store";
import { findSession } from "../tree";
import { useWords } from "../useWords";
import { capitalized, type Words as StyleWords } from "../wording";
import { PhotosSaid } from "./AddPhotos";
import { useInFront } from "./inFront";
import { keepFocus } from "./keepFocus";
import { Menu } from "./Menu";
import { newPlace, photoMaker } from "./makePhotos";
import { AgentSheet, SettingsSheet, WhereSheet } from "./NewSheet";
import { kindOf, newSays, placeSaid } from "./newPlaces";
import { settingsLine } from "./newSettings";
import { OnceRead } from "./Opening";
import { PlaceIcon } from "./PlaceIcon";
import { takenOff } from "./photos";
import { ScreenHead } from "./ScreenHead";
import { pressStart } from "./startNew";
import { useMovedBy } from "./useHold";
import { type New as Now, useNew } from "./useNew";
import { FootAt } from "./useVisibleRoom";
import "./new.css";

/**
 * Starts a task, a chat, or a session in a task: the words first, then where, on which agent, and
 * at the foot all that is chosen besides, on one line over Start. Nothing that is chosen is folded
 * away unsaid. The words and the choices are in the store by place (`phoneNew.ts`), so that they
 * are there again after another tab.
 *
 * What it does is `startNew.ts`'s, which goes on whatever is on screen. What it is at, what came of
 * it and why nothing can be started for now stand on the note over the settings. The foot ends at
 * the bar of tabs, so what the note says moves neither Start nor the settings, and the room it takes
 * is the text's to give.
 */
export function New() {
    return (
        <main className="phone-screen phone-new-tab">
            <ScreenHead title="New">
                <Menu />
            </ScreenHead>
            <OnceRead>
                <Form />
            </OnceRead>
        </main>
    );
}

/** All of it under its head, in two parts: what gives way, and the foot. */
function Form() {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const now = useNew();
    const [sheet, setSheet] = useState<"where" | "agent" | "settings" | null>(null);
    const says = newSays(now, projects, words);
    const kept = useKeptNotes(keptPlace(now.place), now.words);
    const stands = useStands(now, kept);
    const hint = stands === "kept" ? kept.join(" ") : says.hint;
    const start = isAgain(now) ? "Start it again" : says.send;
    useInFront(now.key);
    useMovedBy(now.key);
    const SheetShown =
        sheet && { where: WhereSheet, agent: AgentSheet, settings: SettingsSheet }[sheet];
    const line = settingsLine(now.choices, now.read, words);
    // The foot grows upwards, with the note and as what the settings say was read: the rows over it
    // move then, and what Start does can have changed. It moves with the keyboard as well, and on a
    // low screen comes back as that goes (`new.css`).
    const foot = useContext(FootAt);
    const moved = [stands, start, line, now.read.notInstalled.join(), foot].join("\n");
    return (
        <>
            <div className="phone-new-body">
                <Words now={now} says={says.placeholder} />
                <SafePresses moved={moved}>
                    <Where now={now} onChoose={() => setSheet("where")} />
                    <Agent now={now} onChoose={() => setSheet("agent")} />
                </SafePresses>
            </div>
            <div className="phone-new-foot">
                <SafePresses off={useHostOff()} moved={moved}>
                    <Note now={now} stands={stands} hint={hint} />
                    <button
                        type="button"
                        className="phone-new-settings"
                        aria-label={`Settings: ${line}`}
                        disabled={now.creating !== null}
                        onMouseDown={keepFocus}
                        onClick={() => setSheet("settings")}
                    >
                        <span>{line}</span>
                        <LeadsOn />
                    </button>
                    <Start now={now}>{start}</Start>
                </SafePresses>
            </div>
            {SheetShown && <SheetShown now={now} onClose={() => setSheet(null)} />}
        </>
    );
}

/** Where the words for `place` are kept. */
function keptPlace({ home, task }: Now["place"]): KeptPlace {
    return task === undefined
        ? { kind: "new-task", project: home }
        : { kind: "new-session", taskId: task };
}

/** What the note says, the first of these that holds. */
type Stands =
    /** Something is being started here. */
    | "making"
    /** The answer to the last start was lost, and the Mac is asked what came of it. */
    | "sought"
    /** That was lost, the Mac cannot say it, and the tree was not read again so far. */
    | "asked"
    /** The Mac got the last start and no longer knows what came of it, and the same of the tree. */
    | "gone"
    /** What was started last is there. */
    | "there"
    /** The Mac cannot be reached. */
    | "away"
    /** The Mac did not get the last start. */
    | "not_done"
    /** The last start was lost, and was not in the tree as that was read again. */
    | "missing"
    /** Something is to be said of what the phone keeps of the words, or does not. */
    | "kept"
    /** Nothing but what Start does. */
    | "hint";

function useStands({ creating, started }: Now, kept: string[]): Stands {
    const away = useContext(HostAway);
    if (creating !== null) {
        return "making";
    }
    const known = started?.known;
    if (known === undefined || known === "not_done" || known === "missing") {
        // What can be done now goes first: nothing, while the Mac is away.
        return away ? "away" : (known ?? (kept.length > 0 ? "kept" : "hint"));
    }
    return known;
}

/**
 * The box and what goes with its words. It fills the room there is and scrolls inside, so that
 * nothing under it moves as one types. It is never off, which would take the keyboard away.
 */
function Words({ now, says }: { now: Now; says: string }) {
    const { place, words, creating } = now;
    const { files, images } = words;
    const photos = useMemo(() => newPlace(place), [place]);
    // Whatever came to stand beside the photos, as words with photos of their own do.
    // biome-ignore lint/correctness/useExhaustiveDependencies: looked at again as the images change
    useEffect(() => photoMaker.refit(photos), [photos, images]);
    const { editNewWords, linkIssue, linkPull } = useStore.getState();
    const own = place.task === undefined;
    const issue = useStore((state) => (own && state.newTaskIssues[place.home]) || null);
    const pull = useStore((state) => (own && state.newTaskPulls[place.home]) || null);
    // What is being started is what it was as Start was pressed.
    const still = creating !== null;
    return (
        <>
            {(issue !== null || pull !== null) && (
                <fieldset className="phone-new-chips" disabled={still}>
                    <IssueChip issue={issue} onRemove={() => linkIssue(place.home, null)} />
                    <PullChip pull={pull} onRemove={() => linkPull(place.home, null)} />
                </fieldset>
            )}
            <FileChips
                files={files}
                images={images}
                making={words.making}
                {...(still
                    ? {}
                    : {
                          onRemove: (file: string) =>
                              editNewWords(place, { files: files.filter((one) => one !== file) }),
                          onRemoveImage: (image: PastedImage) =>
                              editNewWords(place, takenOff(words, image)),
                          onRemoveMaking: (photo: PhotoInMaking) =>
                              editNewWords(place, takenOff(words, photo)),
                      })}
            />
            <PhotosSaid draft={words} />
            <textarea
                className="phone-new-words"
                aria-label={says}
                placeholder={says}
                value={words.text}
                readOnly={still}
                onChange={(event) => editNewWords(place, { text: event.target.value })}
            />
        </>
    );
}

interface RowProps {
    /** What stands before its words. */
    mark: ReactNode;
    said: ReactNode;
    /** What it chooses. */
    label: string;
    off?: boolean;
    onChoose(): void;
}

/** One thing that is chosen, on a row that opens the sheet it is chosen in. */
function Row({ mark, said, label, off = false, onChoose }: RowProps) {
    return (
        <button
            type="button"
            className="phone-row phone-new-row"
            aria-haspopup="dialog"
            disabled={off}
            onMouseDown={keepFocus}
            onClick={onChoose}
        >
            <span className="phone-row-mark" aria-hidden="true">
                {mark}
            </span>
            <span className="phone-row-text">
                <span className="phone-row-title">{said}</span>
                <span className="phone-row-note">{label}</span>
            </span>
            <LeadsOn />
        </button>
    );
}

/** That there is more behind what it stands on. */
function LeadsOn() {
    return (
        <svg className="phone-new-leads" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M6 4l4 4-4 4" />
        </svg>
    );
}

/**
 * Where it starts, which can be changed while something is started here, to start another beside
 * it. In a task it was opened for, it has a way off that at its end.
 */
function Where({ now: { place, task }, onChoose }: { now: Now; onChoose(): void }) {
    const words = useWords();
    const kind = useStore((state) => kindOf(place.home, state.projects));
    const showPhoneNew = useStore((state) => state.showPhoneNew);
    return (
        <div className="phone-new-where">
            <Row
                mark={task === null ? <PlaceIcon kind={kind} /> : <TaskIcon kind={kind} />}
                said={placeSaid(place, task, words)}
                label="Where"
                onChoose={onChoose}
            />
            {task !== null && (
                <button
                    type="button"
                    className="phone-icon-button"
                    aria-label={`Not in ${task.name}`}
                    onMouseDown={keepFocus}
                    onClick={() => showPhoneNew({ home: place.home })}
                >
                    <svg viewBox="0 0 16 16" aria-hidden="true">
                        <CloseIcon />
                    </svg>
                </button>
            )}
        </div>
    );
}

/**
 * The agent it runs on, where there is more than one, or where the one there is is not installed,
 * which nothing else here says. Until they are read it has its room.
 */
function Agent({ now, onChoose }: { now: Now; onChoose(): void }) {
    const words = useWords();
    const { choices, creating, read } = now;
    const missing = read.notInstalled.includes(choices.agent);
    const label = capitalized(words.terms.agent);
    if (read.agents.length === 1 && !missing) {
        return null;
    }
    const chosen = read.agents.find(({ id }) => id === choices.agent);
    return (
        <Row
            mark={<ProviderMark icon={iconForAgent(choices.agent)} />}
            said={
                read.agents.length === 0 ? (
                    <Skeleton width="8em" />
                ) : (
                    (chosen?.name ?? agentName(choices.agent))
                )
            }
            label={missing ? `${label}, not installed on the Mac` : label}
            off={creating !== null || read.agents.length === 0}
            onChoose={onChoose}
        />
    );
}

/** What is going on, what came of the last start, or else `hint`: mostly what Start will do. */
function Note({ now, stands, hint }: { now: Now; stands: Stands; hint: string }) {
    const words = useWords();
    const { started, place } = now;
    const session = useStore((state) =>
        findSession(state.projects, started?.known === "there" ? started.session : null),
    );
    const open = () => {
        const state = useStore.getState();
        if (session) {
            state.noteStarted(place, null);
            void state.open(api, session.id);
        }
    };
    return (
        <div className="phone-new-note" data-says={stands} role="status">
            <p>
                {(stands === "making" || stands === "sought") && <Incubating />}
                {stands === "hint" || stands === "kept"
                    ? hint
                    : noteSaid(now, stands, session, words)}
            </p>
            {stands === "there" && session && (
                <button type="button" className="button" onMouseDown={keepFocus} onClick={open}>
                    Open
                </button>
            )}
        </div>
    );
}

function noteSaid(
    { creating, hookLine, task, started }: Now,
    stands: Exclude<Stands, "hint" | "kept">,
    session: Session | undefined,
    words: StyleWords,
): string {
    switch (stands) {
        case "making":
            return task === null
                ? note(creating, hookLine, "", words)
                : `Starting the ${words.session}…`;
        case "sought":
            return "Finding out whether the Mac started this…";
        case "asked":
            return "The Mac did not say whether it started this.";
        case "gone":
            return String(new AnswerGone());
        case "there":
            return thereSaid(started, session, words);
        case "away":
            return "You can start this when the Mac can be reached. What you write stays here.";
        case "not_done":
            return "The Mac did not get this, so nothing was started.";
        case "missing":
            return `It is not in ${capitalized(words.terms.tasks)} so far, and may still come.`;
    }
}

function thereSaid(
    started: NewStarted | null,
    session: Session | undefined,
    words: StyleWords,
): string {
    if (started?.known !== "there" || !started.lost) {
        return session ? `Started: ${session.title || words.untitled}` : "Started.";
    }
    return started.unsent
        ? "The Mac started it. Your words are in its message box, not sent yet."
        : "The Mac started it.";
}

/** Whether what stands in the box is what a start was asked for that the Mac does not have. */
function isAgain({ started, words }: Now): boolean {
    const again = started?.known === "not_done" || started?.known === "missing";
    return again && draftWithout(words, started.words) !== null;
}

/**
 * Starts it. Off while a start is under way here, or is not known to have come to anything, and while
 * photos are made for it.
 */
function Start({ now: { place, setup, words }, children }: { now: Now; children: string }) {
    const held = useStore((state) => startHeld(state, place));
    return (
        <NeedsHost>
            <button
                type="button"
                className="button button-primary phone-new-start"
                disabled={held || isMaking(words) || words.text.trim() === ""}
                onMouseDown={keepFocus}
                onClick={() => pressStart(place, setup)}
            >
                {children}
            </button>
        </NeedsHost>
    );
}
