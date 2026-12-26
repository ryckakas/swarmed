import type { MouseEvent, ReactNode } from "react";
import type { DevicePlatform } from "../api/types";

interface Props {
    /** What the button does. Read by screen readers and shown when the pointer rests on it. */
    label: string;
    onClick(): void;
    /** A button whose action cannot be undone is drawn in the colour of an error. */
    danger?: boolean;
    /** A button with nothing to do now, such as Back on the first page. */
    disabled?: boolean;
    /** What shows when the pointer rests on it, in place of `label`: why it is disabled, say. */
    title?: string;
    /** For a button that turns something on and off: whether it is on. */
    pressed?: boolean;
    /**
     * Whether a click leaves the keyboard where it was, rather than taking it: for a button beside
     * something that stops when it loses the keyboard, as the game pauses.
     */
    keepFocus?: boolean;
    children: ReactNode;
}

/** A button that is only an icon. Its label is its tooltip. */
export function IconButton({
    label,
    onClick,
    danger = false,
    disabled,
    title,
    pressed,
    keepFocus = false,
    children,
}: Props) {
    return (
        <button
            type="button"
            className={danger ? "icon-button icon-button-danger" : "icon-button"}
            aria-label={label}
            aria-pressed={pressed}
            title={title ?? label}
            disabled={disabled}
            onMouseDown={keepFocus ? keepKeyboard : undefined}
            onClick={onClick}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                {children}
            </svg>
        </button>
    );
}

/** Keeps a click from moving the keyboard: pressing the mouse is what moves it. */
function keepKeyboard(event: MouseEvent): void {
    event.preventDefault();
}

/** A speaker sounding. */
export function SoundIcon() {
    return <path d="M2.5 6h2.5l3-3v10l-3-3H2.5zM10.5 6a3 3 0 0 1 0 4M12.5 4a6 6 0 0 1 0 8" />;
}

/** A speaker crossed out: the sound is off. */
export function MutedIcon() {
    return <path d="M2.5 6h2.5l3-3v10l-3-3H2.5zM10.5 6l4 4M14.5 6l-4 4" />;
}

/** A bell, with its clapper under it: notices notify. */
export function BellIcon() {
    return (
        <>
            <path d="M8 2.25v1M4.75 10V7.25a3.25 3.25 0 0 1 6.5 0V10l1.25 1.5h-9z" />
            <path d="M6.75 13.25a1.25 1.25 0 0 0 2.5 0" />
        </>
    );
}

/** The bell crossed out: notices are muted. */
export function BellOffIcon() {
    return (
        <>
            <BellIcon />
            <path d="M2.5 2.5l11 11" />
        </>
    );
}

/** A window with its right-hand panel marked. */
export function PanelIcon() {
    return (
        <>
            <rect x="2" y="3" width="12" height="10" rx="2" />
            <path d="M10 3v10" />
        </>
    );
}

/** A window parted down the middle: sessions side by side. */
export function ColumnsIcon() {
    return (
        <>
            <rect x="2" y="3" width="12" height="10" rx="2" />
            <path d="M8 3v10" />
        </>
    );
}

/** A window parted across: sessions stacked. */
export function RowsIcon() {
    return (
        <>
            <rect x="2" y="3" width="12" height="10" rx="2" />
            <path d="M2 8h12" />
        </>
    );
}

/** A window parted both ways: sessions in a grid. */
export function GridIcon() {
    return (
        <>
            <rect x="2" y="3" width="12" height="10" rx="2" />
            <path d="M8 3v10M2 8h12" />
        </>
    );
}

/**
 * A window of two panes, an arrow leaving the right one: a session taken out of the split,
 * which stays open.
 */
export function TakeOutIcon() {
    return (
        <>
            <path d="M12 6V4.5A1.5 1.5 0 0 0 10.5 3h-7A1.5 1.5 0 0 0 2 4.5v7A1.5 1.5 0 0 0 3.5 13h7a1.5 1.5 0 0 0 1.5-1.5V10" />
            <path d="M7 3v10M9.5 8H15M13 6l2 2-2 2" />
        </>
    );
}

