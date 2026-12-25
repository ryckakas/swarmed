import { useEffect, useState } from "react";
import { takeInSession } from "../actions";
import { api } from "../api";
import type { Issue, IssueSource, OutsideSession, Project, Template } from "../api/types";
import { problemOf } from "../branchPrefix";
import { placeName } from "../chats";
import { shortAge } from "../cleanup";
import { standing } from "../deciding";
import { type PlacedSession, pickUpSessions } from "../inbox";
import { FIRST_FILTER, issueCount, issueRef, issuesAsking, refSaid, sourceWords } from "../issues";
import {
    chipText,
    type IssuesCard,
    type IssuesRead,
    issuesCard,
    issuesNote,
    LISTED,
    newTaskKeys,
    type OutsideCard,
    type OutsideRead,
    outsideAll,
    outsideCard,
    outsideCardNote,
    type PlaceKind,
    PROMPTS_SHOWN,
    promptsShown,
} from "../newTask";
import { goesSaid, outsideKey, outsideTitle, takeInTitle } from "../outside";
import { skeletonWidth } from "../skeleton";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, statusKind } from "../wording";
import { TerminalIcon } from "./IconButton";
import { IssuePaths, IssueRowLine } from "./IssueLabels";
import { KeyLine } from "./KeyLine";
import { OnTheMac, onMacOnly } from "./OnTheMac";
import { Pill } from "./Pill";
import { Skeleton } from "./Skeleton";
import { StatusMark, useStatusLabel } from "./StatusMark";

/**
 * The user's saved prompts under the box, each a chip by its label or else its name: choosing one
 * puts it in the box as the `/` list would, its first place to fill in selected. The first few,
 * in the order the user keeps them in, stand there; "More…" shows the rest. Nothing while none is
 * saved.
 */
export function PromptChips(props: { templates: Template[]; onChoose(text: string): void }) {
    const words = useWords();
    const [all, setAll] = useState(false);
    if (props.templates.length === 0) {
        return null;
    }
    const { shown } = promptsShown(props.templates, all);
    const named = capitalized(words.terms.prompts);
    return (
        <div className="prompt-chips">
            <span className="prompt-chips-label">{named}</span>
            {shown.map((template) => (
                <button
                    key={template.name}
                    type="button"
                    className={
                        template.label.trim() === ""
                            ? "prompt-chip"
                            : "prompt-chip prompt-chip-labelled"
                    }
                    title={`/${template.name} puts it in the box: ${template.text}`}
                    onClick={() => props.onChoose(template.text)}
                >
                    {chipText(template)}
                </button>
            ))}
            {props.templates.length > PROMPTS_SHOWN && (
                <button
                    type="button"
                    className="prompt-chips-more"
                    aria-expanded={all}
                    onClick={() => setAll(!all)}
                >
                    {all ? "Fewer" : "More…"}
                </button>
            )}
        </div>
    );
}

/**
 * The repository's open issues, read from its source once each time the screen shows the
 * repository, never again on a timer; `null` while they are read. Where they are from is read
 * beside them, to say whom it asks meanwhile; `null` until it is known.
 */
