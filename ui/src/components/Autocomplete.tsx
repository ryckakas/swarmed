import {
    type CSSProperties,
    Fragment,
    type KeyboardEvent,
    type ReactNode,
    type RefObject,
    useId,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import {
    type Box,
    boundsWithin,
    type Choice,
    choiceRuns,
    foundCount,
    type HintPlacement,
    hintPlacement,
    type KeyAction,
    keyAction,
    labelParts,
    type MovedTo,
    movedActive,
    nothingFound,
    type Placement,
    placementFor,
    scrollShowing,
    shownChoices,
    shownLabel,
    startingActive,
    startsFolded,
} from "../autocomplete";

/** What the list says where it has nothing to offer: never a choice. */
export interface AutocompleteSays {
    /** While the choices are still being read. */
    loading: string;
    /** When what is typed finds nothing. */
    none: string;
}

const SAYS: AutocompleteSays = { loading: "Loading…", none: "Nothing matches" };

export interface AutocompleteProps {
    /** What is chosen, as its accessible name: "Branch". */
    label: string;
    /** The value chosen, which only the caller changes. */
    value: string;
    /** Given a choice's value once one is chosen, by Enter or a click; never while typing. */
    onChange(value: string): void;
    /** What can be chosen, each with its value and label, in the order shown. */
    choices: Choice[];
    /** Whether more choices are still being read: the list says so, under those there are. */
    loading?: boolean;
    /** Called each time the list opens: to read the choices then, rather than before. */
    onOpen?(): void;
    /**
     * What the list says under its choices where it says nothing else: why there are none,
     * say. Never a choice.
     */
    note?: string;
    /** What the empty search box says. */
    placeholder?: string;
    says?: AutocompleteSays;
    /** What the closed chip shows in place of the choice's label, such as `PickerFace`. */
    face?: ReactNode;
    /**
     * What the chip says under the pointer in place of the choice's label, such as the whole of
     * a name its face cuts short. A native tooltip: laid over the page, it moves nothing.
     */
    title?: string;
    /**
     * Whether what the chip shows is no choice, such as "Also run on…", which adds one and
     * stays as it is: drawn dashed and quieter, as `Picker`'s `unset` is.
     */
    unset?: boolean;
    /**
     * The groups (`Choice`'s `group`) that start folded, each one row that opens it in its
     * place, unless it holds the choice; typing searches them all the same.
     */
    folded?: string[];
    /** A class for the chip, for what kind of choice it is, as `Picker`'s `className`. */
    className?: string;
}

/**
 * A choice among many, found by typing (`autocomplete.ts`): a chip like the other menus that
 * shows what is chosen, and, pressed or with ↓, a box to type in over a list of what matches.
 * ↑ and ↓ move in the list, Enter or a click chooses, and Esc or leaving it closes it with the
 * choice as it was. The list lies over what is around it, so nothing moves when it opens. It
 * knows nothing of what it chooses: the caller hands it the choices and hears which is taken.
 * Kept on an empty value no choice has, with a face of its own, it adds rather than chooses:
 * each choice taken is the caller's to keep, and the chip stays as it was (`VariantPicker`).
 * Its list then opens on no choice, so Enter takes none until an arrow or typing picks one.
 * Its caller may read the choices only as it opens (`onOpen`), and say meanwhile that they are
 * being read (`loading`), as the merge dialog's reviewers are. Choices in groups are each under
 * their group's heading, and a group may start folded (`folded`). A choice's `hint` is laid
 * over the list once the pointer or an arrow is on it, never taking room (`ChoiceHint`).
 */
export function Autocomplete(props: AutocompleteProps) {
    const chip = useRef<HTMLButtonElement>(null);
    const { open, show, close } = useOpen(chip, props.onOpen);
    const shown = shownLabel(props.choices, props.value);
    const choose = (choice: Choice) => {
        close(true);
        if (choice.value !== props.value) {
            props.onChange(choice.value);
        }
    };
    return (
        <span className="autocomplete">
            <button
                ref={chip}
                type="button"
                className={`picker autocomplete-chip${props.className ? ` ${props.className}` : ""}`}
                aria-haspopup="listbox"
                aria-expanded={open}
                // Kept on nothing, as where it only adds, it is named by its label alone.
                aria-label={shown ? `${props.label}: ${shown}` : props.label}
                title={props.title ?? (shown || props.label)}
                data-unset={props.unset || undefined}
                // Pressed while open, the list closes here: it must not close on losing the
                // keyboard first, and open again with the click.
                onMouseDown={(event) => open && event.preventDefault()}
                // Closed from here, it hands the keyboard back as Esc does: the box that had it goes.
                onClick={() => (open ? close(true) : show())}
                onKeyDown={(event) => {
                    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                        event.preventDefault();
                        show();
                    }
                }}
            >
                {props.face ?? shown}
            </button>
            {open && <ChoiceList {...props} chip={chip} onChoose={choose} onClose={close} />}
        </span>
    );
}

