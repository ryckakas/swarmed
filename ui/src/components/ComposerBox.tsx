import {
    type ClipboardEvent,
    type KeyboardEvent,
    type ReactNode,
    type Ref,
    type RefObject,
    useEffect,
    useImperativeHandle,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { api } from "../api";
import type { SlashCommand, Template } from "../api/types";
import type { DictationTarget } from "../dictation";
import {
    attachedDrawing,
    type Drawing,
    type DrawingSource,
    drawingWorktree,
    opened,
    pastedDrawing,
    readingFor,
} from "../drawing";
import { type Edit, editFor } from "../editing";
import { boxShortcut, matchHotkey } from "../hotkeys";
import type { PastedImage } from "../images";
import { keptImage } from "../keptImages";
import { signAt } from "../mentions";
import { isLargePaste, tokenFor, withToken } from "../pastes";
import { caretAfter, type Direction, recallDirection } from "../recall";
import type { Draft } from "../sending";
import {
    firstPlaceholder,
    kindLabel,
    slashMatches,
    slashQuery,
    stepActive,
    withCommand,
} from "../slash";
import { useStore } from "../store";
import { takesSuggestion } from "../suggestion";
import { usePastedImages } from "../usePastedImages";
import { useWords } from "../useWords";
import { DrawDialog } from "./DrawDialog";
import { FileChips } from "./FileChips";
import { GitHubMenu, useGitHubMenu } from "./GitHubMenu";
import { type MentionFrom, MentionMenu, useMentionMenu } from "./MentionMenu";
import { onMacOnly } from "./OnTheMac";
import { useVoiceInput, VoiceButton, type VoiceInput } from "./VoiceInput";

/** What the box's owner can do to it from outside it. */
export interface ComposerHandle {
    /**
     * Puts `text` in the box, as choosing a saved prompt from the `/` list does: the box takes
     * the keyboard, with `select` selected in it, such as the prompt's first place to fill in.
     */
    put(text: string, select: [number, number] | null): void;
}

interface Props {
    /** Where the box's owner finds what it can do to it from outside (`ComposerHandle`). */
    handle?: Ref<ComposerHandle>;
    value: string;
    onChange(value: string): void;
    onSend(): void;
    /** What the shortcut that sends now does: stops the agent and sends; Enter's send if absent. */
    onSendNow?: () => void;
    /** What the shortcut that sends later does: opens Send later; nothing if absent. */
    onSendLater?: (() => void) | undefined;
    /** Shown instead of Send while the agent works; also what Esc does. */
    onStop?: (() => void) | undefined;
    canSend: boolean;
    /** What the Send button is called to a screen reader, where it does more than send: Send if absent. */
    sendLabel?: string;
    placeholder: string;
    disabled?: boolean;
    autoFocus?: boolean;
    inputRef?: Ref<HTMLTextAreaElement>;
    /** The commands and skills suggested while a message starts with `/`. */
    commands?: SlashCommand[];
    /** The files the message points the agent at. */
    files: string[];
    onFiles(files: string[]): void;
    /** Images pasted into the message, kept in the draft until it goes. */
    images: PastedImage[];
    onImages(images: PastedImage[]): void;
    /** The session the message goes to, whose pasted images show as images; none for a new task. */
    sessionId?: number;
    /**
     * A drawing open on one of the message's images, kept in the draft. Where it can be set,
     * the box offers Draw on it on its images (`DrawDialog`).
     */
    drawing?: Drawing | undefined;
    onDrawing?: (drawing: Drawing | undefined) => void;
    /** The message the agent suggests next: shown in the empty box, and taken with Tab. */
    suggestion?: string | null;
    /** What sits under the text, left of the button: pickers or labels. */
    children?: ReactNode;
    /** What stands over the text, under the files: chips for what the message is for. */
    above?: ReactNode;
    /**
     * Brings back a message sent earlier, or goes on to a newer one, for ↑ at the very start
     * or ↓ at the very end: what the box holds then, or `null` to leave the key to move the caret.
     */
    onRecall?: (direction: Direction) => Draft | null;
    /** Where `@` finds sessions to mention; without it, `@` is only a character. */
    mentionFrom?: MentionFrom;
    /**
     * The repository whose pull requests and issues `#` offers; without one, as in a chat, `#`
     * is only a character.
     */
    githubFrom?: string | undefined;
    /**
     * The box voice input writes into: a session's or New task's, whose draft it edits. Without
     * one the box offers no voice input.
     */
    dictateInto?: DictationTarget;
}

/**
 * The message box: text that grows with what is typed, options below it, and one round button.
 * Voice input, where it is offered, writes into it as typing does, and never sends: sending
 * stops it, and what is sent is what the box showed.
 */
export function ComposerBox(props: Props) {
    const { value, onChange, onStop, canSend, placeholder, children } = props;
    const { files, onFiles, images, onImages } = props;
    const offered = value === "" && !props.disabled ? props.suggestion : null;
    const own = useRef<HTMLTextAreaElement>(null);
    // What to select once a kept prompt is in the box: its first place to fill in.
    const toSelect = useRef<[number, number] | null>(null);
    const templates = useStore((state) => state.templates);
    const changeTo = (text: string, select?: [number, number] | null) => {
        toSelect.current = select ?? null;
        onChange(text);
    };
    const menu = useSlashMenu(value, props.commands ?? [], templates, changeTo);
    useComposerHandle(props.handle, { own, value, changeTo });
    // Where the caret stands, which is where an `@` or `#` being typed ends, with the text it
    // was read in: a caret read in another session's text says nothing about this one.
    const [caret, setCaret] = useState<Caret | null>(null);
    const at = caret?.text === value ? caret.at : null;
    const { mentions, github } = useMentionLists(value, at, props, changeTo);
    const attach = useAttaching(files, onFiles);
    const takeImages = usePastedImages(images, onImages);
    const drawing = useDrawing(props);
    const voice = useVoiceInput(props.dictateInto, own, value);
    const sends = stoppingVoice(voice, canSend, props);

    // Grow with the text, up to the limit the stylesheet sets, then scroll.
    useFitOnResize(own);
    // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the text changes
    useLayoutEffect(() => {
        const element = own.current;
        if (element) {
            fitHeight(element);
        }
        if (element && toSelect.current) {
            element.setSelectionRange(...toSelect.current);
            setCaret({ text: element.value, at: toSelect.current[1] });
            toSelect.current = null;
        }
    }, [value]);

    const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        // Voice input first, which Esc stops before anything else it does; then the lists:
        // while one is open, ↑ and ↓ move in it.
        const recalling = { value, onRecall: props.onRecall, dismiss: menu.dismiss, toSelect };
        const lists = [
            voice.onKeyDown,
            menu.onKeyDown,
            mentions.onKeyDown,
            github.onKeyDown,
            (key: typeof event) => recalled(key, recalling),
        ];
        if (!lists.some((takes) => takes(event))) {
            typed(event, {
                value,
                offered,
                onChange,
                onSend: sends.send,
                onSendNow: sends.sendNow,
                onSendLater: sends.sendLater,
                onStop,
            });
        }
    };

    return (
        <form
            className="composer-box"
            onSubmit={(event) => {
                event.preventDefault();
                sends.send();
            }}
        >
            {menu.matches.length > 0 && (
                <ul className="slash-menu" aria-label="Commands">
                    {menu.matches.map((name, index) => (
                        <li key={name}>
                            <button
                                type="button"
                                className="slash-option"
                                aria-current={index === menu.active ? "true" : undefined}
                                // Keeps the text box focused, so typing carries on after the click.
                                onMouseDown={(event) => event.preventDefault()}
                                onClick={() => menu.choose(name)}
                            >
                                /{name}
                                {menu.kind(name) && (
                                    <span className="slash-kind">{menu.kind(name)}</span>
                                )}
                            </button>
                        </li>
                    ))}
                </ul>
            )}
            <MentionMenu menu={mentions} />
            <GitHubMenu menu={github} />
            <FileChips
                files={files}
                onRemove={(file) => onFiles(files.filter((other) => other !== file))}
                sessionId={props.sessionId}
                images={images}
                onRemoveImage={(image) => onImages(images.filter((other) => other !== image))}
                onDraw={drawing.start}
                worktree={drawing.worktree}
            />
            {drawing.dialog}
            {/* Takes no room while it holds nothing (`:empty`). */}
            <div className="composer-chips">{props.above}</div>
            <textarea
                ref={(element) => {
                    own.current = element;
                    assign(props.inputRef, element);
                }}
                aria-label="Message"
                rows={1}
                value={value}
                placeholder={offered || placeholder}
                disabled={props.disabled}
                // biome-ignore lint/a11y/noAutofocus: the screen exists to type into this box
                autoFocus={props.autoFocus}
                onChange={(event) => {
                    setCaret(caretIn(event.target));
                    voice.noteCaret(event.target);
                    onChange(event.target.value);
                }}
                onSelect={(event) => {
                    setCaret(caretIn(event.currentTarget));
                    voice.noteCaret(event.currentTarget);
                }}
                onPaste={(event) => onPaste(event, onChange, takeImages)}
                onKeyDown={onKeyDown}
            />
            <SuggestionHint shown={Boolean(offered)} />
            <div className="composer-row">
                <div className="composer-options">
                    <button
                        type="button"
                        className="icon-picker"
                        aria-label="Attach files"
                        title="Attach files: point the agent at files on this Mac. You can also drop them on the window."
                        onClick={attach}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            <path d="M8 3v10M3 8h10" />
                        </svg>
                    </button>
                    <VoiceButton voice={voice} />
                    {children}
                </div>
                <ActionButton onStop={onStop} canSend={canSend} label={props.sendLabel ?? "Send"} />
            </div>
        </form>
    );
}