function useFirstIssues(project: string): { read: IssuesRead | null; source: IssueSource | null } {
    const [read, setRead] = useState<IssuesRead | null>(null);
    const [source, setSource] = useState<{ project: string; source: IssueSource } | null>(null);
    useEffect(() => {
        let current = true;
        api.projectIssues(project, FIRST_FILTER)
            .then((list) => current && setRead({ project, list }))
            .catch((error: unknown) => current && setRead({ project, problem: problemOf(error) }));
        // Only to name it while the list is asked: a source that cannot be read is left unsaid.
        api.projectIssueSource(project)
            .then((told) => current && setSource({ project, source: told }))
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [project]);
    // What was read for another repository is never shown under this one's name.
    return {
        read: read?.project === project ? read : null,
        source: source?.project === project ? source.source : null,
    };
}

/**
 * The repository's latest open issues beside the box, from GitHub, Linear or Jira: choosing one
 * puts a prompt about it in the box, for the user to read and send, as "Start" in the Issues
 * view does. "All" opens that view. Titles are anyone's words, shown as plain text. While the
 * source is asked, the card stands at its full size with skeleton rows and says so where "All"
 * will be, so that nothing pops in.
 */
export function RepositoryIssues({ project }: { project: string }) {
    if (!onMacOnly("project_issues")) return <RepositoryIssuesHere project={project} />;
    return (
        <section className="new-task-section" aria-label={`Issues in ${project}`}>
            <div className="new-task-section-head">
                <svg
                    className="new-task-section-icon"
                    data-tone="moss"
                    viewBox="0 0 16 16"
                    aria-hidden="true"
                >
                    <IssuePaths />
                </svg>
                <h2>Issues in {project}</h2>
            </div>
            <OnTheMac
                said="Issues are read in Swarmed on the Mac."
                className="new-task-on-the-mac"
            />
        </section>
    );
}

/** The issues card in Swarmed's own window, which reads them from their source. */
function RepositoryIssuesHere({ project }: { project: string }) {
    const first = useFirstIssues(project);
    const card = issuesCard(first.read);
    const showIssues = useStore((state) => state.showIssues);
    return (
        <section
            className="new-task-section"
            aria-label={`Issues in ${project}`}
            aria-busy={card.kind === "loading"}
        >
            <div className="new-task-section-head">
                <svg
                    className="new-task-section-icon"
                    data-tone="moss"
                    viewBox="0 0 16 16"
                    aria-hidden="true"
                >
                    <IssuePaths />
                </svg>
                <h2>Issues in {project}</h2>
                {card.kind === "loading" && (
                    <span className="new-task-section-asking">
                        {issuesAsking(null, true, first.source)}
                    </span>
                )}
                {card.kind === "issues" && (
                    <button
                        type="button"
                        className="new-task-section-all"
                        title={`All of ${project}'s issues on ${sourceWords(card.list.source)}`}
                        onClick={() => showIssues({ project, issue: null })}
                    >
                        All {issueCount(card.list, FIRST_FILTER.limit)}
                    </button>
                )}
            </div>
            <IssuesRoom project={project} card={card} />
        </section>
    );
}

/** How wide a skeleton row draws its title and the parts of its line, a little apart row by row. */
function skeletonWidths(at: number) {
    return {
        title: skeletonWidth(at, 58, 7),
        label: skeletonWidth(at, 4, 1, "ch"),
        line: skeletonWidth(at, 28, 7),
    };
}

/**
 * The card's rows, in a room as tall as `LISTED` issue rows: skeleton rows stand in it while
 * the source is asked, and stay, unseen, under what takes their place, holding the room. The
 * issues then fill it from the top, or a note says why there are none, so the card keeps its
 * size.
 */
function IssuesRoom({ project, card }: { project: string; card: IssuesCard }) {
    const note = issuesNote(card);
    return (
        <div className="new-task-list new-task-room" data-state={card.kind}>
            <div className="new-task-room-skeleton" aria-hidden="true">
                {Array.from({ length: LISTED }, (_, at) => skeletonWidths(at)).map((widths, at) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                    <div key={at} className="new-task-item new-task-item-skeleton">
                        <span className="new-task-item-title">
                            <Skeleton width={widths.title} />
                        </span>
                        <span className="new-task-item-line">
                            <Skeleton width="3ch" />
                            {/* As tall as a label, which most rows have, so none grows the room. */}
                            <Pill>
                                <Skeleton width={widths.label} />
                            </Pill>
                            <Skeleton width={widths.line} />
                        </span>
                    </div>
                ))}
            </div>
            {card.kind === "issues" && (
                <div className="new-task-room-rows">
                    {card.issues.map((issue) => (
                        <IssueStart
                            key={refSaid(issueRef(issue))}
                            project={project}
                            issue={issue}
                            source={card.list.source}
                        />
                    ))}
                </div>
            )}
            {note !== null && <p className="new-task-room-note">{note}</p>}
        </div>
    );
}

/**
 * One issue, which puts a prompt about it in the box when chosen. Its title and the line under
 * it keep to one line each, as tall as a skeleton row. The whole title shows under the pointer
 * at the head of the button's own hint, as a hint on the title would cover the button's; the
 * line under it stays cut short, as "All" opens the Issues view, which shows it whole.
 */
function IssueStart(props: { project: string; issue: Issue; source: IssueSource }) {
    const { project, issue, source } = props;
    const startFromIssue = useStore((state) => state.startFromIssue);
    return (
        <button
            type="button"
            className="new-task-item"
            title={`${issue.title}. Puts a prompt about ${refSaid(issueRef(issue))} in the box, for you to read and send`}
            onClick={() => startFromIssue(project, issue, source)}
        >
            <span className="new-task-item-title">{issue.title}</span>
            <IssueRowLine issue={issue} className="new-task-item-line" />
        </button>
    );
}