/**
 * A window behind another, an arrow leaving it up and to the right: a session opened in a window
 * of its own.
 */
export function PopOutIcon() {
    return (
        <>
            <path d="M7 3H3.5A1.5 1.5 0 0 0 2 4.5v8A1.5 1.5 0 0 0 3.5 14h8a1.5 1.5 0 0 0 1.5-1.5V9" />
            <path d="M10 2h4v4M14 2L8 8" />
        </>
    );
}

/**
 * A window, an arrow coming into it down and to the left: a session's own window put back into
 * the main one.
 */
export function DockIcon() {
    return (
        <>
            <path d="M7 3H3.5A1.5 1.5 0 0 0 2 4.5v8A1.5 1.5 0 0 0 3.5 14h8a1.5 1.5 0 0 0 1.5-1.5V9" />
            <path d="M8 4v4h4M14 2L8 8" />
        </>
    );
}

/** A cross. */
export function CloseIcon() {
    return <path d="M4 4l8 8M12 4l-8 8" />;
}

/** A plus: something new, added. */
export function PlusIcon() {
    return <path d="M8 3v10M3 8h10" />;
}

/** A folder with a plus: a repository added to the list. */
export function FolderPlusIcon() {
    return <path d="M2 4.5h4l1.5 1.5H14v7.5H2zM8 8v4M6 10h4" />;
}

/** Two repositories, one before the other: a group of them. */
export function GroupIcon() {
    return (
        <>
            <path d="M6 4.2V1.8h7.5v8.6h-2.3" />
            <path d="M2.5 4.6h8.6v9.6H2.5z" />
            <path d="M4.8 7.4h4" />
        </>
    );
}

/** A cog: the settings. */
export function SettingsIcon() {
    return (
        <>
            <circle cx="8" cy="8" r="2.2" />
            <path d="M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4" />
        </>
    );
}

/** A plus over a minus: what was added and what was taken away. */
export function PlusMinusIcon() {
    return <path d="M8 2.5v7M4.5 6h7M4.5 13.5h7" />;
}

/** A cross in a circle: ending something, not just hiding it. */
export function EndIcon() {
    return (
        <>
            <circle cx="8" cy="8" r="6" />
            <path d="M6 6l4 4M10 6l-4 4" />
        </>
    );
}

/** One line that becomes two: a conversation carried on in a second session. */
export function ForkIcon() {
    return (
        <>
            <circle cx="4.5" cy="3.5" r="1.5" />
            <circle cx="4.5" cy="12.5" r="1.5" />
            <circle cx="11.5" cy="6" r="1.5" />
            <path d="M4.5 5v6M4.5 9c0-1.5 1-3 5.5-3" />
        </>
    );
}

/** A window with a prompt in it: a terminal. */
export function TerminalIcon() {
    return (
        <>
            <rect x="2" y="3" width="12" height="10" rx="2" />
            <path d="M5 6.5l2 1.5-2 1.5M8.5 10H11" />
        </>
    );
}

/** Angle brackets around a slash: code, in an editor. */
export function EditorIcon() {
    return <path d="M5.5 4.5L2.5 8l3 3.5M10.5 4.5l3 3.5-3 3.5M9 3.5l-2 9" />;
}

/** Two coins, one over the other: what is used, and what it costs. */
export function CoinsIcon() {
    return (
        <>
            <circle cx="6" cy="6.2" r="4.2" />
            <path d="M10.18 5.8A4.2 4.2 0 1 1 5.82 10.4" />
            <path d="M5.3 4.7h.9v3M11.4 9.6l.5.5-1.9 1.9" />
        </>
    );
}

/** A phone with a signal beside it: a session reached from elsewhere, through Remote Control. */
export function RemoteIcon() {
    return (
        <>
            <rect x="3" y="2" width="6.5" height="12" rx="1.4" />
            <path d="M5.4 11.6h1.7M11.6 5.6a3 3 0 0 1 0 4.8M13.4 4a5.4 5.4 0 0 1 0 8" />
        </>
    );
}