/**
 * Whether the list is open, and opening and closing it: opening tells the caller once
 * (`onOpen`), and closing may hand the keyboard back to the chip.
 */
function useOpen(chip: RefObject<HTMLButtonElement | null>, onOpen?: () => void) {
    const [open, setOpen] = useState(false);
    const show = () => {
        if (!open) {
            setOpen(true);
            onOpen?.();
        }
    };
    const close = (refocus: boolean) => {
        setOpen(false);
        if (refocus) {
            chip.current?.focus();
        }
    };
    return { open, show, close };
}

interface ChoiceListProps extends AutocompleteProps {
    chip: RefObject<HTMLButtonElement | null>;
    onChoose(choice: Choice): void;
    onClose(refocus: boolean): void;
}

/**
 * The open list: the box to type in, what matches, and what it says when that is nothing.
 * Made anew each time it opens, so it opens with nothing typed, on the choice if one has it,
 * and with the groups folded that start so.
 */
function ChoiceList(props: ChoiceListProps) {
    const { value, onChoose, onClose } = props;
    const finding = useFinding(props.choices, value, props.folded);
    const { query, matches, active, setActive, type } = finding;
    const id = useId();
    const box = useRef<HTMLDivElement>(null);
    const search = useRef<HTMLInputElement>(null);
    const list = useRef<HTMLDivElement>(null);
    const placement = usePlacement(props.chip, box);
    // Nothing but the list is ever scrolled: drawn before it is placed, it may reach past the
    // window, which the page would scroll to show.
    useLayoutEffect(() => search.current?.focus({ preventScroll: true }), []);
    useInSight(list, `${id}-${active}`, query, placement);
    const [scrolled, setScrolled] = useState(0);
    const hint = finding.pointed ? (matches[active]?.hint ?? null) : null;
    const hintAt = useHintAt({ box, list, option: `${id}-${active}`, hint }, placement, scrolled);
    // A folded group's row opens it in its place, and the arrows stay there, on its first.
    const take = (choice: Choice, index: number) =>
        choice.opens === undefined ? onChoose(choice) : finding.unfold(choice.opens, index);

    const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        const action = event.nativeEvent.isComposing ? null : keyAction(event.key, matches, active);
        if (action) {
            // Enter goes no further, to send the form the box is in; Esc no further, to
            // whatever else it closes or stops.
            event.preventDefault();
            event.stopPropagation();
            act(action, { setActive, onChoose: (choice) => take(choice, active), onClose });
        }
    };

    return (
        // biome-ignore lint/a11y/noStaticElementInteractions: the search box has the keyboard, and keeps it here
        <div
            ref={box}
            className="autocomplete-popup"
            data-above={placement?.above}
            data-end={placement?.alignEnd}
            style={placement ? ({ "--room": `${placement.room}px` } as CSSProperties) : undefined}
            // A click anywhere in it but the box keeps the keyboard in the box, so the list
            // does not close under the pointer before the click lands.
            onMouseDown={(event) => event.target !== search.current && event.preventDefault()}
            onBlur={(event) => {
                if (!event.currentTarget.contains(event.relatedTarget)) {
                    onClose(false);
                }
            }}
        >
            <input
                ref={search}
                className="autocomplete-search"
                type="text"
                role="combobox"
                aria-label={props.label}
                aria-expanded="true"
                aria-controls={`${id}-list`}
                aria-autocomplete="list"
                aria-activedescendant={active >= 0 ? `${id}-${active}` : undefined}
                autoComplete="off"
                autoCapitalize="off"
                autoCorrect="off"
                spellCheck={false}
                placeholder={props.placeholder}
                value={query}
                onChange={(event) => type(event.target.value)}
                onKeyDown={onKeyDown}
            />
            <div
                ref={list}
                id={`${id}-list`}
                className="autocomplete-list"
                role="listbox"
                onScroll={() => setScrolled((count) => count + 1)}
            >
                <ChoiceRows
                    id={id}
                    matches={matches}
                    query={query}
                    value={value}
                    active={active}
                    described={hint !== null && hintAt !== null}
                    onPoint={setActive}
                    onTake={take}
                />
            </div>
            {hint !== null && hintAt !== null && (
                <ChoiceHint key={active} id={`${id}-hint`} hint={hint} at={hintAt} />
            )}
            <Status
                loading={props.loading ?? false}
                none={nothingFound(matches, query)}
                count={query.trim() === "" ? null : foundCount(matches)}
                says={props.says ?? SAYS}
                note={props.note ?? ""}
            />
        </div>
    );
}