/**
 * Every conversation from a terminal on this machine that no session holds, read once each time
 * the screen shows, never again on a timer; `null` while it is read.
 */
function useOutsideRead(): OutsideRead | null {
    const [read, setRead] = useState<OutsideRead | null>(null);
    useEffect(() => {
        let current = true;
        api.outsideSessions(null, null)
            .then((list) => current && setRead({ list }))
            .catch((error: unknown) => current && setRead({ problem: problemOf(error) }));
        return () => {
            current = false;
        };
    }, []);
    return read;
}

/** Why taking in a conversation from the card, known by its key, was refused. */
interface CardRefused {
    key: string;
    reason: string;
}

/**
 * The newest conversations started in a terminal on this machine that no session holds, beside
 * the box: choosing one takes it in with its folder's uncommitted changes, where it goes
 * (`goesSaid`), and opens its session; why it was refused shows under it. "All" opens the list of
 * every one, which can leave the changes out and read older ones. While they are read, the card
 * stands at its full size with skeleton rows, so that nothing pops in; with none to take in once
 * read, a note says so in the same room, as the issues card's does, so that the cards beside it
 * keep their places.
 */
export function FromTerminal() {
    const words = useWords();
    if (!onMacOnly("outside_sessions")) return <FromTerminalHere />;
    return (
        <section className="new-task-section" aria-label={words.fromTerminal}>
            <div className="new-task-section-head">
                <svg className="new-task-section-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <TerminalIcon />
                </svg>
                <h2>{words.fromTerminal}</h2>
            </div>
            <OnTheMac
                said="Conversations started in a terminal are taken in on the Mac."
                className="new-task-on-the-mac"
            />
        </section>
    );
}

/** The terminal card in Swarmed's own window, which reads this machine's conversations. */
function FromTerminalHere() {
    const words = useWords();
    const card = outsideCard(useOutsideRead());
    const showOutside = useStore((state) => state.showOutside);
    // The conversation being taken in, by its key, while that runs.
    const [taking, setTaking] = useState<string | null>(null);
    const [refused, setRefused] = useState<CardRefused | null>(null);
    const takeIn = (conversation: OutsideSession) => {
        const key = outsideKey(conversation);
        setTaking(key);
        setRefused(null);
        takeInSession(conversation, "copied").then(
            () => setTaking(null),
            (error: unknown) => {
                setTaking(null);
                setRefused({ key, reason: problemOf(error) });
            },
        );
    };
    return (
        <section
            className="new-task-section"
            aria-label={words.fromTerminal}
            aria-busy={card.kind === "loading"}
        >
            <div className="new-task-section-head">
                <svg className="new-task-section-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <TerminalIcon />
                </svg>
                <h2>{words.fromTerminal}</h2>
                {card.kind === "loading" && (
                    <span className="new-task-section-asking">Reading…</span>
                )}
                {card.kind === "conversations" && (
                    <button
                        type="button"
                        className="new-task-section-all"
                        title="Every conversation from a terminal on this machine, to leave their changes out or read older ones"
                        onClick={() => showOutside({ everywhere: true })}
                    >
                        {outsideAll(card.list)}
                    </button>
                )}
            </div>
            <OutsideRoom card={card} taking={taking} refused={refused} onTakeIn={takeIn} />
        </section>
    );
}

interface OutsideRoomProps {
    card: OutsideCard;
    taking: string | null;
    refused: CardRefused | null;
    onTakeIn(conversation: OutsideSession): void;
}

/**
 * The card's rows, in a room as tall as `LISTED` conversation rows, as the issues card's is:
 * skeleton rows stand in it while the conversations are read, and stay, unseen, under what takes
 * their place. The conversations then fill it from the top, each with why its take-in was refused
 * under it, or a note says there are none or why they could not be read.
 */
function OutsideRoom({ card, taking, refused, onTakeIn }: OutsideRoomProps) {
    const note = outsideCardNote(card);
    return (
        <div className="new-task-list new-task-room" data-state={card.kind}>
            <div className="new-task-room-skeleton" aria-hidden="true">
                {Array.from({ length: LISTED }, (_, at) => (
                    <div
                        // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
                        key={at}
                        className="new-task-item new-task-item-session new-task-item-skeleton"
                    >
                        <span className="new-task-item-text">
                            <span className="new-task-item-title">
                                <Skeleton width={skeletonWidth(at, 58, 7)} />
                            </span>
                            <span className="new-task-item-line">
                                <Skeleton width={skeletonWidth(at, 44, -9)} />
                            </span>
                        </span>
                        <span className="new-task-item-status">
                            <Skeleton width="8ch" />
                        </span>
                    </div>
                ))}
            </div>
            {card.kind === "conversations" && (
                <div className="new-task-room-rows">
                    {card.shown.map((conversation) => {
                        const key = outsideKey(conversation);
                        return (
                            <OutsideStart
                                key={key}
                                conversation={conversation}
                                taking={taking}
                                refusal={refused?.key === key ? refused.reason : null}
                                onTakeIn={onTakeIn}
                            />
                        );
                    })}
                </div>
            )}
            {note !== null && <p className="new-task-room-note">{note}</p>}
        </div>
    );
}

