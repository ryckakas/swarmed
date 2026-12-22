// The Device pane's hooks: how the task's Android emulator stands, asking for its pictures while
// the pane is on screen and the window shows, drawing each as it comes, and passing the user's
// fingers, keys and scrolls on, saying when text did not all reach it. What they decide is in
// `devicePane.ts`, where it is tested; here it is only acted on.

import {
    type ClipboardEvent,
    type CompositionEvent,
    type KeyboardEvent,
    type MouseEvent,
    type PointerEvent,
    type RefObject,
    useCallback,
    useEffect,
    useRef,
    useState,
    type WheelEvent,
} from "react";
import { api } from "./api";
import type { DeviceState, Task, Viewport } from "./api/types";
import { type Box, sameViewport, viewportOf } from "./browser";
import {
    aspectOf,
    type DeviceStanding,
    deviceAskedFor,
    deviceKeyOf,
    deviceStanding,
    type Fingers,
    frameOf,
    leftOutNote,
    NO_FINGERS,
    type PictureSize,
    pictureLost,
    showsPictures,
    touchOf,
    wheelOf,
} from "./devicePane";
import { useStore } from "./store";
import { findSession, findSessionHome } from "./tree";

/** How often a finger's moves are passed on at most: smooth enough for a swipe, not a flood. */
const MOVE_EVERY_MS = 16;

/** How long the pane waits for its size to settle before asking pictures of another. */
const RESIZE_SETTLE_MS = 120;

/** How long the pane says that text did not all reach the emulator. */
const NOTE_MS = 6000;

/** The task of the session on screen, if its Device pane is open. */
export function useDeviceTask(): Task | null {
    const opened = useStore((state) => state.devicePaneOpen);
    const projects = useStore((state) => state.projects);
    const selected = useStore((state) => state.selectedSessionId);
    const session = findSession(projects, selected);
    const home = session && findSessionHome(projects, session);
    return home && opened.includes(home.task.id) ? home.task : null;
}

/**
 * Opens the Device pane when an agent of the task on screen asks to show its Android emulator
 * (`show_browser` with the device), in pane display. Mounted with the window, so that a closed
 * pane opens too.
 */
export function useDeviceAsked() {
    useEffect(() => {
        const subscription = api.onDeviceEvent((event) => {
            const { projects, selectedSessionId, toggleDevicePane } = useStore.getState();
            const session = findSession(projects, selectedSessionId);
            const home = session && findSessionHome(projects, session);
            const asked = deviceAskedFor(event, home ? home.task.id : null);
            if (asked !== null) {
                toggleDevicePane(asked, true);
            }
        });
        return () => void subscription.then((unsubscribe) => unsubscribe());
    }, []);
}

/**
 * How the task's emulator stands for the pane, and what the core last said of it: read again
 * whenever its mark in the tree or the display setting changes, only the latest answer taken.
 */
export function useDeviceStanding(task: Task): {
    standing: DeviceStanding;
    state: DeviceState | null;
} {
    const mark = task.devices.find((one) => one.platform === "android");
    const starting = useStore(
        (state) => state.devicesStarting[task.id]?.includes("android") ?? false,
    );
    const display = useStore((state) => state.settings?.android_display ?? "pane");
    const [state, setState] = useState<DeviceState | null>(null);
    const runs = mark !== undefined;
    const ready = mark?.ready ?? false;
    // biome-ignore lint/correctness/useExhaustiveDependencies: read again as it starts, boots or stops, and as the setting changes
    useEffect(() => {
        let current = true;
        api.deviceState(task.id, "android").then(
            (read) => current && setState(read),
            () => {},
        );
        return () => {
            current = false;
        };
    }, [task.id, runs, ready, starting, display]);
    return { standing: deviceStanding(mark, starting, state?.windowed ?? null), state };
}

/** Whether the window is shown: no pictures are asked for while it is hidden. */
function useWindowVisible(): boolean {
    const [visible, setVisible] = useState(() => document.visibilityState === "visible");
    useEffect(() => {
        const changed = () => setVisible(document.visibilityState === "visible");
        document.addEventListener("visibilitychange", changed);
        return () => document.removeEventListener("visibilitychange", changed);
    }, []);
    return visible;
}