/** The worktree of session `sessionId`'s task, whose images can be drawn on; none for none. */
/**
 * The image of an attached file to draw on, as a `data:` address: one pasted into the session
 * before, from its folder, or one of its task's worktree, which the core reads only from there.
 */
function readToDraw(sessionId: number | undefined, source: DrawingSource): Promise<string> {
    const reading = readingFor(source, sessionId);
    if (reading === null) {
        return Promise.reject(new Error("there is no file here to read"));
    }
    const { session, file, kept } = reading;
    return kept
        ? keptImage(session, file, api.sessionImage)
        : api.sessionWorktreeImage(session, file);
}

/**
 * Which box a drawing is open in: a session's, or New task's in one home, each of which keeps
 * a draft of its own. Another box's dialog never shows what this one read or drew.
 */
function boxOf({ dictateInto, sessionId }: Pick<Props, "dictateInto" | "sessionId">): string {
    if (dictateInto && "newTask" in dictateInto) {
        return `new task in ${dictateInto.newTask}`;
    }
    return `session ${sessionId ?? "none"}`;
}

/**
 * Draw on it, where the box's owner keeps a drawing in the draft: what a chip's button does,
 * which opens a drawing on its image, and the dialog while one is open. Attach puts the drawn
 * version among the draft's images (`attachedDrawing`) and closes the drawing.
 */
