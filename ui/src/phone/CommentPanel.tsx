import { type MouseEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useClosedByBack } from "../back";
import { NEWER } from "../components/DiffRows";
import { fitHeight, useFitOnResize } from "../components/fitHeight";
import { boxHolds } from "../review";
import { lineSaid, type Neighbours, type Picked, pickedKey, type WrittenOn } from "./picked";
import { useFocusBack } from "./useFocusBack";

interface Props {
    /** The line the comment is on, and what is known of it. */
    on: WrittenOn;
    beside: Neighbours;
    /** Whether the diff was read and does not have the line. */
    gone: boolean;
    /** Whether the file may have changed since what is shown was read. */
    newer: boolean;
    /** Has the comment say what was typed, with every letter: emptied, it is no comment. */
    onSay(text: string): void;
    onPick(line: Picked): void;
    /** Closes it. The comment is kept already. */
    onClose(): void;
}

/**
 * Where a comment is written, at the foot of the file, in the place of what sends them. It names
 * the line before anything can be typed, as a finger may have hit the one beside it, and the
 * keyboard opens only once the field is touched. It stays one layer for Back as another line is
 * picked. Nothing in it is ever off for want of the Mac: what is typed is kept here.
 */
export function CommentPanel({ on, beside, gone, newer, onSay, onPick, onClose }: Props) {
    const { path, picked, line, was } = on;
    useClosedByBack(onClose);
    useFocusBack();
    const said = was?.text ?? "";
    return (
        <form
            className="phone-comment"
            aria-label="Comment on a line"
            onSubmit={(event) => {
                event.preventDefault();
                onClose();
            }}
        >
            <p className="phone-comment-line" aria-live="polite">
                <strong>{lineSaid(picked, line)}</strong>{" "}
                <code>{picked.code.trim() || "(empty)"}</code>
            </p>
            {/* Its room is there from the start, so that nothing moves as it is said. */}
            <p className="phone-comment-note" role="status">
                {gone ? "This line is not in what is shown now." : newer && NEWER}
            </p>
            <Words line={pickedKey(path, picked)} said={said} onSay={onSay} onClose={onClose} />
            <div className="phone-comment-acts">
                {/* Off once there are words, which so never go to another line. */}
                <Beside
                    label="Line before"
                    line={said === "" ? beside.before : null}
                    {...{ onPick }}
                />
                <Beside
                    label="Line after"
                    line={said === "" ? beside.after : null}
                    {...{ onPick }}
                />
                <button type="submit" className="button">
                    Done
                </button>
            </div>
        </form>
    );
}

/** Leaves the focus in the field as a button is pressed: the keyboard stays, and nothing moves. */
function keepFocus(event: MouseEvent) {
    event.preventDefault();
}

/** Goes to the line beside the one picked, for a finger that missed it. */
function Beside(props: { label: string; line: Picked | null; onPick(line: Picked): void }) {
    const { label, line, onPick } = props;
    return (
        <button
            type="button"
            className="button"
            disabled={line === null}
            onMouseDown={keepFocus}
            onClick={() => line !== null && onPick(line)}
        >
            {label}
        </button>
    );
}

interface WordsProps {
    /** What the line is known by: the field stays, and holds that line's own words. */
    line: string;
    said: string;
    onSay(text: string): void;
    onClose(): void;
}

/** The comment's own words. The panel closes once they were sent or dropped from elsewhere. */
function Words({ line, said, onSay, onClose }: WordsProps) {
    const [typed, setTyped] = useState({ line, text: said });
    if (typed.line !== line) {
        setTyped({ line, text: said });
    }
    const { text, gone } = boxHolds(said, typed.line === line ? typed.text : said);
    const field = useRef<HTMLTextAreaElement>(null);
    useFitOnResize(field);
    // biome-ignore lint/correctness/useExhaustiveDependencies: as high as what it holds by now
    useLayoutEffect(() => {
        if (field.current !== null) {
            fitHeight(field.current);
        }
    }, [text]);
    useEffect(() => {
        if (gone) {
            onClose();
        }
    }, [gone, onClose]);
    return (
        <div className="phone-comment-words">
            <textarea
                ref={field}
                aria-label="Comment"
                placeholder="What should change here?"
                rows={1}
                value={text}
                onChange={(event) => {
                    setTyped({ line, text: event.target.value });
                    onSay(event.target.value);
                }}
            />
        </div>
    );
}
