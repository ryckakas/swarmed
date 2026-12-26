import {
    type CSSProperties,
    memo,
    type ReactNode,
    type RefObject,
    useCallback,
    useLayoutEffect,
    useMemo,
    useRef,
} from "react";
import { SafePresses } from "../components/SafePresses";
import type { DiffLine } from "../diff";
import type { ReviewComment } from "../review";
import { type Picked, pickedFrom, type Rows, rowKept, rowOf, shownWhole } from "./picked";
import { useStopsOnly } from "./useHold";

const SIGN = { added: "+", removed: "−", context: " " } as const;

/** How far a box is scrolled, down and to the right. */
export interface Place {
    top: number;
    left: number;
}

interface Props {
    rows: Rows;
    /** The line a comment is written on; `null` for none. */
    picked: Picked | null;
    comments: readonly ReviewComment[];
    /** A line was tapped. It is to stay the same function: every line is drawn with it. */
    onPick(line: Picked): void;
    /** Where the file was left; nothing the first time it is opened. */
    left: Place | undefined;
    /** Told where it is, as it goes. */
    onLeft(place: Place): void;
    /** Shows the newer diff that was read (`useShownDiff`); `null` while there is none. */
    onTake: (() => void) | null;
    /** What is said above the lines. */
    children: ReactNode;
    /** What is said under them. */
    after: ReactNode;
}

/**
 * The lines of a file's diff in the one box that scrolls, both ways: the numbers stay at its left
 * edge, and the page around it never moves. A line is picked by a tap on any part of its row. Its
 * comment is written at the foot (`CommentPanel`) and only marked here, as one drawn between the
 * lines would move them.
 *
 * What scrolls it is a finger alone, and once more itself: to where it was left, to the line
 * picked, and to the line the reader was at as a newer diff is shown.
 */
export function FileLines(props: Props) {
    const { rows, picked, comments, onPick, left, onLeft, onTake, children, after } = props;
    const box = useRef<HTMLDivElement>(null);
    const row = picked && rowOf(rows, picked);
    useStopsOnly(box);
    usePlace(box, left, onLeft);
    const keepPlace = usePlaceKept(box, rows.lines);
    useInView(box, row);
    // In words, so that a comment that only changes its own draws no line again.
    const commented = comments
        .map((one) => rowOf(rows, one))
        .filter((one) => one !== null)
        .join(" ");
    const digits = useMemo(() => digitsOf(rows.lines), [rows]);
    return (
        <div className="phone-file-room">
            <div ref={box} className="phone-file-box">
                {children}
                <Lines
                    lines={rows.lines}
                    picked={row}
                    commented={commented}
                    digits={digits}
                    onPick={onPick}
                />
                {after}
            </div>
            {/* There from the start, so that a screen reader tells what comes into it. */}
            <div className="phone-file-offer" role="status">
                {onTake !== null && (
                    <SafePresses>
                        <button
                            type="button"
                            className="button"
                            onClick={() => {
                                keepPlace();
                                onTake();
                            }}
                        >
                            Changed since. Show it now
                        </button>
                    </SafePresses>
                )}
            </div>
        </div>
    );
}

/** The element of row `at` in `box`. */
function rowIn(box: HTMLElement, at: number): Element | undefined {
    return box.querySelector(".diff-lines")?.children[at];
}

/** How far below the top of what `box` shows the top of `element` is. */
function below(box: HTMLElement, element: Element): number {
    return element.getBoundingClientRect().top - box.getBoundingClientRect().top;
}

/** Takes the box up where it was left, and says where that is once it goes. */
function usePlace(
    box: RefObject<HTMLDivElement | null>,
    left: Place | undefined,
    onLeft: (place: Place) => void,
) {
    const at = useRef(left);
    const told = useRef(onLeft);
    useLayoutEffect(() => {
        told.current = onLeft;
    });
    useLayoutEffect(() => {
        const element = box.current;
        if (element === null) {
            return;
        }
        element.scrollTo(at.current ?? { top: 0, left: 0 });
        return () => {
            at.current = { top: element.scrollTop, left: element.scrollLeft };
            told.current(at.current);
        };
    }, [box]);
}

/**
 * Has the line at the top of the box stay there as other `lines` come into it (`rowKept`). What it
 * returns notes which that is, and is called before they do.
 */