function useDrawing(props: Props) {
    const { drawing, onDrawing, sessionId, images, onImages } = props;
    const worktree = useStore((state) => drawingWorktree(state.projects, sessionId));
    if (onDrawing === undefined) {
        return { start: undefined, worktree, dialog: null };
    }
    const start = (source: DrawingSource) => {
        if ("file" in source) {
            onDrawing(opened(source, null));
            return;
        }
        const image = images.find((one) => one.key === source.pasted);
        if (image) {
            onDrawing(pastedDrawing(image));
        }
    };
    const dialog = drawing && (
        <DrawDialog
            key={boxOf(props)}
            drawing={drawing}
            onDrawing={onDrawing}
            read={(source) => readToDraw(sessionId, source)}
            onAttach={(drawn) => {
                onImages(attachedDrawing(images, drawing, drawn));
                onDrawing(undefined);
            }}
        />
    );
    return { start, worktree, dialog };
}

/**
 * What sends the draft, as Enter and Send do, now or later: each stops voice input in the box
 * first, so nothing heard after it goes is placed (`VoiceInput.sending`).
 */
function stoppingVoice(
    voice: VoiceInput,
    canSend: boolean,
    props: Pick<Props, "onSend" | "onSendNow" | "onSendLater">,
) {
    return {
        send: voice.sending(props.onSend, canSend),
        sendNow: voice.sending(props.onSendNow ?? props.onSend, canSend),
        sendLater: props.onSendLater && voice.sending(props.onSendLater, canSend),
    };
}