/**
 * What is typed in the open list, what it finds, and which match the arrows are on: where an
 * arrow or the pointer moved them since the last key typed (`pointed`), on the same choice
 * whatever comes in around it (`movedActive`), else where `startingActive` puts them, on what
 * was typed and the choices as they are now, so that choices arriving while the list is open
 * move them too. With nothing typed, the groups still
 * folded are each one row (`shownChoices`), which `unfold` opens.
 */
function useFinding(choices: Choice[], value: string, folding: string[] = []) {
    const [query, setQuery] = useState("");
    const [moved, setMoved] = useState<MovedTo | null>(null);
    const [folded, setFolded] = useState(() => startsFolded(choices, folding, value));
    const matches = shownChoices(choices, query, folded);
    const type = (typed: string) => {
        setQuery(typed);
        setMoved(null);
    };
    const setActive = (at: number) => setMoved({ value: matches[at]?.value, at });
    const unfold = (group: string, at: number) => {
        setFolded((before) => new Set([...before].filter((one) => one !== group)));
        setMoved({ value: choices.find((choice) => choice.group === group)?.value, at });
    };
    const active =
        moved === null ? startingActive(matches, query, value) : movedActive(matches, moved);
    return { query, matches, active, pointed: moved !== null, setActive, type, unfold };
}

/** Does what a key pressed in the search box does (`keyAction`). */
function act(
    action: KeyAction,
    to: {
        setActive(active: number): void;
        onChoose(choice: Choice): void;
        onClose(refocus: boolean): void;
    },
) {
    if (action.kind === "move") {
        to.setActive(action.active);
    } else if (action.kind === "choose") {
        to.onChoose(action.choice);
    } else if (action.kind === "close") {
        to.onClose(true);
    }
}

/**
 * Keeps the match the arrows are on (the option of id `active`) in sight, as they move, as
 * what is typed changes the matches and once the list has its room, by scrolling the list
 * alone. Its offsets are the list's, whatever group it is in: the list is what places them.
 */
function useInSight(
    list: RefObject<HTMLDivElement | null>,
    active: string,
    query: string,
    placement: Placement | null,
) {
    // biome-ignore lint/correctness/useExhaustiveDependencies: query and placement move the entries
    useLayoutEffect(() => {
        const shown = list.current;
        const option = document.getElementById(active);
        if (shown && option && shown.contains(option)) {
            const view = { scroll: shown.scrollTop, height: shown.clientHeight };
            shown.scrollTop = scrollShowing(view, option.offsetTop, option.offsetHeight);
        }
    }, [active, query, placement]);
}