/** A page with its corner folded and an arrow out of it: a claude.ai artifact, to open. */
export function ArtifactIcon() {
    return (
        <>
            <path d="M8.5 2H4.5A1.5 1.5 0 0 0 3 3.5v9A1.5 1.5 0 0 0 4.5 14h7a1.5 1.5 0 0 0 1.5-1.5V8" />
            <path d="M10.5 2H14v3.5M14 2 8.5 7.5" />
        </>
    );
}

/** A cloud: work handed to an agent that runs in one. */
export function CloudIcon() {
    return <path d="M4.5 12.5a3 3 0 0 1-.4-5.97 4 4 0 0 1 7.7-.9A3.4 3.4 0 0 1 11.5 12.5z" />;
}

/** A globe: a web page, the task's own browser. */
export function GlobeIcon() {
    return (
        <>
            <circle cx="8" cy="8" r="6" />
            <path d="M2 8h12M8 2c-2 2-2 10 0 12M8 2c2 2 2 10 0 12" />
        </>
    );
}

/**
 * The globe of a browser that runs: two meridians a quarter of a turn apart, each narrowing to a
 * line and widening again, so that it turns, slowly.
 */
export function TurningGlobeIcon() {
    return (
        <>
            <circle cx="8" cy="8" r="6" />
            <path d="M2 8h12" />
            <ellipse className="globe-meridian" cx="8" cy="8" rx="6" ry="6" />
            <ellipse className="globe-meridian" cx="8" cy="8" rx="6" ry="6" />
        </>
    );
}

/**
 * A `commit` or `push` hook under way: a tick being earned. While it runs, a part of the ring
 * around it goes round; while it waits for a place, there is only a broken ring with a dot in
 * it, which fades and comes back. Work going on, drawn moving, either way.
 */
export function PublishHookIcon({ waiting }: { waiting: boolean }) {
    if (waiting) {
        return (
            <g className="hook-waits">
                <circle cx="8" cy="8" r="6" strokeDasharray="2.4 2.3" />
                <circle cx="8" cy="8" r="1" />
            </g>
        );
    }
    return (
        <>
            <circle className="hook-ring" cx="8" cy="8" r="6" />
            <path className="hook-turns" d="M8 2a6 6 0 0 1 6 6" />
            <path d="M5.4 8.2l1.8 1.8 3.4-3.7" />
        </>
    );
}

/** A phone: a task's own devices, its iOS Simulator and its Android emulator. */
export function PhoneIcon() {
    return (
        <>
            <rect x="4.5" y="1.5" width="7" height="13" rx="1.75" />
            <path d="M7 12.25h2" />
        </>
    );
}

/**
 * A task's device that runs, by its platform: an iPhone's rounder corners and the island at its
 * top, or an Android phone's squarer ones and its three buttons along the bottom. On its screen,
 * a bar that fills again and again while it boots (`device-boot`), then a screen that glows
 * slowly while it runs (`device-screen`): work going on, drawn moving, either way.
 */
export function RunningDeviceIcon({
    platform,
    ready,
}: {
    platform: DevicePlatform;
    ready: boolean;
}) {
    const ios = platform === "ios";
    return (
        <>
            <rect x="4.25" y="1.25" width="7.5" height="13.5" rx={ios ? 2.25 : 0.9} />
            {ios ? (
                <path d="M7 3.25h2" />
            ) : (
                <path className="device-buttons" d="M6 12.9h0M8 12.9h0M10 12.9h0" />
            )}
            {ready ? (
                <rect className="device-screen" x="5.75" y="5" width="4.5" height="6" rx="0.5" />
            ) : (
                <>
                    <path className="device-boot-track" d="M6.25 8h3.5" />
                    <path className="device-boot" d="M6.25 8h3.5" pathLength={1} />
                </>
            )}
        </>
    );
}

/** A triangle pointing left: an Android phone's Back button. */
export function DeviceBackIcon() {
    return <path d="M11 3.5v9L4.5 8z" />;
}

/** A circle: an Android phone's Home button. */
export function DeviceHomeIcon() {
    return <circle cx="8" cy="8" r="4.5" />;
}

