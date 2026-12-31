import {
    type KeyboardEvent,
    type MouseEvent,
    type PointerEvent,
    type ReactNode,
    type SyntheticEvent,
    useEffect,
    useId,
    useLayoutEffect,
    useRef,
} from "react";
import { useClosedByBack } from "../back";
import { closesBeside, dialogStart } from "../dialogs";
import { pressMeant } from "../safePress";
import { CloseIcon, IconButton } from "./IconButton";
import { SafePresses } from "./SafePresses";
import { Covered, useCovering, useTouch } from "./touch";

/**
 * How wide a dialog is, by what it holds: a question, a form or a list, the settings, or two
 * things side by side. Its height follows what it holds, up to a limit, past which its body
 * scrolls.
 */
export type DialogSize = "small" | "medium" | "large" | "wide";

/** A colour by its name, which every palette draws in its own way. */
export type DialogTone = "moss" | "lilac" | "clay" | "pollen" | "sky";

interface Props {
    /** The heading, which also names the dialog to a screen reader. */
    title: string;
    /**
     * An icon before the heading, drawn as `IconButton`'s are: the paths of a 16 by 16 drawing.
     * It only decorates, so a screen reader is not told of it.
     */
    icon?: ReactNode;
    /** The icon's colour where it says a state, as an open pull request's moss: muted unless given. */
    iconTone?: DialogTone;
    /** What stands after the heading and names a state: a count, or a pill such as "1 awaits you". */
    badge?: ReactNode;
    /** A line said after the heading, quieter than it, of what holds for the whole dialog. */
    subtitle?: string;
    /** Buttons in the head before its ×, such as a Refresh, for the dialog as a whole. */
    headActions?: ReactNode;
    size: DialogSize;
    /** Called by Esc, the ×, the footer's way out, and a click beside it where that closes it. */
    onClose(): void;
    /**
     * What the footer's way out says, before its other buttons: Close unless given. `null`
     * leaves it out, where the footer's buttons are for something inside the dialog.
     */
    dismiss?: string | null;
    /** The footer's other buttons, the main one last. Without any, the way out is the main one. */
    actions?: ReactNode;
    /** What stands at the footer's start, apart from its buttons: a Remove, or a menu. */
    aside?: ReactNode;
    /** What went wrong, said just above the footer, where scrolling cannot hide it. */
    problem?: string | null;
    /**
     * What it holds in words, where that can change by itself while it is open, which moves the
     * footer: see `SafePresses`.
     */
    moved?: string;
    /**
     * While an action runs: the footer's buttons other than the way out are disabled, and a
     * click beside the dialog does not close it. Closing it stops nothing that runs.
     */
    busy?: boolean;
    /** Keep the question on screen while busy when its result must be shown here. */
    keepOpenWhileBusy?: boolean;
    /**
     * Whether a click beside the dialog closes it. Only where nothing would be lost: never
     * with typed or chosen input, and never while an action runs.
     */
    closeOnBackdrop?: boolean;
    /** One height whatever it holds, so that switching what it shows does not make it jump. */
    fixedHeight?: boolean;
    /**
     * The body is filled by panes that scroll on their own, as the settings' tabs and panel
     * are, and has no padding or scrolling of its own.
     */
    panes?: boolean;
    /** A class for what the content draws, never for the dialog's own frame. */
    className?: string;
    onKeyDown?(event: KeyboardEvent<HTMLDialogElement>): void;
    children: ReactNode;
}

/** Opens the dialog once and puts the keyboard on its starting control. */
function useModalDialog() {
    const dialog = useRef<HTMLDialogElement>(null);
    useEffect(() => {
        const element = dialog.current;
        if (element && !element.open) {
            element.showModal();
            dialogStart((selector) => element.querySelector<HTMLElement>(selector))?.focus();
        }
    }, []);
    return dialog;
}

/** Closes the dialog on a click beside it, where that closes it (`closesBeside`). */
function useClickBeside(allows: { closeOnBackdrop: boolean; busy: boolean; onClose(): void }) {
    const { closeOnBackdrop, busy, onClose } = allows;
    const touch = useTouch();
    const since = useRef(0);
    useLayoutEffect(() => {
        since.current = performance.now();
    }, []);
    // A click that began inside, such as text selected past the edge, is no click beside it.
    const press = useRef({ pressedBeside: false, tooSoon: false });
    return {
        onPointerDown: (event: PointerEvent<HTMLDialogElement>) => {
            press.current = {
                pressedBeside: event.target === event.currentTarget,
                tooSoon: touch && !pressMeant(since.current, [], event.timeStamp),
            };
        },
        onClick: (event: MouseEvent<HTMLDialogElement>) => {
            const endedBeside = event.target === event.currentTarget;
            if (closesBeside({ ...press.current, endedBeside, closeOnBackdrop, busy })) {
                onClose();
            }
        },
    };
}