interface HintSource {
    box: RefObject<HTMLDivElement | null>;
    list: RefObject<HTMLDivElement | null>;
    /** The id of the option the arrows are on. */
    option: string;
    /** What is to be said of it; `null` for nothing, or not yet. */
    hint: string | null;
}

/**
 * Where the hint of the option the arrows are on is laid (`hintPlacement`), measured once it
 * is drawn, and again whenever the list scrolls (`scrolled`) or is placed; `null` with no hint
 * or the option out of sight.
 */
function useHintAt(
    { box, list, option, hint }: HintSource,
    placement: Placement | null,
    scrolled: number,
): HintPlacement | null {
    const [at, setAt] = useState<HintPlacement | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: placement and scrolling move the option
    useLayoutEffect(() => {
        const popup = box.current;
        const seen = list.current;
        const row = document.getElementById(option);
        if (hint === null || !popup || !seen || !row) {
            setAt(null);
            return;
        }
        // Measured from inside its border, where the hint's own offsets start.
        const top = popup.getBoundingClientRect().top + popup.clientTop;
        const inside = { top, bottom: top + popup.clientHeight };
        setAt(hintPlacement(row.getBoundingClientRect(), inside, seen.getBoundingClientRect()));
    }, [option, hint, placement, scrolled]);
    return at;
}

/**
 * What is said of the choice the arrows or the pointer are on: laid over the other rows, beside
 * it, never over it, so it moves nothing; and no target of the pointer, which reaches the rows
 * under it. It comes in after a moment, so that a pointer passing over the list leaves none.
 */
function ChoiceHint({ id, hint, at }: { id: string; hint: string; at: HintPlacement }) {
    const style: CSSProperties = at.edge === "top" ? { top: at.at } : { bottom: at.at };
    return (
        <div id={id} className="autocomplete-hint" role="tooltip" style={style}>
            {hint}
        </div>
    );
}

interface RowsProps {
    /** What the options' ids start with. */
    id: string;
    matches: Choice[];
    query: string;
    value: string;
    active: number;
    /** Whether the hint of the option the arrows are on is laid over the list now. */
    described: boolean;
    onPoint(index: number): void;
    onTake(choice: Choice, index: number): void;
}

/** The rows shown, each group's under its heading (`choiceRuns`), numbered as the arrows go. */
function ChoiceRows(props: RowsProps) {
    const { id, active } = props;
    return choiceRuns(props.matches).map((run) => {
        const options = run.choices.map((choice, at) => {
            const index = run.from + at;
            return (
                <Option
                    key={choice.value}
                    id={`${id}-${index}`}
                    choice={choice}
                    query={props.query}
                    active={index === active}
                    chosen={choice.value === props.value}
                    described={index === active && props.described}
                    hintId={`${id}-hint`}
                    onPoint={() => props.onPoint(index)}
                    onChoose={() => props.onTake(choice, index)}
                />
            );
        });
        if (run.heading === null) {
            return <Fragment key={`run-${run.from}`}>{options}</Fragment>;
        }
        return (
            // biome-ignore lint/a11y/useSemanticElements: a group of a listbox's options, which a fieldset is not
            <div key={`run-${run.from}`} role="group" aria-label={run.heading}>
                <div className="autocomplete-heading" aria-hidden="true">
                    {run.heading}
                </div>
                {options}
            </div>
        );
    });
}

/** What an option shows before its label: a fold's mark, the tick on the one chosen, or none. */
function optionMark(fold: boolean, chosen: boolean): string {
    if (fold) {
        return "›";
    }
    return chosen ? "✓" : "";
}

interface OptionProps {
    id: string;
    choice: Choice;
    query: string;
    active: boolean;
    chosen: boolean;
    /** Whether its hint is laid over the list now, as `hintId`. */
    described: boolean;
    hintId: string;
    onPoint(): void;
    onChoose(): void;
}