function usePlaceKept(box: RefObject<HTMLDivElement | null>, lines: readonly DiffLine[]) {
    const noted = useRef<{ lines: readonly DiffLine[]; row: number; below: number } | null>(null);
    useLayoutEffect(() => {
        const was = noted.current;
        const element = box.current;
        if (was === null || was.lines === lines || element === null) {
            return;
        }
        noted.current = null;
        const row = rowIn(element, rowKept(was.lines, was.row, lines));
        if (row !== undefined) {
            element.scrollTop += below(element, row) - was.below;
        }
    }, [box, lines]);
    return () => {
        const element = box.current;
        const drawn = Array.from(element?.querySelector(".diff-lines")?.children ?? []);
        const row = drawn.findIndex(
            (one) => element !== null && below(element, one) + one.clientHeight > 0,
        );
        const first = drawn[row];
        if (element !== null && first !== undefined) {
            noted.current = { lines, row, below: below(element, first) };
        }
    };
}

/**
 * Keeps row `at` in view: as it is picked, and as the box gets lower, for the panel its comment is
 * written in, for the on-screen keyboard, or as the words in it grow. At once, as a box that still
 * glides would take the next tap for one that stops it.
 */
function useInView(box: RefObject<HTMLDivElement | null>, at: number | null) {
    useLayoutEffect(() => {
        const element = box.current;
        const row = element && at !== null ? rowIn(element, at) : undefined;
        if (element === null || row === undefined) {
            return;
        }
        const show = () => {
            // With no room left at all it stays where it is, and is shown once there is some.
            if (element.clientHeight > 0) {
                const top = element.scrollTop;
                const place = { top: top + below(element, row), height: row.clientHeight };
                element.scrollTop = shownWhole({ top, height: element.clientHeight }, place);
            }
        };
        show();
        const observer = new ResizeObserver(show);
        observer.observe(element);
        return () => observer.disconnect();
    }, [box, at]);
}

/** How many digits the highest number of `lines` has. */
function digitsOf(lines: readonly DiffLine[]): number {
    const highest = lines.reduce((most, line) => Math.max(most, numberOf(line) ?? 0), 0);
    return String(highest).length;
}

function numberOf(line: DiffLine): number | null {
    return pickedFrom(line)?.line ?? null;
}

interface LinesProps {
    lines: readonly DiffLine[];
    /** The row picked. */
    picked: number | null;
    /** The rows with a comment on them, one after the other. */
    commented: string;
    digits: number;
    onPick(line: Picked): void;
}

/** All rows. Not drawn again while someone types: nothing of what is typed shows here. */
const Lines = memo(function Lines({ lines, picked, commented, digits, onPick }: LinesProps) {
    const marked = new Set(commented.split(" ").filter(Boolean).map(Number));
    return (
        <div className="diff-lines" style={{ "--digits": digits } as CSSProperties}>
            {lines.map((line, row) => (
                <Row
                    // biome-ignore lint/suspicious/noArrayIndexKey: a row is known by where it stands
                    key={row}
                    line={line}
                    picked={row === picked}
                    commented={marked.has(row)}
                    onPick={onPick}
                />
            ))}
        </div>
    );
});

interface RowProps {
    line: DiffLine;
    picked: boolean;
    commented: boolean;
    onPick(line: Picked): void;
}

/** One row: a line of code to be picked, or what git says between them. */
const Row = memo(function Row({ line, picked, commented, onPick }: RowProps) {
    const pick = useCallback(() => {
        const place = pickedFrom(line);
        if (place !== null) {
            onPick(place);
        }
    }, [line, onPick]);
    if (line.kind === "hunk" || line.kind === "note") {
        return <p className={`phone-file-said diff-${line.kind}`}>{line.text || "⋯"}</p>;
    }
    return (
        <button
            type="button"
            className={`phone-file-line diff-${line.kind}`}
            aria-pressed={picked}
            data-commented={commented}
            onClick={pick}
        >
            <span className="phone-file-line-at">
                {numberOf(line)}
                <span className="phone-file-line-sign">{SIGN[line.kind]}</span>
            </span>
            <span className="diff-text">{line.text}</span>
            {commented && <span className="unseen">(commented)</span>}
        </button>
    );
});
