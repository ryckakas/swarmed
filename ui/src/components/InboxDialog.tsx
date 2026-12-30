import { type KeyboardEvent, type ReactNode, useEffect, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { answerRequest } from "../actions";
import { api } from "../api";
import type { AgentEvent, Session } from "../api/types";
import { placeName } from "../chats";
import { phoneHours } from "../clock";
import { matchHotkey } from "../hotkeys";
import {
    errorSaid,
    type InboxItem,
    inbox,
    inboxKeys,
    requestsSaid,
    standsSince,
    type WaitingOn,
    waitedSaid,
    waitingOn,
} from "../inbox";
import { styleOf } from "../look";
import { holdsRequest } from "../pending";
import { useStore } from "../store";
import { useNow } from "../useNow";
import { useWords } from "../useWords";
import { capitalized, wordsFor } from "../wording";
import { Dialog } from "./Dialog";
import { GoOnButton } from "./GoOnButton";
import { HighlightDot } from "./Highlight";
import { KeyLine } from "./KeyLine";
import { Pill } from "./Pill";
import { PressSaid } from "./PressSaid";
import { StatusMark } from "./StatusMark";

/** What the keyboard moves among: the Open buttons of the cards, and the rows that open. */
const TARGET = ".inbox-go";

/** How often how long each session has waited is said again, while the inbox is open. */
const AGES_EVERY = 30_000;

/**
 * Up and down move between what opens a session, as in a list. The app's allow shortcut (⌘↩)
 * allows the request of the card the keyboard is in, where it offers Allow, and nothing else:
 * while a dialog is open the window leaves the key to it (`useHotkeys`), so the session on
 * screen is never answered with it from here.
 */
function onInboxKey(event: KeyboardEvent<HTMLElement>) {
    const at = document.activeElement as HTMLElement | null;
    if (matchHotkey(event) === "allow") {
        // Never the native press of the button the keyboard is on, which Enter would be.
        event.preventDefault();
        const allow = at?.closest(".inbox-card")?.querySelector<HTMLButtonElement>(".inbox-allow");
        if (allow && !allow.disabled) {
            allow.click();
        }
        return;
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step === undefined) {
        return;
    }
    const rows = [...event.currentTarget.querySelectorAll<HTMLElement>(TARGET)];
    const next = rows[rows.indexOf(at as HTMLElement) + step];
    if (next) {
        event.preventDefault();
        next.focus();
    }
}

/**
 * Everything that waits for the user, in one list: sessions that ask for a decision, that
 * failed, or that hold an answer nobody has looked at, each saying for how long. Choosing one
 * opens it.
 */
export function InboxDialog() {
    const open = useStore((state) => state.inboxOpen);
    return open ? <Inbox /> : null;
}

/**
 * The events of the sessions that wait or failed: from the store where a conversation is open
 * and kept up to date, read once otherwise, and again as a session's status changes or after
 * the inbox answered it (`again`).
 */
function useListedEvents(items: InboxItem[], again: number): Record<number, AgentEvent[]> {
    // Only the events of the sessions it says something of: a streamed event of any other
    // session draws it again for nothing.
    const said = items.filter((item) => item.kind !== "unread").map((item) => item.session.id);
    const stored = useStore(
        useShallow((state) =>
            Object.fromEntries(
                said.flatMap((id) => {
                    const events = state.events[id];
                    return events ? [[id, events] as const] : [];
                }),
            ),
        ),
    );
    const [read, setRead] = useState<Record<number, AgentEvent[]>>({});
    const wanted = items
        .filter((item) => item.kind !== "unread" && stored[item.session.id] === undefined)
        .map((item) => `${item.session.id}:${item.session.status}`)
        .join(" ");
    // biome-ignore lint/correctness/useExhaustiveDependencies: `again` asks for them once more
    useEffect(() => {
        let current = true;
        for (const id of wanted
            .split(" ")
            .filter(Boolean)
            .map((one) => Number.parseInt(one, 10))) {
            api.sessionEvents(id)
                .then(({ events }) => current && setRead((was) => ({ ...was, [id]: events })))
                // Only what the row says of it is left out: Open shows the whole of it.
                .catch(() => undefined);
        }
        return () => {
            current = false;
        };
    }, [wanted, again]);
    return { ...read, ...stored };
}

function Inbox() {
    const words = useWords();
    const showInbox = useStore((state) => state.showInbox);
    const projects = useStore((state) => state.projects);
    const now = useStore((state) => state.snoozeNow);
    const markRead = useStore((state) => state.markRead);
    const [again, setAgain] = useState(0);
    const items = inbox(projects, now);
    const events = useListedEvents(items, again);
    const waiting = items.filter((item) => item.kind === "waiting");
    const errored = items.filter((item) => item.kind === "errored");
    const unread = items.filter((item) => item.kind === "unread");
    const asked = new Map(
        waiting.map((item) => [
            item.session.id,
            waitingOn(item.session, events[item.session.id] ?? []),
        ]),
    );
    const allows = [...asked.values()].some((one) => one?.allow);
    // A card answered from here leaves, and would take the keyboard with it: it goes to the
    // first that is left, so the arrows and ⌘↩ go on working.
    useEffect(() => {
        if (document.activeElement === document.body) {
            document.querySelector<HTMLElement>(`.dialog[open] ${TARGET}`)?.focus();
        }
    });
    return (
        <Dialog
            title={words.waitingForYou}
            // What the count over the sidebar calls needing you: a failed agent as well.
            badge={
                waiting.length + errored.length > 0 && (
                    <Pill tone="pollen" dot={true}>
                        {words.needYou(waiting.length + errored.length)}
                    </Pill>
                )
            }
            size="medium"
            closeOnBackdrop={true}
            onClose={() => showInbox(false)}
            onKeyDown={onInboxKey}
            // With something to deal with, the × and Esc close it; with nothing, its footer
            // would be an empty band, so it holds the way out.
            dismiss={items.length === 0 ? "Close" : null}
            aside={items.length > 0 && <KeyLine hints={inboxKeys(allows)} />}
            actions={
                unread.length > 0 && (
                    <button
                        type="button"
                        className="button"
                        onClick={() => {
                            for (const item of unread) {
                                markRead(api, item.session.id);
                            }
                        }}
                    >
                        Mark all as read
                    </button>
                )
            }
        >
            {items.length === 0 && <p>{words.nothingWaits}</p>}
            <Group heading={words.status.waiting[0] ?? ""} items={waiting}>
                {(item) => (
                    <WaitingCard
                        item={item}
                        waiting={asked.get(item.session.id) ?? null}
                        onAnswered={() => setAgain((count) => count + 1)}
                    />
                )}
            </Group>
            <Group heading={words.status.errored[0] ?? ""} items={errored}>
                {(item) => <ErroredCard item={item} events={events[item.session.id] ?? []} />}
            </Group>
            <UnreadGroup items={unread} />
        </Dialog>
    );
}

/** A kind of what waits, under its heading; nothing where none waits that way. */
function Group(props: {
    heading: string;
    items: InboxItem[];
    children(item: InboxItem): ReactNode;
}) {
    const { heading, items, children } = props;
    if (items.length === 0) {
        return null;
    }
    return (
        <section className="inbox-group" aria-label={heading}>
            <h3>{heading}</h3>
            {items.map((item) => (
                <div key={item.session.id}>{children(item)}</div>
            ))}
        </section>
    );
}

/** Closes the inbox and opens a session. */
function useGo() {
    const openSession = useStore((state) => state.open);
    const showInbox = useStore((state) => state.showInbox);
    return (id: number) => {
        showInbox(false);
        void openSession(api, id);
    };
}

/** A session as a row names it: its marks, its title, its highlight and where it is. */
function Named({ item }: { item: InboxItem }) {
    const words = useWords();
    const { session, project, task } = item;
    return (
        <>
            <StatusMark
                status={session.status}
                unread={session.unread}
                background={session.background}
            />
            <span className="inbox-title">{session.title || words.untitled}</span>
            <HighlightDot colour={session.highlight} />
            <span className="inbox-place">
                {placeName(project, words)} / {task}
            </span>
            <Waited session={session} />
        </>
    );
}

/**
 * How long a session has waited, failed or held its answer, in a few letters ("20 min"), with
 * since when in full under the pointer.
 */
function Waited({ session }: { session: Session }) {
    const now = useNow(true, AGES_EVERY);
    const since = new Date(standsSince(session) * 1000);
    return (
        <time
            className="inbox-age"
            dateTime={since.toISOString()}
            title={`Since ${since.toLocaleString([], phoneHours())}`}
        >
            {waitedSaid(session, now)}
        </time>
    );
}

/** The button that opens a card's session, which the keyboard moves among. */
function OpenButton({ item }: { item: InboxItem }) {
    const go = useGo();
    return (
        <button
            type="button"
            className="button inbox-go"
            onClick={() => go(item.session.id)}
            // The keyboard starts on the first, where the arrows move from.
            data-dialog-start
        >
            Open
        </button>
    );
}

/** What went wrong, in the core's words: another Swarmed that runs the session, say. */
function said(error: unknown): string {
    return capitalized(String(error).replace(/^Error: /, ""));
}

/**
 * A session that needs the user: how many requests wait and what the latest asks, with
 * Allow where that is a plain tool request, and Open for all of it.
 */
function WaitingCard(props: { item: InboxItem; waiting: WaitingOn | null; onAnswered(): void }) {
    const { item, waiting, onAnswered } = props;
    const request = waiting?.allow ?? null;
    const [allowing, setAllowing] = useState(false);
    const going = useStore(({ answersGoing }) => answersGoing[item.session.id]?.[request ?? ""]);
    const [problem, setProblem] = useState<string | null>(null);
    const allow = () => {
        if (request === null) {
            return;
        }
        setAllowing(true);
        setProblem(null);
        answerRequest(item.session.id, request, { kind: "allow" }, "allow")
            .then(onAnswered)
            .catch((error: unknown) => setProblem(said(error)))
            .finally(() => setAllowing(false));
    };
    return (
        <div className="inbox-card" data-kind="waiting">
            <div className="inbox-card-head">
                <Named item={item} />
            </div>
            <div className="inbox-card-line">
                {waiting && <span className="inbox-requests">{requestsSaid(waiting)}</span>}
                {waiting && <span className="inbox-ask">{waiting.ask}</span>}
                <code className="inbox-detail" title={waiting?.detail ?? undefined}>
                    {waiting?.detail}
                </code>
                {request !== null && (
                    <button
                        type="button"
                        className="button button-primary inbox-allow"
                        disabled={allowing || holdsRequest(going)}
                        onClick={allow}
                    >
                        <PressSaid
                            label="Allow"
                            going="Allowing…"
                            pressed={allowing || (holdsRequest(going) && going.pressed === "allow")}
                            sought={going?.is === "sought"}
                        />
                    </button>
                )}
                <OpenButton item={item} />
            </div>
            {problem && (
                <p className="inbox-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/**
 * A session whose agent stopped with an error, and how it stopped, with Go on, which has it
 * carry on where it stopped and takes the card away once it works again, and Open.
 */
function ErroredCard({ item, events }: { item: InboxItem; events: AgentEvent[] }) {
    const stopped = errorSaid(events);
    const [problem, setProblem] = useState<string | null>(null);
    return (
        <div className="inbox-card" data-kind="errored">
            <div className="inbox-card-head">
                <Named item={item} />
            </div>
            <div className="inbox-card-line">
                <code className="inbox-error" title={stopped?.all}>
                    {stopped?.line}
                </code>
                <GoOnButton
                    sessionId={item.session.id}
                    className="button button-primary inbox-go-on"
                    onError={(error) => setProblem(said(error))}
                />
                <OpenButton item={item} />
            </div>
            {problem && (
                <p className="inbox-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/** The answers nobody has looked at, a row each that opens its session. */
function UnreadGroup({ items }: { items: InboxItem[] }) {
    const heading = useStore((state) => wordsFor(styleOf(state)).unread(items.length));
    const go = useGo();
    if (items.length === 0) {
        return null;
    }
    return (
        <section className="inbox-group" aria-label={heading}>
            <h3>{heading}</h3>
            <div className="inbox-list">
                {items.map((item) => (
                    <button
                        key={item.session.id}
                        type="button"
                        className="inbox-row inbox-go"
                        onClick={() => go(item.session.id)}
                        data-dialog-start
                    >
                        <Named item={item} />
                    </button>
                ))}
            </div>
        </section>
    );
}