/**
 * Every dialog in the app is this one: a head with its title and a × (and, where a dialog gives
 * them, an icon, a badge, a quieter line and buttons of its own), a body that alone scrolls,
 * and a footer with its buttons that stays put. It is modal, so the keyboard stays inside, and
 * Esc, the × and the footer's way out all close it unless it must stay open for an action's
 * result. A dialog opened from another is closed by Esc on its own, and the one under it stays.
 * On the phone screens Back closes it as Esc does (`back.ts`), and they are told that it lies over
 * them (`useCovering`): the second tap of a double tap beside it lands on what it covered. There
 * its footer's buttons, but for the way out, take no press in their first moment (`SafePresses`),
 * nor does one beside it close it then: they can come up under the second tap of the double tap
 * that opened it.
 */
export function Dialog(props: Props) {
    const { title, size, onClose, busy = false, closeOnBackdrop = false } = props;
    const dismissDisabled = busy && props.keepOpenWhileBusy === true;
    const dialog = useModalDialog();
    const titleId = useId();
    useClosedByBack(dismissDisabled ? null : onClose, true);
    useCovering("dialog");
    const beside = useClickBeside({ closeOnBackdrop, busy, onClose });

    const onDialogClose = (event: SyntheticEvent<HTMLDialogElement>) => {
        // A dialog opened from this one says it closed through this one too.
        if (event.target === event.currentTarget) {
            event.stopPropagation();
            onClose();
        }
    };
    return (
        <dialog
            ref={dialog}
            className={props.className ? `dialog ${props.className}` : "dialog"}
            data-size={size}
            data-fixed={props.fixedHeight || undefined}
            aria-labelledby={titleId}
            aria-busy={busy}
            closedby={dismissDisabled ? "none" : undefined}
            onCancel={(event) => {
                if (event.target === event.currentTarget && dismissDisabled) {
                    event.preventDefault();
                }
            }}
            onClose={onDialogClose}
            onKeyDown={props.onKeyDown}
            {...beside}
        >
            <Head
                titleId={titleId}
                title={title}
                icon={props.icon}
                iconTone={props.iconTone}
                badge={props.badge}
                subtitle={props.subtitle}
                headActions={props.headActions}
                closeDisabled={dismissDisabled}
                onClose={onClose}
            />
            <div className="dialog-body" data-panes={props.panes || undefined}>
                <Covered value={false}>{props.children}</Covered>
            </div>
            {props.problem && (
                <p className="dialog-problem" role="alert">
                    {props.problem}
                </p>
            )}
            <Foot
                dismiss={props.dismiss === undefined ? "Close" : props.dismiss}
                actions={props.actions}
                aside={props.aside}
                moved={`${props.moved} ${props.problem}`}
                busy={busy}
                dismissDisabled={dismissDisabled}
                onClose={onClose}
            />
        </dialog>
    );
}

interface HeadProps {
    titleId: string;
    title: string;
    icon: ReactNode;
    iconTone: DialogTone | undefined;
    badge: ReactNode;
    subtitle: string | undefined;
    headActions: ReactNode;
    closeDisabled: boolean;
    onClose(): void;
}

/**
 * The head: an icon, the heading and what it says of a state, a quieter line, then the dialog's
 * own buttons and the ×. What is left out takes no room.
 */
function Head(props: HeadProps) {
    return (
        <header className="dialog-head">
            {props.icon && (
                <svg
                    className="dialog-icon"
                    data-tone={props.iconTone}
                    viewBox="0 0 16 16"
                    aria-hidden="true"
                >
                    {props.icon}
                </svg>
            )}
            <h2 id={props.titleId} className="dialog-title">
                {props.title}
            </h2>
            {props.badge && <span className="dialog-badge">{props.badge}</span>}
            {props.subtitle && <span className="dialog-subtitle">{props.subtitle}</span>}
            <span className="dialog-head-end">
                {props.headActions}
                <IconButton label="Close" onClick={props.onClose} disabled={props.closeDisabled}>
                    <CloseIcon />
                </IconButton>
            </span>
        </header>
    );
}

interface FootProps {
    dismiss: string | null;
    actions: ReactNode;
    aside: ReactNode;
    /** What stands above it, which moves it as it comes. */
    moved: string;
    busy: boolean;
    dismissDisabled: boolean;
    onClose(): void;
}

/** The footer: what stands apart at its start, then the way out, then the actions. */
function Foot(props: FootProps) {
    const { dismiss, actions, aside, moved, busy, dismissDisabled, onClose } = props;
    return (
        <footer className="dialog-foot">
            {/* A disabled fieldset disables every control inside it, whoever wrote them. */}
            {aside && (
                <Settling moved={moved}>
                    <fieldset className="dialog-aside" disabled={busy}>
                        {aside}
                    </fieldset>
                </Settling>
            )}
            {dismiss !== null && (
                <button
                    type="button"
                    className={actions ? "button" : "button button-primary"}
                    disabled={dismissDisabled}
                    onClick={onClose}
                >
                    {dismiss}
                </button>
            )}
            {actions && (
                <Settling moved={moved}>
                    <fieldset className="dialog-actions" disabled={busy}>
                        {actions}
                    </fieldset>
                </Settling>
            )}
        </footer>
    );
}

/** `SafePresses` round what it holds under a finger; with a pointer, nothing. */
function Settling({ moved, children }: { moved: string; children: ReactNode }) {
    // The dialog lies over the screens, and nothing over its buttons.
    return useTouch() ? (
        <Covered value={false}>
            <SafePresses moved={moved}>{children}</SafePresses>
        </Covered>
    ) : (
        children
    );
}