/** The room `stage` gives the picture once its size settles, at the screen's density. */
function useSettledRoom(stage: RefObject<HTMLElement | null>): Viewport | null {
    const [room, setRoom] = useState<Viewport | null>(null);
    useEffect(() => {
        const element = stage.current;
        if (!element) {
            return;
        }
        let timer: ReturnType<typeof setTimeout> | undefined;
        const measure = () => {
            clearTimeout(timer);
            timer = setTimeout(() => {
                const { width, height } = element.getBoundingClientRect();
                const next = viewportOf(width, height, window.devicePixelRatio);
                setRoom((was) => (sameViewport(was, next) ? was : next));
            }, RESIZE_SETTLE_MS);
        };
        const observer = new ResizeObserver(measure);
        observer.observe(element);
        return () => {
            observer.disconnect();
            clearTimeout(timer);
        };
    }, [stage]);
    return room;
}

/** Asking for pictures, as `useDevicePictures` does it: why the core refused, and asking again. */
export interface Pictures {
    problem: string | null;
    again(): void;
}

/**
 * Asks the core for the emulator's pictures at the room the pane gives while they are drawn
 * (`showsPictures`), again at a new room once its size settles, and for none once they are
 * not: the emulator stopped, the window hidden, or the pane gone.
 */
export function useDevicePictures(
    task: number,
    standing: DeviceStanding,
    stage: RefObject<HTMLElement | null>,
): Pictures {
    const room = useSettledRoom(stage);
    const visible = useWindowVisible();
    const showing = showsPictures(standing, visible) && room !== null;
    const [problem, setProblem] = useState<string | null>(null);
    const [asked, setAsked] = useState(0);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked again on `again`
    useEffect(() => {
        if (!(showing && room)) {
            return;
        }
        let current = true;
        api.deviceShow(task, room).then(
            () => current && setProblem(null),
            (error: unknown) => current && setProblem(String(error)),
        );
        return () => {
            current = false;
        };
    }, [task, showing, room, asked]);
    useEffect(() => {
        if (!showing) {
            return;
        }
        return () => void api.deviceHide(task).catch(() => {});
    }, [task, showing]);
    return { problem: showing ? problem : null, again: () => setAsked((count) => count + 1) };
}

/**
 * Draws each of the emulator's pictures as it comes, without a render of the pane; the shape of
 * its screen is told only when it changes, as the emulator's first picture says it. Says why
 * the picture is no longer live once the core lost the link to the emulator, until the next
 * picture comes (`pictureLost`): the last one stays drawn meanwhile.
 */
export function useDeviceFrames(
    task: number,
    picture: RefObject<HTMLImageElement | null>,
    shape: RefObject<PictureSize>,
    reshaped: (size: PictureSize) => void,
): string | null {
    const told = useRef(reshaped);
    told.current = reshaped;
    const [lost, setLost] = useState<string | null>(null);
    const lostNow = useRef<string | null>(null);
    useEffect(() => {
        const subscription = api.onDeviceEvent((event) => {
            const stillLost = pictureLost(lostNow.current, event, task);
            if (stillLost !== lostNow.current) {
                lostNow.current = stillLost;
                setLost(stillLost);
            }
            const frame = frameOf(event, task);
            if (frame === null) {
                return;
            }
            if (aspectOf(frame.size) !== aspectOf(shape.current)) {
                shape.current = frame.size;
                told.current(frame.size);
            }
            if (picture.current) {
                picture.current.src = `data:image/jpeg;base64,${frame.data}`;
                picture.current.hidden = false;
            }
        });
        return () => void subscription.then((unsubscribe) => unsubscribe());
    }, [task, picture, shape]);
    return lost;
}

/**
 * What the pane says for a moment when text sent to the emulator did not all reach it, since it
 * types only plain ASCII: of the latest such text, until `NOTE_MS` after it.
 */
