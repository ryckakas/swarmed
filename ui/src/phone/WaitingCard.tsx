import { type ReactNode, useMemo } from "react";
import { api } from "../api";
import type { Session } from "../api/types";
import { placeName } from "../chats";
import { HighlightWords } from "../components/Highlight";
import { NeedsHost } from "../components/NeedsHost";
import { useElsewhere } from "../components/OnTheMac";
import { Skeleton } from "../components/Skeleton";
import { StatusMark } from "../components/StatusMark";
import { FoldChevron } from "../components/TreeParts";
import { standing } from "../deciding";
import { anyInBackground, statusParts, statusPartsSaid } from "../inBackground";
import { waitedSaid } from "../inbox";
import { wakeTime } from "../snooze";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { useWords } from "../useWords";
import { statusKind, type Words } from "../wording";
import { Dock } from "./Dock";
import { useAsked } from "./useAsked";
import { useHold } from "./useHold";
import { type CardShows, cardShows, type Entry, readsWhen, settledSaid } from "./waiting";
// The dock's own look, which the card's is written over.
import "./conversation.css";
import "./waiting.css";

/** How often how long a session has waited is said again. */
const AGES_EVERY = 30_000;

/**
 * A session that asks, or that stopped with an error, in a room of the same height whatever it
 * holds (`Rooms`): whose it is, which leads to its conversation, and under it what it asks, to be
 * answered there, or in words what became of it since.
 */
export function WaitingCard({ entry }: { entry: Entry }) {
    const { session, shape } = entry;
    const { asked, readAgain } = useAsked(session.id, readsWhen(entry));
    const shows = useMemo(() => cardShows(entry, asked), [entry, asked]);
    const words = useWords();
    const now = statusSaid(session, words);
    const settled = settledSaid(shows, words, wakeTime(session.snoozed_until ?? 0, new Date()));
    return (
        <article className="phone-card" data-shape={shape} data-settled={settled !== null}>
            <CardHead entry={entry} said={now} also={"also" in shows ? shows.also : []} />
            {/* There from the start, so that a screen reader tells what it says later. */}
            <div className="phone-card-settled" role="status">
                {settled !== null && <p>{settled}</p>}
                {/* Snoozed or gone, what it does is not what one looks for here. */}
                {settled !== null && entry.there === "here" && (
                    <p className="phone-status" data-status={statusKind(standing(session), false)}>
                        {now}
                    </p>
                )}
            </div>
            <CardBody shows={shows} session={session} onReadAgain={readAgain} />
        </article>
    );
}

/**
 * What a session does now, in words. Of a status with several it says the first alone: another one
 * every few seconds would be read out each time.
 */
function statusSaid(session: Session, words: Words): string {
    const { unread, background } = session;
    const kind = statusKind(standing(session), unread);
    const running = anyInBackground(background) ? words.inBackground(background) : null;
    return statusPartsSaid(statusParts(kind, words.status[kind][0] ?? "", running));
}

interface HeadProps {
    entry: Entry;
    /** What the session does now. */
    said: string;
    /** What else is open in its conversation (`CardShows`), where the head leads. */
    also: string[];
}

/** The repository and the task an entry's session is in. */
export function placeSaid({ project, task }: Entry, words: Words): string {
    return `${placeName(project, words)} / ${task}`;
}

/**
 * Whose card it is, on lines that are never more than they are: a new title moves nothing. Pressed
 * long, it opens the sheet of what can be done with the session, as its row in the list does.
 */
function CardHead({ entry, said, also }: HeadProps) {
    const { session, there } = entry;
    const words = useWords();
    const open = useStore((state) => state.open);
    const askToTidy = useStore((state) => state.askToTidy);
    const hold = useHold(there === "gone" ? null : () => askToTidy({ open: session.id }));
    const now = useNow(true, AGES_EVERY);
    const stands = there === "here" && ["waiting", "errored"].includes(standing(session));
    return (
        <h3 className="phone-card-name">
            <button
                type="button"
                className="phone-row"
                data-highlight={session.highlight ?? undefined}
                disabled={there === "gone"}
                onClick={() => void open(api, session.id)}
                {...hold}
            >
                <span className="phone-row-mark" aria-hidden="true">
                    <StatusMark
                        status={standing(session)}
                        unread={session.unread}
                        background={session.background}
                        label={said}
                    />
                </span>
                <span className="phone-row-text">
                    <span className="phone-row-title">
                        {session.title || words.untitled}
                        <HighlightWords colour={session.highlight} />
                    </span>
                    <span className="phone-row-note phone-card-place">
                        <span>{placeSaid(entry, words)}</span>
                        {also.length > 0 && (
                            <span className="phone-card-also">
                                also {also.join(", ")}
                                <span className="unseen"> in the conversation</span>
                            </span>
                        )}
                    </span>
                </span>
                {stands && <span className="phone-row-note">{waitedSaid(session, now)}</span>}
                {there !== "gone" && <FoldChevron />}
            </button>
        </h3>
    );
}

interface BodyProps {
    shows: CardShows;
    session: Session;
    onReadAgain(): void;
}

function CardBody({ shows, session, onReadAgain }: BodyProps) {
    switch (shows.kind) {
        case "requests":
            return <Dock requests={shows.requests} sessionId={session.id} onCard={true} />;
        case "plan":
            return (
                <Said act={<OpenButton session={session}>Read the plan</OpenButton>}>
                    A plan waits for your approval. It is in the conversation, to be read first.
                </Said>
            );
        case "conversation":
            return (
                <Said act={<OpenButton session={session}>Open the conversation</OpenButton>}>
                    What it waits for is in the conversation.
                </Said>
            );
        case "terminal":
            return <InTerminal />;
        case "stopped":
            return shows.said === null ? (
                <Said>It stopped with an error. Its conversation says more.</Said>
            ) : (
                <pre className="phone-card-stopped">{shows.said}</pre>
            );
        case "reading":
            return <Reading />;
        case "unreadable":
            return (
                <Said
                    act={
                        <NeedsHost>
                            <button type="button" className="button" onClick={onReadAgain}>
                                Try again
                            </button>
                        </NeedsHost>
                    }
                >
                    What it says could not be read.
                </Said>
            );
        default:
            return null;
    }
}

/** A line in place of a request, and what can be done about it. */
function Said({ children, act }: { children: ReactNode; act?: ReactNode }) {
    return (
        <div className="phone-card-said">
            <p>{children}</p>
            {act}
        </div>
    );
}

function OpenButton({ session, children }: { session: Session; children: ReactNode }) {
    const open = useStore((state) => state.open);
    return (
        <button type="button" className="button" onClick={() => void open(api, session.id)}>
            {children}
        </button>
    );
}

/** An interactive helper: what it asks is on its screen alone, which the phone screens never show. */
function InTerminal() {
    const elsewhere = useElsewhere("helper_terminal_open") ?? "Swarmed on the Mac";
    return <Said>It waits in a terminal of its own, in {elsewhere}. Answer it there.</Said>;
}

/** Holds the place of what is still being read. */
function Reading() {
    return (
        <div className="phone-card-said" aria-busy="true">
            <span className="unseen">Reading what it says…</span>
            <Skeleton width="45%" />
            <Skeleton width="85%" />
            <Skeleton width="65%" />
        </div>
    );
}