/** What the box's owner can do to it from outside (`ComposerHandle`), given what it holds. */
function useComposerHandle(
    handle: Ref<ComposerHandle> | undefined,
    box: {
        own: RefObject<HTMLTextAreaElement | null>;
        value: string;
        changeTo(text: string, select: [number, number] | null): void;
    },
) {
    useImperativeHandle(handle, () => ({
        put: (text, select) => {
            const element = box.own.current;
            element?.focus();
            if (text !== box.value) {
                box.changeTo(text, select);
            } else if (element && select) {
                // The same text draws nothing again, so what to select is selected here.
                element.setSelectionRange(...select);
            }
        },
    }));
}

/**
 * The lists of sessions for `@` and of pull requests and issues for `#`, for a caret at `at`:
 * only the list of the sign nearer the caret is given it, so that one opens at a time.
 */
function useMentionLists(
    value: string,
    at: number | null,
    from: Pick<Props, "mentionFrom" | "githubFrom">,
    changeTo: (text: string, select: [number, number]) => void,
) {
    const sign = at === null ? null : signAt(value, at);
    const mentions = useMentionMenu(value, sign === "@" ? at : null, from.mentionFrom, changeTo);
    // A window elsewhere is not served GitHub's lists: `#` there stays a sign.
    const hash = sign === "#" && !onMacOnly("project_github_items") ? at : null;
    const github = useGitHubMenu(value, hash, from.githubFrom, changeTo);
    return { mentions, github };
}

/** Where the caret stood in the box, and the text it stood in. */
interface Caret {
    text: string;
    at: number;
}

function caretIn(box: HTMLTextAreaElement): Caret {
    return { text: box.value, at: box.selectionStart };
}

/** What the box knows that bringing back a sent message needs. */
interface Recalling {
    value: string;
    onRecall: ((direction: Direction) => Draft | null) | undefined;
    /** Keeps the command list away from a text until it changes. */
    dismiss(text: string): void;
    /** Where to put the caret once the box shows the text it is given. */
    toSelect: RefObject<[number, number] | null>;
}

/** Takes ↑ or ↓ if it brings a sent message back; says whether it did. */
function recalled(event: KeyboardEvent<HTMLTextAreaElement>, recalling: Recalling): boolean {
    const { value, onRecall } = recalling;
    const box = event.currentTarget;
    const direction = recallDirection(event, value, box.selectionStart, box.selectionEnd);
    const shown = direction && onRecall && !event.nativeEvent.isComposing && onRecall(direction);
    if (!(direction && shown)) {
        return false;
    }
    event.preventDefault();
    // A message that starts with a command is not the start of a new one to complete.
    recalling.dismiss(shown.text);
    const caret = caretAfter(direction, shown.text);
    if (shown.text === value) {
        box.setSelectionRange(caret, caret);
    } else {
        recalling.toSelect.current = [caret, caret];
    }
    return true;
}

/** What the box and its owner make of a key the command list did not take. */
interface Typing {
    value: string;
    offered: string | null | undefined;
    onChange(value: string): void;
    onSend(): void;
    onSendNow(): void;
    onSendLater: (() => void) | undefined;
    onStop: (() => void) | undefined;
}

/**
 * The shortcuts that send what is typed, now or later: in the table with the rest, they act
 * here, where the text is (`boxShortcut`). Whether `event` was one of them, and acted on.
 */
function sentByShortcut(event: KeyboardEvent<HTMLTextAreaElement>, typing: Typing): boolean {
    const id = event.nativeEvent.isComposing ? null : matchHotkey(event);
    const act = boxShortcut(id, { sendNow: typing.onSendNow, sendLater: typing.onSendLater });
    if (act === null) {
        return false;
    }
    event.preventDefault();
    act();
    return true;
}

