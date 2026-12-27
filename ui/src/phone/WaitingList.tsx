import { type ReactNode, useCallback, useId, useLayoutEffect, useRef, useState } from "react";
import { INBOX_KINDS } from "../inbox";
import { useStore } from "../store";
import { useWords } from "../useWords";
import type { Words } from "../wording";
import { Menu } from "./Menu";
import { OnceRead } from "./Opening";
import { ScreenHead } from "./ScreenHead";
import { SessionRow } from "./SessionRow";
import { useBackInView } from "./useBackInView";
import { placeSaid, WaitingCard } from "./WaitingCard";
import { askedSince, type Entry, followed, type List, laidOut, roomsFor } from "./waiting";
import "./waiting.css";

/**
 * What waits for the user, and home: a card for each session that asks or stopped with an error,
 * then the replies nobody has read. A request is answered on its card. The list stands still while
 * it is looked at (`waiting.ts`), and goes with the tab: the next time it is laid out anew.
 */
export function WaitingList() {
    const words = useWords();
    const { list, layOut } = useList();
    const asked = askedSince(list);
    return (
        <main className="phone-screen phone-waiting">
            <ScreenHead title={words.waitingForYou}>
                {/* Takes its room from the title, which gives way, and nothing that is pressed moves. */}
                <span role="status">
                    {asked > 0 && (
                        <button type="button" className="phone-new" onClick={layOut}>
                            {asked} new
                            <span className="unseen">, {words.needYou(asked)}: show in order</span>
                        </button>
                    )}
                </span>
                <Menu />
            </ScreenHead>
            <OnceRead>
                <Entries key={list.round} list={list} />
            </OnceRead>
        </main>
    );
}

/** The list, following the sessions, and what lays it out anew. */
function useList(): { list: List; layOut(): void } {
    const projects = useStore((state) => state.projects);
    const now = useStore((state) => state.snoozeNow);
    const [laid, setLaid] = useState(() => laidOut(projects, now, 0));
    const list = followed(laid, projects, now);
    if (list !== laid) {
        // While drawing, so that no list is ever on the screen that is not in step.
        setLaid(list);
    }
    const layOut = useCallback(() => {
        // What was snoozed until now is awake, before the timer that says so comes round to it.
        useStore.getState().wakeDue();
        const { projects: known, snoozeNow } = useStore.getState();
        setLaid((was) => laidOut(known, snoozeNow, was.round + 1));
    }, []);
    useOnReturn(layOut);
    return { list, layOut };
}

/**
 * Calls `onReturn` as the phone is taken out again: once the link to the Mac is up, as before that
 * the sessions are as they were when it was put away. Not as a link lost while one looks at the
 * list is up again: what one is reading stays where it is.
 */
function useOnReturn(onReturn: () => void) {
    const up = useStore((state) => state.link.up);
    const returned = useRef(false);
    const settle = useCallback(() => {
        if (returned.current && useStore.getState().link.up) {
            returned.current = false;
            onReturn();
        }
    }, [onReturn]);
    useBackInView(
        useCallback(() => {
            returned.current = true;
            settle();
        }, [settle]),
    );
    // Before it is painted: the list as it was is never on screen with the new sessions in it.
    useLayoutEffect(() => {
        if (up) {
            settle();
        }
    }, [up, settle]);
}

function Entries({ list: { entries } }: { list: List }) {
    const words = useWords();
    const list = useRooms();
    const joined = entries.filter((entry) => entry.joined);
    return (
        <div className="phone-scroll" ref={list}>
            {entries.length === 0 && <p className="phone-nothing">{words.nothingWaits}</p>}
            {INBOX_KINDS.map((kind) => (
                <Group
                    key={kind}
                    heading={words.status[kind][0] ?? ""}
                    entries={entries.filter((entry) => !entry.joined && entry.shape === kind)}
                />
            ))}
            <Group heading="New" entries={joined} />
        </div>
    );
}

/**
 * Has every entry of the list in what this returns as high as `roomsFor` says: worked out as it is
 * first drawn, and as it gets wider or narrower, which a phone being turned makes it. Never as it
 * only gets lower, which the on-screen keyboard makes it: then the field being typed in is kept in
 * view instead.
 */
function useRooms() {
    const list = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => {
        const box = list.current;
        if (!box) {
            return;
        }
        let width = 0;
        const settle = () => {
            if (box.clientWidth !== width) {
                width = box.clientWidth;
                const text = Number.parseFloat(getComputedStyle(box).fontSize);
                for (const [shape, room] of Object.entries(roomsFor(text, shownOf(box)))) {
                    box.style.setProperty(`--room-${shape}`, `${room}px`);
                }
            }
            const typing = document.activeElement;
            if (typing instanceof HTMLInputElement && box.contains(typing)) {
                typing.scrollIntoView({ block: "nearest" });
            }
        };
        settle();
        const observer = new ResizeObserver(settle);
        observer.observe(box);
        return () => observer.disconnect();
    }, []);
    return list;
}

/** How much of the list in `box` shows with no keyboard open, as while the phone is turned. */
function shownOf(box: HTMLElement): number {
    const screens = box.closest(".phone")?.clientHeight ?? window.innerHeight;
    return box.clientHeight + document.documentElement.clientHeight - screens;
}

/** Entries under a heading; none at all where there are none, and once there, there to stay. */
function Group({ heading, entries }: { heading: string; entries: readonly Entry[] }): ReactNode {
    const id = useId();
    if (entries.length === 0) {
        return null;
    }
    return (
        <section className="phone-waiting-group" aria-labelledby={id}>
            <h2 id={id}>{heading}</h2>
            {entries.map((entry) => (
                <EntryDrawn key={`${entry.session.id} ${entry.shape}`} entry={entry} />
            ))}
        </section>
    );
}

function EntryDrawn({ entry }: { entry: Entry }) {
    const words = useWords();
    if (entry.shape !== "unread") {
        return <WaitingCard entry={entry} />;
    }
    if (entry.there === "gone") {
        return <GoneRow entry={entry} words={words} />;
    }
    const { session, there } = entry;
    return (
        <SessionRow
            session={session}
            place={placeSaid(entry, words)}
            asleep={there === "snoozed"}
        />
    );
}

/** The place of a session with an unread reply that is no longer open: there is nothing to press. */
function GoneRow({ entry, words }: { entry: Entry; words: Words }) {
    return (
        <div className="phone-row phone-session">
            <span className="phone-row-mark" />
            <span className="phone-row-text">
                <span className="phone-row-title">{entry.session.title || words.untitled}</span>
                <span className="phone-row-note">
                    <span>No longer open</span>
                </span>
            </span>
        </div>
    );
}