/** A square: an Android phone's button for its recent apps. */
export function DeviceRecentsIcon() {
    return <rect x="4" y="4" width="8" height="8" rx="1" />;
}

/** A speaker and a plus: a phone's volume turned up. */
export function VolumeUpIcon() {
    return <path d="M2 6h2.25L7 3.25v9.5L4.25 10H2zM10 8h4.5M12.25 5.75v4.5" />;
}

/** A speaker and a minus: a phone's volume turned down. */
export function VolumeDownIcon() {
    return <path d="M2 6h2.25L7 3.25v9.5L4.25 10H2zM10 8h4.5" />;
}

/** An arrow to the left: back. */
export function BackIcon() {
    return <path d="M13 8H3M7 4L3 8l4 4" />;
}

/** An arrow to the right: forward. */
export function ForwardIcon() {
    return <path d="M3 8h10M9 4l4 4-4 4" />;
}

/** A circling arrow: load again. */
export function ReloadIcon() {
    return <path d="M13 8a5 5 0 1 1-1.5-3.5M13 2.5v3h-3" />;
}

/** A magnifier: finding something by typing, or a tool that searches. */
export function SearchIcon() {
    return (
        <>
            <circle cx="7" cy="7" r="4.5" />
            <path d="M10.5 10.5L14 14" />
        </>
    );
}

/** An arrow out of a box: opened elsewhere. */
export function OpenOutIcon() {
    return <path d="M9 3h4v4M13 3L7 9M11 10v3H3V5h3" />;
}

/** An arrow pointing into a frame: picking something on a page, as developer tools do. */
export function PickIcon() {
    return (
        <>
            <path d="M6.5 13.5h-3a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1h9a1 1 0 0 1 1 1v3" />
            <path d="M8 8l6 2.2-2.6 1-1.1 2.8z" />
        </>
    );
}

/** A power switch: stopping what runs. */
export function PowerIcon() {
    return <path d="M8 2v6M5 4.2a5 5 0 1 0 6 0" />;
}

/** Two sheets, one in front of the other: a copy. */
export function CopyIcon() {
    return (
        <>
            <rect x="5.5" y="5.5" width="8" height="8" rx="1.5" />
            <path d="M10.5 3.5V3A1.5 1.5 0 0 0 9 1.5H4A1.5 1.5 0 0 0 2.5 3v5A1.5 1.5 0 0 0 4 9.5h.5" />
        </>
    );
}

/** A pin, pushed in at a slant: its head, the bar it is held by, and its point. */
export function PinIcon() {
    return (
        <>
            <path
                className="pin-head"
                d="M9.2 2.2 13.8 6.8 11.6 7.6 8.9 10.3 8.4 13 3 7.6 5.7 7.1 8.4 4.4z"
            />
            <path d="M5.7 10.3 2.4 13.6" />
        </>
    );
}

/** A pencil: another name. */
export function RenameIcon() {
    return <path d="M10.5 2.5l3 3-8 8H2.5v-3zM9 4l3 3" />;
}

/** A box with its lid: a task put away, or taken out again. */
export function BoxIcon() {
    return <path d="M2.2 3h11.6v3H2.2zM3.2 6v7h9.6V6M6.4 8.6h3.2" />;
}

/** Three dots, one under another: more that can be done. */
export function MoreIcon() {
    return <path d="M8 3.2v.1M8 7.95v.1M8 12.7v.1" strokeWidth="2.4" />;
}

/** An alarm clock: snoozing until a time. */
export function SnoozeIcon() {
    return (
        <>
            <circle cx="8" cy="8.8" r="5.2" />
            <path d="M8 6v2.8l1.8 1.2M2.6 4.2 4.6 2.4M13.4 4.2l-2-1.8" />
        </>
    );
}

/** A clock: a time something is set for, as a schedule's. */
export function ClockIcon() {
    return (
        <>
            <circle cx="8" cy="8" r="6" />
            <path d="M8 4.6V8l2.4 1.6" />
        </>
    );
}