function typed(event: KeyboardEvent<HTMLTextAreaElement>, typing: Typing) {
    const { value, offered, onChange } = typing;
    if (takesSuggestion(event, value, offered)) {
        event.preventDefault();
        return onChange(offered);
    }
    const box = event.currentTarget;
    const edit = editFor(event, value, box.selectionStart, box.selectionEnd);
    if (edit) {
        event.preventDefault();
        return applyEdit(edit, box, onChange);
    }
    if (sentByShortcut(event, typing)) {
        return;
    }
    // Enter sends; Shift+Enter is a new line. Enter that confirms an IME candidate is neither.
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
        event.preventDefault();
        typing.onSend();
    } else if (event.key === "Escape") {
        typing.onStop?.();
    }
}

/** How to take the suggestion that stands in the empty box. */
function SuggestionHint({ shown }: { shown: boolean }) {
    return shown ? (
        <p className="composer-suggestion">
            <kbd>Tab</kbd> to use the suggestion
        </p>
    ) : null;
}

/** The round button: Stop while the agent works, Send otherwise. */
function ActionButton(props: {
    onStop: (() => void) | undefined;
    canSend: boolean;
    label: string;
}) {
    if (props.onStop) {
        return (
            <button type="button" className="round-button" aria-label="Stop" onClick={props.onStop}>
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <rect x="4.5" y="4.5" width="7" height="7" rx="1" />
                </svg>
            </button>
        );
    }
    return (
        <button
            type="submit"
            className="round-button round-button-send"
            aria-label={props.label}
            disabled={!props.canSend}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M8 12.5v-9M4 7.5l4-4 4 4" />
            </svg>
        </button>
    );
}

/** `files` with `added` at the end, each file once. */
export function withAdded(files: string[], added: string[]): string[] {
    return [...files, ...added.filter((file) => !files.includes(file))];
}

/**
 * Adding files to the message: returns what the "+" button does, which is to open the system's
 * file picker, and takes files dropped on the window while this box is on screen. Nothing is
 * read or copied: a file is attached by its path.
 */
function useAttaching(files: string[], onFiles: (files: string[]) => void) {
    // The latest list and setter, for the listener that outlives the render that made it.
    const latest = useRef({ files, onFiles });
    latest.current = { files, onFiles };
    const add = (added: string[]) => {
        const now = latest.current;
        now.onFiles(withAdded(now.files, added));
    };
    // biome-ignore lint/correctness/useExhaustiveDependencies: subscribed once, for as long as the box is shown
    useEffect(() => {
        const subscription = api.onFilesDropped(add);
        return () => void subscription.then((unsubscribe) => unsubscribe());
    }, []);
    return () => void api.pickFiles().then(add).catch(useStore.getState().report);
}

function applyEdit(edit: Edit, box: HTMLTextAreaElement, onChange: (value: string) => void) {
    if (edit.kind === "clear") {
        onChange("");
    } else if (edit.kind === "remove") {
        replaceIn(box, edit.start, edit.end, "", onChange);
    } else {
        box.setSelectionRange(edit.start, edit.end, edit.direction);
    }
}

/**
 * Puts `text` in place of what stands between `start` and `end` in the box, and the caret
 * after it once the box has been drawn again with its new text.
 */
function replaceIn(
    box: HTMLTextAreaElement,
    start: number,
    end: number,
    text: string,
    onChange: (value: string) => void,
) {
    const changed = withToken(box.value, start, end, text);
    onChange(changed.value);
    requestAnimationFrame(() => box.setSelectionRange(changed.caret, changed.caret));
}

/**
 * Images in a paste go into the draft as images, and the text beside them, if any, is pasted
 * as text. A large paste goes into the box as a short token that stands for it; the text itself
 * is sent with the message. Anything smaller is pasted as it always is.
 */
function onPaste(
    event: ClipboardEvent<HTMLTextAreaElement>,
    onChange: (value: string) => void,
    takeImages: (data: DataTransfer) => boolean,
) {
    const pasted = event.clipboardData.getData("text/plain");
    const images = takeImages(event.clipboardData);
    if (images && pasted === "") {
        event.preventDefault();
        return;
    }
    if (!isLargePaste(pasted)) {
        return;
    }
    event.preventDefault();
    const box = event.currentTarget;
    replaceIn(box, box.selectionStart, box.selectionEnd, tokenFor(pasted), onChange);
}