/** When a conversation last changed, from `now`, as its row says it at its end. */
function changedAgo(at: number | null, now: number): string {
    if (at === null) {
        return "";
    }
    const age = shortAge(at, now);
    return age === "now" ? "just now" : `${age} ago`;
}

/**
 * One conversation, which takes it in when chosen: what it is called over where it goes, and
 * when it last changed, each on one line, as tall as a skeleton row. Its whole title, the folder
 * it ran in and what taking it in does show under the pointer, the title on a line of its own,
 * as a title may end in a full stop; why it was refused, under it.
 */
function OutsideStart(props: {
    conversation: OutsideSession;
    taking: string | null;
    /** Why its last take-in was refused; `null` if it was not. */
    refusal: string | null;
    onTakeIn(conversation: OutsideSession): void;
}) {
    const { conversation, taking, refusal, onTakeIn } = props;
    const title = outsideTitle(conversation);
    const mine = taking === outsideKey(conversation);
    const now = Math.floor(Date.now() / 1000);
    return (
        <>
            <button
                type="button"
                className="new-task-item new-task-item-session"
                disabled={taking !== null}
                title={`${title}\n\nRan in ${conversation.folder}. ${takeInTitle(conversation, "copied")}`}
                onClick={() => onTakeIn(conversation)}
            >
                <span className="new-task-item-text">
                    <span className="new-task-item-title">{title}</span>
                    <span className="new-task-item-line">
                        {capitalized(goesSaid(conversation.goes))}
                    </span>
                </span>
                <span className="new-task-item-status">
                    {mine ? "Taking in…" : changedAgo(conversation.changed_at, now)}
                </span>
            </button>
            {refusal !== null && (
                <p className="new-task-item-refused" role="alert">
                    {refusal}
                </p>
            )}
        </>
    );
}

/**
 * Sessions to go back to: those that wait for the user first, then the others, the one active
 * last first (`pickUpSessions`), each with its moving status mark. Nothing while there is none.
 */
export function PickUp({ projects }: { projects: Project[] }) {
    const words = useWords();
    const items = pickUpSessions(projects, Date.now(), LISTED);
    if (items.length === 0) {
        return null;
    }
    return (
        <section className="new-task-section" aria-label={words.pickUp}>
            <div className="new-task-section-head">
                <svg className="new-task-section-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <circle cx="8" cy="8" r="6.2" />
                    <path d="M8 4.6V8l2.4 1.5" />
                </svg>
                <h2>{words.pickUp}</h2>
            </div>
            <div className="new-task-list">
                {items.map((item) => (
                    <PickUpRow key={item.session.id} item={item} />
                ))}
            </div>
        </section>
    );
}

/** One session to go back to: its mark, title and place, and its status in words. */
function PickUpRow({ item }: { item: PlacedSession }) {
    const words = useWords();
    const open = useStore((state) => state.open);
    const { session } = item;
    const status = useStatusLabel(standing(session), session.unread, session.background);
    return (
        <button
            type="button"
            className="new-task-item new-task-item-session"
            data-kind={statusKind(standing(session), session.unread)}
            onClick={() => void open(api, session.id)}
        >
            <StatusMark
                status={standing(session)}
                unread={session.unread}
                background={session.background}
                label={status}
            />
            <span className="new-task-item-text">
                <span className="new-task-item-title">{session.title || words.untitled}</span>
                <span className="new-task-item-place">
                    {placeName(item.project, words)} / {item.task}
                </span>
            </span>
            <span className="new-task-item-status" aria-hidden="true">
                {status}
            </span>
        </button>
    );
}

/** The keys that matter here, at the foot of the screen, as the shortcuts table has them. */
export function NewTaskKeys({ place }: { place: PlaceKind }) {
    const words = useWords();
    return (
        <div className="new-task-keys">
            <KeyLine hints={newTaskKeys(words, place)} />
        </div>
    );
}
