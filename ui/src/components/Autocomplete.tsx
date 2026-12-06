import {
    type CSSProperties,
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
    foundCount,
    type KeyAction,
    keyAction,
    labelParts,
    matchingChoices,
    nothingFound,
    type Placement,
    placementFor,
    scrollShowing,
    shownLabel,
    startingActive,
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
 * being read (`loading`), as the merge dialog's reviewers are.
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
                className="picker autocomplete-chip"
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
 * Made anew each time it opens, so it opens with nothing typed, on the choice if one has it.
 */
function ChoiceList(props: ChoiceListProps) {
    const { value, onChoose, onClose } = props;
    const { query, matches, active, setActive, type } = useFinding(props.choices, value);
    const id = useId();
    const box = useRef<HTMLDivElement>(null);
    const search = useRef<HTMLInputElement>(null);
    const list = useRef<HTMLDivElement>(null);
    const placement = usePlacement(props.chip, box);
    // Nothing but the list is ever scrolled: drawn before it is placed, it may reach past the
    // window, which the page would scroll to show.
    useLayoutEffect(() => search.current?.focus({ preventScroll: true }), []);
    useInSight(list, active, query, placement);

    const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
        const action = event.nativeEvent.isComposing ? null : keyAction(event.key, matches, active);
        if (action) {
            // Enter goes no further, to send the form the box is in; Esc no further, to
            // whatever else it closes or stops.
            event.preventDefault();
            event.stopPropagation();
            act(action, { setActive, onChoose, onClose });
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
            <div ref={list} id={`${id}-list`} className="autocomplete-list" role="listbox">
                {matches.map((choice, index) => (
                    <Option
                        key={choice.value}
                        id={`${id}-${index}`}
                        choice={choice}
                        query={query}
                        active={index === active}
                        chosen={choice.value === value}
                        onPoint={() => setActive(index)}
                        onChoose={() => onChoose(choice)}
                    />
                ))}
            </div>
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
 * arrow or the pointer moved them since the last key typed, else where `startingActive` puts
 * them, on what was typed and the choices as they are now, so that choices arriving while the
 * list is open move them too.
 */
function useFinding(choices: Choice[], value: string) {
    const [query, setQuery] = useState("");
    const [moved, setActive] = useState<number | null>(null);
    const matches = matchingChoices(choices, query);
    const type = (typed: string) => {
        setQuery(typed);
        setActive(null);
    };
    const active = Math.min(moved ?? startingActive(matches, query, value), matches.length - 1);
    return { query, matches, active, setActive, type };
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
 * Keeps the match the arrows are on in sight, as they move, as what is typed changes the
 * matches and once the list has its room, by scrolling the list alone.
 */
function useInSight(
    list: RefObject<HTMLDivElement | null>,
    active: number,
    query: string,
    placement: Placement | null,
) {
    // biome-ignore lint/correctness/useExhaustiveDependencies: query and placement move the entries
    useLayoutEffect(() => {
        const shown = list.current;
        const option = shown?.children[active];
        if (shown && option instanceof HTMLElement) {
            const view = { scroll: shown.scrollTop, height: shown.clientHeight };
            shown.scrollTop = scrollShowing(view, option.offsetTop, option.offsetHeight);
        }
    }, [active, query, placement]);
}

interface OptionProps {
    id: string;
    choice: Choice;
    query: string;
    active: boolean;
    chosen: boolean;
    onPoint(): void;
    onChoose(): void;
}

/** One match: the part of its label that was typed marked, and a tick on the one chosen. */
function Option({ id, choice, query, active, chosen, onPoint, onChoose }: OptionProps) {
    const parts = labelParts(choice.label, query);
    return (
        // biome-ignore lint/a11y/useKeyWithClickEvents: the search box takes the keys, and points at the option it is on
        <div
            id={id}
            role="option"
            // Reachable by the arrows, through the search box; never a stop of its own.
            tabIndex={-1}
            className="autocomplete-option"
            aria-selected={active}
            // Read whole, the part typed unmarked, and the one chosen said to be.
            aria-label={chosen ? `${choice.label}, chosen` : choice.label}
            data-chosen={chosen}
            title={choice.label}
            // Only a pointer that moves takes the arrows' place: one the list scrolls under
            // does not.
            onMouseMove={active ? undefined : onPoint}
            onClick={onChoose}
        >
            <span className="autocomplete-tick" aria-hidden="true">
                {chosen ? "✓" : ""}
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