function assign<T>(ref: Ref<T> | undefined, value: T | null) {
    if (typeof ref === "function") {
        ref(value);
    } else if (ref) {
        ref.current = value;
    }
}

/**
 * The suggestions for a message that starts with `/`: which to show, which one the arrow keys
 * are on, and the keys the list takes for itself while it is open.
 */
function useSlashMenu(
    value: string,
    commands: SlashCommand[],
    templates: Template[],
    onChange: (value: string, select?: [number, number] | null) => void,
) {
    const words = useWords();
    const [active, setActive] = useState(0);
    // The text Esc was pressed on; the list stays away until the text changes.
    const [dismissed, setDismissed] = useState<string | null>(null);
    const query = dismissed === value ? null : slashQuery(value);
    const kept = new Map(templates.map((template) => [template.name, template]));
    // The user's own prompts stand beside the agent's commands; one of the same name wins.
    const names = commands.map((command) => command.name);
    const matches = query === null ? [] : slashMatches(query, [...kept.keys(), ...names]);
    const current = Math.min(active, Math.max(matches.length - 1, 0));
    const choose = (name: string) => {
        setActive(0);
        const text = kept.get(name)?.text;
        if (text === undefined) {
            onChange(withCommand(name));
        } else {
            onChange(text, firstPlaceholder(text));
        }
    };

    /** Handles the key if the list is open and it is one of the list's; says whether it did. */
    const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>): boolean => {
        const chosen = matches[current];
        if (chosen === undefined || event.nativeEvent.isComposing) {
            return false;
        }
        const actions = new Map<string, () => void>([
            ["ArrowDown", () => setActive(stepActive(current, 1, matches.length))],
            ["ArrowUp", () => setActive(stepActive(current, -1, matches.length))],
            ["Enter", () => choose(chosen)],
            ["Tab", () => choose(chosen)],
            ["Escape", () => setDismissed(value)],
        ]);
        const action = actions.get(event.key);
        if (!action || event.shiftKey) {
            return false;
        }
        event.preventDefault();
        action();
        return true;
    };
    return {
        matches,
        active: current,
        choose,
        onKeyDown,
        /** Keeps the list away from `text` until the text changes, as Esc does. */
        dismiss: setDismissed,
        /**
         * What the list says beside a name: the label of the user's own prompt, that it is the
         * user's own when it has none, or what Swarmed does.
         */
        kind: (name: string) => {
            const own = kept.get(name);
            if (own === undefined) {
                return kindLabel(commands.find((command) => command.name === name));
            }
            return own.label.trim() || `your ${words.terms.prompt}`;
        },
    };
}

/**
 * Sizes the message box to what it holds, up to the limit the stylesheet sets. It is measured
 * at its least height, while what holds it keeps its own: a box shorter for that moment gave
 * the transcript above it more room, which scrolled one at its bottom up by as much, and it
 * stopped following the reply as the user typed (`useScrollSpot`).
 */
function fitHeight(element: HTMLTextAreaElement) {
    const holder = element.parentElement;
    if (!holder) {
        return;
    }
    const held = holder.style.minHeight;
    holder.style.minHeight = `${holder.getBoundingClientRect().height}px`;
    element.style.height = "auto";
    element.style.height = `${element.scrollHeight}px`;
    holder.style.minHeight = held;
}

/**
 * Sizes the message box again as it is drawn wider or narrower, as a pane of split view is when
 * the panes are arranged anew: what it holds, or its placeholder, wraps on other lines there.
 * Only a change of width counts, so that the height it sets does not call it again.
 */
function useFitOnResize(own: RefObject<HTMLTextAreaElement | null>) {
    useEffect(() => {
        const element = own.current;
        if (!element) {
            return;
        }
        // Unknown until the observer first reports, which it does as it starts.
        let width: number | null = null;
        const observer = new ResizeObserver((entries) => {
            const now = entries[0]?.contentBoxSize[0]?.inlineSize ?? null;
            if (now !== width) {
                width = now;
                fitHeight(element);
            }
        });
        observer.observe(element);
        return () => observer.disconnect();
    }, [own]);
}