function useLeftOutNote() {
    const [note, setNote] = useState<string | null>(null);
    const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
    useEffect(() => () => clearTimeout(timer.current), []);
    const sent = useCallback((text: string) => {
        const said = leftOutNote(text);
        if (said === null) {
            return;
        }
        setNote(said);
        clearTimeout(timer.current);
        timer.current = setTimeout(() => setNote(null), NOTE_MS);
    }, []);
    return { note, sent };
}

/** A call to the emulator whose refusal says nothing new: the pane says why it has no pictures. */
const ignore = () => {};

/**
 * What the keys, a paste and an input method's text do on the picture, passed on to the
 * emulator, and what the pane says of text that did not all reach it.
 */
function useDeviceKeyboard(task: number) {
    const leftOut = useLeftOutNote();
    const key = (kind: "down" | "up") => (event: KeyboardEvent<HTMLTextAreaElement>) => {
        const { key: name, metaKey, nativeEvent } = event;
        const input = deviceKeyOf(kind, {
            key: name,
            metaKey,
            isComposing: nativeEvent.isComposing,
            defaultPrevented: nativeEvent.defaultPrevented,
        });
        if (input !== null) {
            event.preventDefault();
            void api.deviceKey(task, input).catch(ignore);
            if (input.down && [...name].length === 1) {
                leftOut.sent(name);
            }
        }
    };
    const typed = (text: string) => {
        leftOut.sent(text);
        return text && void api.deviceText(task, text).catch(ignore);
    };
    const keyboard = {
        onKeyDown: key("down"),
        onKeyUp: key("up"),
        onPaste: (event: ClipboardEvent<HTMLTextAreaElement>) => {
            event.preventDefault();
            typed(event.clipboardData.getData("text/plain"));
        },
        onCompositionEnd: (event: CompositionEvent<HTMLTextAreaElement>) => {
            typed(event.data);
            event.currentTarget.value = "";
        },
    };
    return { keyboard, note: leftOut.note };
}

/**
 * What the pointer, the wheel and the keys do on the picture, passed on to the emulator, and
 * what the pane says of text that did not all reach it.
 */
export function useDeviceInput(
    task: number,
    screen: RefObject<HTMLDivElement | null>,
    shape: RefObject<PictureSize>,
    keys: RefObject<HTMLTextAreaElement | null>,
) {
    const fingers = useRef<Fingers>(NO_FINGERS);
    const moved = useRef(new Map<number, number>());
    const { keyboard, note } = useDeviceKeyboard(task);
    const box = (): Box => {
        const rect = screen.current?.getBoundingClientRect();
        return rect ?? { left: 0, top: 0, width: 1, height: 1 };
    };
    const send = (kind: "down" | "move" | "up" | "cancel", event: PointerEvent<HTMLDivElement>) => {
        const where = { box: box(), picture: shape.current };
        const touched = touchOf(kind, event.pointerId, event, where, fingers.current);
        fingers.current = touched.fingers;
        if (touched.touch) {
            void api.deviceTouch(task, touched.touch).catch(ignore);
        }
    };
    const pointer = {
        onPointerDown: (event: PointerEvent<HTMLDivElement>) => {
            event.preventDefault();
            keys.current?.focus();
            event.currentTarget.setPointerCapture(event.pointerId);
            moved.current.set(event.pointerId, event.timeStamp);
            send("down", event);
        },
        onPointerMove: (event: PointerEvent<HTMLDivElement>) => {
            const last = moved.current.get(event.pointerId);
            if (last !== undefined && event.timeStamp - last >= MOVE_EVERY_MS) {
                moved.current.set(event.pointerId, event.timeStamp);
                send("move", event);
            }
        },
        onPointerUp: (event: PointerEvent<HTMLDivElement>) => {
            moved.current.delete(event.pointerId);
            send("up", event);
        },
        onPointerCancel: (event: PointerEvent<HTMLDivElement>) => {
            moved.current.delete(event.pointerId);
            send("cancel", event);
        },
        onWheel: (event: WheelEvent<HTMLDivElement>) => {
            const wheel = wheelOf(event, box(), shape.current);
            if (wheel) {
                void api.deviceWheel(task, wheel).catch(ignore);
            }
        },
        onContextMenu: (event: MouseEvent<HTMLDivElement>) => event.preventDefault(),
    };
    return { pointer, keyboard, note };
}
