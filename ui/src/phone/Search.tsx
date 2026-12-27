import {
    type ComponentProps,
    type ReactNode,
    type RefObject,
    useContext,
    useId,
    useLayoutEffect,
    useRef,
} from "react";
import type { Session } from "../api/types";
import { CloseIcon } from "../components/IconButton";
import { Incubating } from "../components/Incubating";
import { HostAway, NeedsHost, useHostOff } from "../components/NeedsHost";
import { SafePresses } from "../components/SafePresses";
import { Skeleton } from "../components/Skeleton";
import { StatusMark, useStatusParts } from "../components/StatusMark";
import { RepositoryIcon, TaskIcon } from "../components/TreeParts";
import { TryAgain } from "../components/TryAgain";
import { standing } from "../deciding";
import { NOTHING_IN_BACKGROUND, statusPartsSaid } from "../inBackground";
import { FIRST_HELD, NOTHING_FOUND } from "../palette";
import {
    asksTheMac,
    listedKeys,
    moreNamed,
    movedParts,
    namedResults,
    type Result,
    resultLines,
    type SearchStanding,
    saidResults,
} from "../searching";
import { skeletonWidth } from "../skeleton";
import { snoozed } from "../snooze";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { type StatusKind, statusKind } from "../wording";
import { SEARCH, useInFront } from "./inFront";
import { keepFocus } from "./keepFocus";
import { Menu } from "./Menu";
import { OnceRead } from "./Opening";
import { goFrom } from "./searchGoing";
import { useHold, useMovedBy, useStopsOnly } from "./useHold";
import { useSearched } from "./useSearched";
import "./search.css";

/**
 * Finds a repository, a task or a session by what it is called, and under those the sessions in
 * which the words were said, closed ones included: what the window has in its palette and its
 * search. The field stands in the head, so that what was found has the room beside the keyboard.
 *
 * What was found stays while a conversation is open over it, and the words and the last answer are
 * in the store, so that both are there again after another tab.
 */
export function Search() {
    useInFront(SEARCH);
    return (
        <main className="phone-screen">
            <header className="phone-head phone-search-head">
                <h1 className="unseen">Search</h1>
                <Field />
                <Menu />
            </header>
            <OnceRead>
                <Results />
            </OnceRead>
        </main>
    );
}

