import {
    type CSSProperties,
    type MouseEvent,
    type PointerEvent,
    type ReactNode,
    type RefObject,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { api } from "../api";
import type { AndroidDisplay, DeviceState, Task } from "../api/types";
import {
    aspectOf,
    DEVICE_BUTTONS,
    DEVICE_WIDTH,
    type DeviceButtonKey,
    type DeviceStanding,
    deviceRestartTo,
    lostSaid,
    PHONE_SHAPE,
    type PictureSize,
} from "../devicePane";
import { useStore } from "../store";
import {
    type DeviceRead,
    type Pictures,
    useDeviceFrames,
    useDeviceInput,
    useDevicePictures,
    useDeviceStanding,
    useDeviceTask,
} from "../useDevicePane";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import {
    CloseIcon,
    DeviceBackIcon,
    DeviceHomeIcon,
    DeviceRecentsIcon,
    EndIcon,
    IconButton,
    PhoneIcon,
    PowerIcon,
    RunningDeviceIcon,
    VolumeDownIcon,
    VolumeUpIcon,
} from "./IconButton";
import { OnTheMac, onMacOnly } from "./OnTheMac";
import { Resizer } from "./Resizer";
import { Skeleton } from "./Skeleton";

export { useDeviceAsked } from "../useDevicePane";

/**
 * The Device pane beside the conversation: the task's Android emulator, live, its pictures
 * drawn and the user's taps, swipes, keys and its buttons passed back (`devicePane.ts`). Shown
 * while it is open for the task of the session on screen; its edge widens it.
 */
export function DeviceColumn({
    width,
    onResize,
}: {
    width: number;
    onResize(width: number): void;
}) {
    const task = useDeviceTask();
    if (task === null) {
        return null;
    }
    return (
        <>
            <Resizer
                label="Resize the device"
                width={width}
                limits={DEVICE_WIDTH}
                side="right"
                className="resizer-device"
                onResize={onResize}
            />
            {/* Each task its own: its emulator, its picture's shape, its fingers. */}
            {onMacOnly("device_show") ? (
                <aside className="device-pane" aria-label={`The Android emulator of ${task.name}`}>
                    <OnTheMac
                        said="The task's device is in Swarmed on the Mac."
                        className="pane-on-the-mac"
                    />
                </aside>
            ) : (
                <DevicePane key={task.id} task={task} />
            )}
        </>
    );
}

function DevicePane({ task }: { task: Task }) {
    const read = useDeviceStanding(task);
    const { standing, state } = read;
    const again = useRestart(task.id, state);
    const running = standing === "running";
    return (
        <aside className="device-pane" aria-label={`The Android emulator of ${task.name}`}>
            <Head task={task} standing={standing} state={state} />
            {again.to === "window" && <RestartBar again={again} />}
            <Stage task={task} read={read} again={again} />
            <div className="device-nav">
                {(["GoBack", "GoHome", "AppSwitch"] as const).map((button) => (
                    <HeldButton key={button} task={task.id} button={button} disabled={!running} />
                ))}
            </div>
        </aside>
    );
}

/**
 * The pane's head: the emulator, drawn moving while it boots or runs, and its serial while it
 * runs (a stopped one's port may go to another, since ports are held only while used); its power
 * and volume buttons; stopping it; and hiding the pane. Every button is always there, disabled
 * when it would do nothing, so that nothing moves as the emulator starts or stops.
 */
function Head(props: { task: Task; standing: DeviceStanding; state: DeviceState | null }) {
    const { task, standing, state } = props;
    const mark = task.devices.find((one) => one.platform === "android");
    const stopDevice = useStore((store) => store.stopDevice);
    const toggleDevicePane = useStore((store) => store.toggleDevicePane);
    const running = standing === "running";
    return (
        <div className="device-head">
            <svg className="device-badge device-pane-mark" viewBox="0 0 16 16" aria-hidden="true">
                {mark ? <RunningDeviceIcon platform="android" ready={mark.ready} /> : <PhoneIcon />}
            </svg>
            <p className="device-name">
                <span className="device-what">Android emulator</span>
                {state?.running && state.id && (
                    <span className="mono device-serial">{state.id}</span>
                )}
            </p>
            <HeldButton task={task.id} button="Power" disabled={!running} />
            <HeldButton task={task.id} button="AudioVolumeUp" disabled={!running} />
            <HeldButton task={task.id} button="AudioVolumeDown" disabled={!running} />
            <IconButton
                label="Stop the emulator. What was installed on it stays."
                disabled={standing === "stopped"}
                onClick={() => void stopDevice(api, task.id, "android")}
            >
                <EndIcon />
            </IconButton>
            <IconButton label="Hide the device" onClick={() => toggleDevicePane(task.id, false)}>
                <CloseIcon />
            </IconButton>
        </div>
    );
}

/** Each of the emulator's buttons, by its icon. */
const BUTTON_ICONS: Record<DeviceButtonKey, ReactNode> = {
    Power: <PowerIcon />,
    AudioVolumeUp: <VolumeUpIcon />,
    AudioVolumeDown: <VolumeDownIcon />,
    GoBack: <DeviceBackIcon />,
    GoHome: <DeviceHomeIcon />,
    AppSwitch: <DeviceRecentsIcon />,
};

/**
 * One of the emulator's buttons, pressed for as long as it is held, as a phone's is: held, Power
 * opens its menu. From the keyboard it is pressed and let go at once. Pressing it leaves the
 * keyboard where it was, so that typing into the emulator goes on after Back. Held as the
 * emulator stops running or the pane goes, it is let go then, before the pane asks for no more
 * pictures, as the picture's fingers are (`useDeviceInput`).
 */
function HeldButton(props: { task: number; button: DeviceButtonKey; disabled: boolean }) {
    const { task, button, disabled } = props;
    const held = useRef(false);
    const label = DEVICE_BUTTONS[button];
    const press = (down: boolean) =>
        void api.deviceKey(task, { key: button, down }).catch(() => {});
    useLayoutEffect(() => {
        if (disabled) {
            return;
        }
        return () => {
            if (held.current) {
                held.current = false;
                void api.deviceKey(task, { key: button, down: false }).catch(() => {});
            }
        };
    }, [disabled, task, button]);
    const letGo = () => {
        if (held.current) {
            held.current = false;
            press(false);
        }
    };
    return (
        <button
            type="button"
            className="icon-button"
            aria-label={label}
            title={label}
            disabled={disabled}
            onMouseDown={(event: MouseEvent) => event.preventDefault()}
            onPointerDown={(event: PointerEvent<HTMLButtonElement>) => {
                if (event.button === 0) {
                    held.current = true;
                    event.currentTarget.setPointerCapture(event.pointerId);
                    press(true);
                }
            }}
            onPointerUp={letGo}
            onPointerCancel={letGo}
            onClick={(event) => {
                // A click from the keyboard: the pointer's press was sent as it happened.
                if (event.detail === 0) {
                    press(true);
                    press(false);
                }
            }}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                {BUTTON_ICONS[button]}
            </svg>
        </button>
    );
}

/** Where the task's emulator would start again so that it is shown as the settings say. */
interface Restart {
    to: AndroidDisplay | null;
    restart(): void;
}

/**
 * The settings say to show the emulator another way than the one that runs was started:
 * stopping it and starting it again shows it that way, booted afresh. What was installed on it
 * stays.
 */
function useRestart(task: number, state: DeviceState | null): Restart {
    const display = useStore((store) => store.settings?.android_display ?? "pane");
    const stopDevice = useStore((store) => store.stopDevice);
    const openDevice = useStore((store) => store.openDevice);
    const to = deviceRestartTo(state, display);
    const restart = () =>
        void stopDevice(api, task, "android").then(() => openDevice(api, task, "android"));
    return { to, restart };
}

/** Offers to start the emulator again in a window of its own, as the settings now say. */
function RestartBar({ again }: { again: Restart }) {
    return (
        <div className="browser-dialog" role="status">
            <p className="browser-dialog-message">
                The settings show this emulator in a window of its own. It runs without one until it
                starts again, which boots it afresh: what runs on it now is closed, and what is
                installed on it stays.
            </p>
            <div className="browser-dialog-buttons">
                <button type="button" className="button" onClick={again.restart}>
                    Start it in a window
                </button>
            </div>
        </div>
    );
}

/** Where the picture is: the emulator's screen, or what stands in for it. */
function Stage(props: { task: Task; read: DeviceRead; again: Restart }) {
    const { task, read, again } = props;
    const { standing } = read;
    const stage = useRef<HTMLDivElement>(null);
    const pictures = useDevicePictures(task.id, standing, stage);
    return (
        <div ref={stage} className="device-stage">
            {standing === "stopped" && <Stopped task={task.id} />}
            {standing === "unread" && <Unread failed={read.failed ?? ""} again={read.again} />}
            {standing === "windowed" && <InItsWindow again={again} />}
            {(standing === "booting" || standing === "running") && (
                <Screen task={task.id} running={standing === "running"} pictures={pictures} />
            )}
        </div>
    );
}

/** The emulator does not run: it can be started, here or in its window as the settings say. */
function Stopped({ task }: { task: number }) {
    const words = useWords();
    const openDevice = useStore((store) => store.openDevice);
    const display = useStore((store) => store.settings?.android_display ?? "pane");
    const where =
        display === "pane"
            ? "Started, it is drawn here, with no window of its own."
            : "Started, it opens in a window of its own, as the settings say.";
    return (
        <div className="browser-standing">
            <p className="browser-said">
                This {words.terms.task}'s Android emulator is stopped. What was installed on it is
                kept for next time. {where}
            </p>
            <button
                type="button"
                className="button button-primary"
                onClick={() => void openDevice(api, task, "android")}
            >
                Start it
            </button>
        </div>
    );
}

/**
 * How the emulator runs could not be read, so the pane cannot tell whether to draw it: why, and
 * a way to read it again.
 */
function Unread({ failed, again }: { failed: string; again: () => void }) {
    const words = useWords();
    return (
        <div className="browser-standing" role="alert">
            <p className="browser-said">
                How this {words.terms.task}'s Android emulator runs could not be read: {failed}
            </p>
            <button type="button" className="button button-primary" onClick={again}>
                Try again
            </button>
        </div>
    );
}

/**
 * What stands in the picture's place for an emulator with a window of its own: the emulator
 * draws its screen there, which Swarmed cannot bring forward. Where the settings show it here,
 * it can start again here, booted afresh.
 */
function InItsWindow({ again }: { again: Restart }) {
    const words = useWords();
    return (
        <div className="browser-standing">
            <p className="browser-said">
                This {words.terms.task}'s Android emulator runs in a window of its own, drawn by the
                emulator itself, which Swarmed cannot bring forward.{" "}
                {capitalized(words.terms.agents)} reach it through adb either way.
            </p>
            {again.to === "pane" && (
                <>
                    <p className="browser-said">
                        The settings show it here. Started again here, it boots afresh: what runs on
                        it now is closed, and what is installed on it stays.
                    </p>
                    <button type="button" className="button button-primary" onClick={again.restart}>
                        Start it again here
                    </button>
                </>
            )}
        </div>
    );
}

/**
 * The emulator's screen, in its own shape, as large as the stage allows: a skeleton holds its
 * room while it boots and until its first picture, then its pictures are drawn over it, and the
 * pointer, the wheel and the keys act on it. A press takes the keyboard for it. Text that did
 * not all reach it, which types only plain ASCII, is said for a moment over its top.
 */
function Screen(props: { task: number; running: boolean; pictures: Pictures }) {
    const { task, running, pictures } = props;
    const [shape, setShape] = useState<PictureSize>(PHONE_SHAPE);
    const shapeNow = useRef<PictureSize>(PHONE_SHAPE);
    const screen = useRef<HTMLDivElement>(null);
    const picture = useRef<HTMLImageElement>(null);
    const keys = useRef<HTMLTextAreaElement>(null);
    const lost = useDeviceFrames(task, picture, shapeNow, setShape);
    const input = useDeviceInput(task, screen, shapeNow, keys, running);
    const style = { "--device-aspect": aspectOf(shape) } as CSSProperties;
    return (
        <div
            ref={screen}
            className="device-display"
            style={style}
            aria-busy={!running}
            {...(running ? input.pointer : {})}
        >
            <Skeleton className="device-skeleton" />
            {running ? (
                <Live picture={picture} keys={keys} keyboard={input.keyboard} />
            ) : (
                <p className="device-booting">Booting…</p>
            )}
            <p className="device-note" role="status">
                {input.note}
            </p>
            <PictureTrouble problem={pictures.problem} lost={lost} again={pictures.again} />
        </div>
    );
}

/**
 * Over the screen's foot, why its picture is not live, with a way to ask for it again: the core
 * refused to show it, or lost the link to the emulator, whose last picture stays drawn, not
 * dimmed, until the next one takes this away. Taking no room, it moves nothing. A press on it
 * is no finger on the emulator, and its button leaves the keyboard where it was.
 */
function PictureTrouble(props: { problem: string | null; lost: string | null; again: () => void }) {
    const { problem, lost, again } = props;
    if (problem === null && lost === null) {
        return null;
    }
    return (
        <div
            className="device-problem"
            role="alert"
            onPointerDown={(event) => event.stopPropagation()}
        >
            <p className="device-problem-said">{problem ?? lostSaid(lost ?? "")}</p>
            <button
                type="button"
                className="button"
                onMouseDown={(event) => event.preventDefault()}
                onClick={again}
            >
                {problem === null ? "Show it again" : "Try again"}
            </button>
        </div>
    );
}

/** The emulator's latest picture, and what takes the keys and the text typed for it. */
function Live(props: {
    picture: RefObject<HTMLImageElement | null>;
    keys: RefObject<HTMLTextAreaElement | null>;
    keyboard: ReturnType<typeof useDeviceInput>["keyboard"];
}) {
    return (
        <>
            {/* Hidden until the first picture comes, the skeleton under it showing meanwhile. */}
            <img ref={props.picture} alt="" draggable={false} hidden />
            <textarea
                ref={props.keys}
                className="device-keys"
                aria-label="The emulator's screen: what you type here goes to it"
                {...props.keyboard}
            />
        </>
    );
}