/** What a screen reader hears of an option: whole, the one chosen said to be, a fold how to open. */
function optionSaid(choice: Choice, chosen: boolean): string {
    if (choice.opens !== undefined) {
        return `${choice.label}, folded: open it`;
    }
    return chosen ? `${choice.label}, chosen` : choice.label;
}

/**
 * One match: the part of its label that was typed marked, and a tick on the one chosen; or the
 * row of a folded group, marked as a fold. One with a hint has no native tooltip, which would
 * come over it.
 */
function Option(props: OptionProps) {
    const { id, choice, query, active, chosen, onPoint, onChoose } = props;
    const parts = labelParts(choice.label, query);
    const fold = choice.opens !== undefined;
    return (
        // biome-ignore lint/a11y/useKeyWithClickEvents: the search box takes the keys, and points at the option it is on
        <div
            id={id}
            role="option"
            // Reachable by the arrows, through the search box; never a stop of its own.
            tabIndex={-1}
            className="autocomplete-option"
            aria-selected={active}
            aria-label={optionSaid(choice, chosen)}
            aria-describedby={props.described ? props.hintId : undefined}
            data-chosen={chosen}
            data-fold={fold || undefined}
            title={choice.hint === undefined ? choice.label : undefined}
            // Only a pointer that moves takes the arrows' place: one the list scrolls under
            // does not.
            onMouseMove={active ? undefined : onPoint}
            onClick={onChoose}
        >
            <span className="autocomplete-tick" aria-hidden="true">
                {optionMark(fold, chosen)}
            </span>
            <span className="autocomplete-label">
                {parts.before}
                {parts.found && <mark>{parts.found}</mark>}
                {parts.after}
            </span>
        </div>
    );
}

interface StatusProps {
    loading: boolean;
    none: boolean;
    /** How many choices what is typed found; `null` with nothing typed. */
    count: number | null;
    says: AutocompleteSays;
    /** What it says where it says nothing else. */
    note: string;
}

/**
 * What the list says under its matches: that more are being read, that nothing matches, or
 * its caller's note, shown; and, for a screen reader alone, how many what is typed found.
 */
function Status({ loading, none, count, says, note }: StatusProps) {
    const shown = (loading && says.loading) || (none && says.none) || note;
    return (
        <p className="autocomplete-note" role="status" data-shown={shown !== ""}>
            {shown}
            {!(loading || none) && count !== null && (
                <span className="autocomplete-hidden">
                    {count === 1 ? "1 match" : `${count} matches`}
                </span>
            )}
        </p>
    );
}

/**
 * The boxes around `element` that scroll or clip what overflows them, as a dialog's body does:
 * the list keeps inside them, or they would scroll to show it, or hide it. None beyond the
 * dialog it is in, which lies over everything, out of their reach.
 */
function clipsAround(element: HTMLElement): Box[] {
    const clips: Box[] = [];
    let box = element.parentElement;
    while (box) {
        if (getComputedStyle(box).overflowX !== "visible") {
            clips.push(box.getBoundingClientRect());
        }
        box = box.tagName === "DIALOG" ? null : box.parentElement;
    }
    return clips;
}

/**
 * Where the open list goes, decided once it is drawn and before it shows: below its chip, or
 * above where there is more room, and as tall as there is room for, inside the window and
 * whatever around the chip clips it.
 */
function usePlacement(
    chip: RefObject<HTMLButtonElement | null>,
    box: RefObject<HTMLDivElement | null>,
): Placement | null {
    const [placement, setPlacement] = useState<Placement | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: placed once, as it opens
    useLayoutEffect(() => {
        const from = chip.current;
        const width = box.current?.offsetWidth;
        if (from && width !== undefined) {
            const viewport = { width: window.innerWidth, height: window.innerHeight };
            const bounds = boundsWithin(viewport, clipsAround(from));
            setPlacement(placementFor(from.getBoundingClientRect(), bounds, width));
        }
    }, []);
    return placement;
}