/** The words to search for. The keyboard comes only once the field is tapped, and Enter puts it away. */
function Field() {
    const text = useStore((state) => state.searchWords);
    const setText = useStore((state) => state.setSearchWords);
    const field = useRef<HTMLInputElement>(null);
    const clear = () => {
        setText("");
        field.current?.focus();
    };
    return (
        <div className="phone-search-field">
            <input
                ref={field}
                type="search"
                enterKeyHint="search"
                aria-label="Search by name, or by what was said"
                placeholder="A name, or what was said"
                autoComplete="off"
                autoCapitalize="off"
                autoCorrect="off"
                spellCheck={false}
                value={text}
                onChange={(event) => setText(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                        event.currentTarget.blur();
                    }
                }}
            />
            {text !== "" && (
                <button
                    type="button"
                    className="phone-icon-button"
                    aria-label="Clear"
                    onMouseDown={keepFocus}
                    onClick={clear}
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
 * The two parts, each in `SafePresses` of its own: what was said joins under the names, which stay
 * where they are and can be pressed all the while.
 */
function Results() {
    const { words, shown, stands, tryAgain } = useSearched();
    const around = {
        projects: useStore((state) => state.projects),
        now: useStore((state) => state.snoozeNow),
        words: useWords(),
    };
    const named = shown && namedResults(shown, around);
    const said = shown?.said ? saidResults(shown, around) : null;
    const moved = movedParts(shown, named ?? [], said ?? [], stands);
    const box = useRef<HTMLDivElement>(null);
    useStopsOnly(box);
    useMovedBy(`${shown?.words}\n${listedKeys(named ?? [])}`);
    useAtTop(box, shown?.words);
    if (words === "") {
        const { repositories, tasks } = around.words.terms;
        return (
            <div className="phone-scroll" ref={box}>
                <p className="phone-nothing">
                    Finds {repositories}, {tasks} and {around.words.sessions} by name, and what was
                    said in any of them, closed ones too.
                </p>
            </div>
        );
    }
    return (
        <div className="phone-scroll" ref={box}>
            <SafePresses moved={moved.names}>
                <Part
                    heading="By name"
                    stands={stands.names}
                    results={named}
                    none={`${NOTHING_FOUND}.`}
                    onTry={tryAgain}
                >
                    {shown && moreNamed(shown) && (
                        <p className="phone-line">More have such a name: type more of it.</p>
                    )}
                </Part>
            </SafePresses>
            {stands.said && (
                <SafePresses moved={moved.said}>
                    <Part
                        heading="Said in conversations"
                        stands={stands.said}
                        results={said}
                        none="Nobody said that."
                        onTry={tryAgain}
                    />
                </SafePresses>
            )}
        </div>
    );
}

/** Shows what is in `box` from its start each time it is for other `words`. */
function useAtTop(box: RefObject<HTMLElement | null>, words: string | undefined) {
    // biome-ignore lint/correctness/useExhaustiveDependencies: anew whenever the words change
    useLayoutEffect(() => {
        if (box.current) {
            box.current.scrollTop = 0;
        }
    }, [box, words]);
}

/** What a part's head says beside its name. */
const STANDS: Record<SearchStanding, string> = {
    known: "",
    asking: "Searching…",
    failed: "Could not search",
    waits: "Waits for the Mac",
};

/** The room of a line that says nothing now, so that what stands under it does not move up. */
const HELD_LINE = "\u00a0";

interface PartProps {
    heading: string;
    stands: SearchStanding;
    /** `null` while there are none to show, not even for older words. */
    results: Result[] | null;
    /** What is said where nothing was found. */
    none: string;
    onTry(): void;
    children?: ReactNode;
}

/**
 * One part under its heading, which also says how it stands, at the same height whatever that is.
 * Results that are not there yet have their room held only while they are being asked for.
 */
function Part({ heading, stands: now, results, none, onTry, children }: PartProps) {
    const id = useId();
    // As everywhere, nothing is said of a link that is only being looked at.
    const away = useContext(HostAway);
    const stands = now === "waits" && !away ? "asking" : now;
    return (
        <section aria-labelledby={id} aria-busy={stands === "asking"}>
            <div className="phone-search-part">
                <h2 id={id}>{heading}</h2>
                <span role="status">{STANDS[stands]}</span>
                {stands === "failed" && (
                    <NeedsHost>
                        <TryAgain trying={false} onTry={onTry} />
                    </NeedsHost>
                )}
            </div>
            {results?.length === 0 && (
                <p className="phone-line">
                    {stands === "known" || stands === "asking" ? none : HELD_LINE}
                </p>
            )}
            {results !== null && (
                <ul className="phone-sessions">
                    {results.map((result) => (
                        <li key={result.key}>
                            <Row result={result} />
                        </li>
                    ))}
                </ul>
            )}
            {results === null && stands === "asking" && <HeldRows />}
            {results === null && stands === "waits" && (
                <p className="phone-line">
                    Not searched yet. It is once the Mac can be reached again.
                </p>
            )}
            {children}
        </section>
    );
}

/** The room of the first results while they are asked for. */
function HeldRows() {
    return Array.from({ length: FIRST_HELD }, (_, at) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: the rows are alike and never move.
        <div key={at} className="phone-row phone-session phone-found" aria-hidden="true">
            <span className="phone-row-mark" />
            <span className="phone-row-text">
                <span className="phone-row-title">
                    <Skeleton width={skeletonWidth(at, 45, 12)} />
                </span>
                <span className="phone-row-note">
                    <Skeleton width={skeletonWidth(at, 35, 9)} />
                </span>
                <span className="phone-row-note">
                    <Skeleton width={skeletonWidth(at, 60, 10)} />
                </span>
            </span>
        </div>
    ));
}

/**
 * One result, a button as a whole. It is off without the Mac only where that has to reopen it or
 * bring it back first: any other opens, and says itself what it could not load.
 */
function Row({ result }: { result: Result }) {
    const { key, title, step, session, icon } = result;
    const off = useHostOff() && asksTheMac(step);
    const away = useContext(HostAway);
    const going = useStore((state) => state.phoneSearch.going === key);
    const askToTidy = useStore((state) => state.askToTidy);
    const hold = useHold(session && (() => askToTidy({ open: session.id })));
    const [first, last] = resultLines(result, { going, away });
    const status = useStatus(session);
    return (
        <button
            type="button"
            className="phone-row phone-session phone-found"
            data-status={status?.kind}
            disabled={off}
            aria-busy={going}
            onClick={() => void goFrom(key, step)}
            {...hold}
        >
            <span className="phone-row-mark" aria-hidden="true">
                <Mark icon={icon} status={status} going={going} />
            </span>
            <span className="phone-row-text">
                <span className="phone-row-title">{title}</span>
                <span className="phone-row-note">
                    {status && <span className="phone-status">{status.label}</span>}
                    <span>{first}</span>
                </span>
                <span className="phone-row-note">
                    <span>{last}</span>
                </span>
            </span>
        </button>
    );
}

/** How an open session is doing, for its mark and in the same words beside it. */
interface Status extends ComponentProps<typeof StatusMark> {
    kind: StatusKind;
    label: string;
}

/** How `session` is doing, as its row in the list of tasks has it; `null` for none. */
function useStatus(session: Session | null): Status | null {
    const now = useStore((state) => state.snoozeNow);
    // Asleep, it does not ask to be read.
    const unread = session?.unread === true && !snoozed(session, now);
    const status = session ? standing(session) : "idle";
    const background = session?.background ?? NOTHING_IN_BACKGROUND;
    const label = statusPartsSaid(useStatusParts(status, unread, background));
    return session && { status, unread, background, label, kind: statusKind(status, unread) };
}

interface MarkProps {
    icon: Result["icon"];
    status: Status | null;
    /** Whether the Mac is at what it was asked to do first. */
    going: boolean;
}

/** What stands at a row's start: how its session is doing, or what else it is. */
function Mark({ icon, status, going }: MarkProps) {
    if (going) {
        return <Incubating />;
    }
    if (status) {
        const { kind: _, ...mark } = status;
        return <StatusMark {...mark} />;
    }
    if (icon === null) {
        return null;
    }
    const repository = icon.of === "project" && icon.kind === "repository";
    return repository ? <RepositoryIcon /> : <TaskIcon kind={icon.kind} />;
}
