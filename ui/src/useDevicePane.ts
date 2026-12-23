// The Device pane's hooks: how the task's Android emulator stands, asking for its pictures while
// the pane is on screen and the window shows, drawing each as it comes, and passing the user's
// fingers, keys, text and scrolls on, saying when text did not all reach it, and letting go of
// what is held when the pane can no longer hear it lift. What they decide is in `devicePane.ts`,
// where it is tested; here it is only acted on.

import {
    type ClipboardEvent,
    type CompositionEvent,
    type FormEvent,
    type KeyboardEvent,
    type MouseEvent,
    type PointerEvent,
    type RefObject,
    useCallback,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
    type WheelEvent,
} from "react";
import { api } from "./api";
import type { DeviceState, DeviceWheel, Task, Viewport } from "./api/types";
import { type Box, sameViewport, viewportOf } from "./browser";
import {
    addedWheel,
    asksAgainAfter,
    aspectOf,
    type DeviceStanding,
    deviceAskedFor,
    deviceKeyOf,
    deviceStanding,
    type Fingers,
    fingersLetGo,
    frameOf,
    type KeysDown,
    keysLetGo,
    leftOutNote,
    NO_FINGERS,
    NO_KEYS,
    type PictureSize,
    pictureLost,
    pressesFinger,
    showsPictures,
    touchOf,
    wheelOf,
} from "./devicePane";
import { showsAgainOnLink } from "./remoteAccess";
import { useStore } from "./store";
import { findSession, findSessionHome } from "./tree";
import { useEventsLagged } from "./useEventsLagged";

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

/** How the task's emulator stands for the pane, as `useDeviceStanding` reads it. */
export interface DeviceRead {
    standing: DeviceStanding;
    /** What the core last said of it; `null` while not read, and once a read failed. */
    state: DeviceState | null;
    /** Why the latest read failed; `null` once one did not. */
    failed: string | null;
    /** Reads it again. */
    again(): void;
}

/**
 * How the task's emulator stands for the pane, and what the core last said of it: read again
 * whenever its mark in the tree or the display setting changes, and when asked, only the latest
 * answer taken. A read that failed says why, until one does not.
 */
export function useDeviceStanding(task: Task): DeviceRead {
    const mark = task.devices.find((one) => one.platform === "android");
    const starting = useStore(
        (state) => state.devicesStarting[task.id]?.includes("android") ?? false,
    );
    const display = useStore((state) => state.settings?.android_display ?? "pane");
    const [state, setState] = useState<DeviceState | null>(null);
    const [failed, setFailed] = useState<string | null>(null);
    const [asked, setAsked] = useState(0);
    const runs = mark !== undefined;
    const ready = mark?.ready ?? false;
    // biome-ignore lint/correctness/useExhaustiveDependencies: read again as it starts, boots or stops, as the setting changes, and when asked
    useEffect(() => {
        let current = true;
        api.deviceState(task.id, "android").then(
            (read) => {
                if (current) {
                    setState(read);
                    setFailed(null);
                }
            },
            (error: unknown) => {
                if (current) {
                    setState(null);
                    setFailed(String(error));
                }
            },
        );
        return () => {
            current = false;
        };
    }, [task.id, runs, ready, starting, display, asked]);
    const windowed = state?.windowed ?? null;
    return {
        standing: deviceStanding(mark, starting, windowed, failed !== null),
        state,
        failed,
        again: () => setAsked((count) => count + 1),
    };
}

/**
 * Calls `changed` whenever the screen's density changes, as when the window moves to a display
 * of another: that changes no size, so no `ResizeObserver` hears it. Returns how to stop.
 */
function onDensityChange(changed: () => void): () => void {
    let media: MediaQueryList | null = null;
    const watch = () => {
        media?.removeEventListener("change", heard);
        media = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
        media.addEventListener("change", heard);
    };
    const heard = () => {
        changed();
        watch();
    };
    watch();
    return () => media?.removeEventListener("change", heard);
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

/**
 * The room `stage` gives the picture once its size settles, at the screen's density: measured
 * again as its size changes, and as the density does.
 */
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
        const stopWatching = onDensityChange(measure);
        return () => {
            observer.disconnect();
            stopWatching();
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
 * (`showsPictures`), again at a new room once its size settles, again once another window hid
 * them (`asksAgainAfter`) or on a new link to the Mac (`showsAgainOnLink`), and for none once
 * they are not: the emulator stopped, the window hidden, or the pane gone.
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
    useAskedAgainAfterHiding(task, showing, () => setAsked((count) => count + 1));
    // A new link to the Mac: it hid the pictures while this device had none, and its `hidden`
    // went by. Never this pane's own hide, which says nothing of a link.
    useEventsLagged(() => {
        if (showsAgainOnLink(api.remote, "device_show", showing)) {
            setAsked((count) => count + 1);
        }
    });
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
 * Calls `again` whenever another window hid the pictures of `task`'s emulator while this pane
 * shows them (`showing`), read as it is when heard: its own hide comes once it no longer does.
 */
function useAskedAgainAfterHiding(task: number, showing: boolean, again: () => void) {
    const shows = useRef(showing);
    shows.current = showing;
    const told = useRef(again);
    told.current = again;
    useEffect(() => {
        const subscription = api.onDeviceEvent((event) => {
            if (asksAgainAfter(event, task, shows.current)) {
                told.current();
            }
        });
        return () => void subscription.then((unsubscribe) => unsubscribe());
    }, [task]);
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
 * Text for the emulator other than its keys: a paste, an input method's text once composed, and
 * text put in otherwise (dictation, the emoji picker, a text replacement); and what the pane
 * says of text that did not all reach it, typed so or by a key.
 */
function useDeviceText(task: number) {
    const leftOut = useLeftOutNote();
    const composing = useRef(false);
    const typed = (text: string) => {
        leftOut.sent(text);
        return text && void api.deviceText(task, text).catch(ignore);
    };
    const handlers = {
        onPaste: (event: ClipboardEvent<HTMLTextAreaElement>) => {
            event.preventDefault();
            typed(event.clipboardData.getData("text/plain"));
        },
        onCompositionStart: () => {
            composing.current = true;
        },
        onCompositionEnd: (event: CompositionEvent<HTMLTextAreaElement>) => {
            composing.current = false;
            typed(event.data);
            event.currentTarget.value = "";
        },
        // What a key sent puts in is held back with its key: only text put in otherwise is here.
        onInput: (event: FormEvent<HTMLTextAreaElement>) => {
            const native = event.nativeEvent as Partial<InputEvent>;
            if (composing.current || native.isComposing === true) {
                return;
            }
            const text = event.currentTarget.value;
            event.currentTarget.value = "";
            typed(text);
        },
    };
    return { handlers, typed, noted: leftOut.sent, note: leftOut.note };
}

/**
 * What the keys and text do on the picture, passed on to the emulator (`useDeviceText`); what
 * the pane says of text that did not all reach it; and letting go of every key sent down, for
 * when the picture can no longer hear them lift.
 */
function useDeviceKeyboard(task: number) {
    const text = useDeviceText(task);
    const down = useRef<KeysDown>(NO_KEYS);
    const letGo = useCallback(() => {
        for (const key of keysLetGo(down.current)) {
            void api.deviceKey(task, key).catch(ignore);
        }
        down.current = NO_KEYS;
    }, [task]);
    const key = (kind: "down" | "up") => (event: KeyboardEvent<HTMLTextAreaElement>) => {
        const { key: name, code, altKey, metaKey, nativeEvent } = event;
        const like = { key: name, code, altKey, metaKey, isComposing: nativeEvent.isComposing };
        const heard = deviceKeyOf(
            kind,
            { ...like, defaultPrevented: nativeEvent.defaultPrevented },
            down.current,
        );
        down.current = heard.down;
        if (heard.sent === null) {
            return;
        }
        event.preventDefault();
        if ("text" in heard.sent) {
            text.typed(heard.sent.text);
            return;
        }
        void api.deviceKey(task, heard.sent.key).catch(ignore);
        if (heard.sent.key.down && [...name].length === 1) {
            text.noted(name);
        }
    };
    const keyboard = {
        ...text.handlers,
        onKeyDown: key("down"),
        onKeyUp: key("up"),
        onBlur: letGo,
    };
    return { keyboard, note: text.note, letGo };
}

/** Where the picture's room is on screen. */
function boxOf(screen: RefObject<HTMLDivElement | null>): Box {
    return screen.current?.getBoundingClientRect() ?? { left: 0, top: 0, width: 1, height: 1 };
}

/**
 * What the pointer does on the picture, passed on as the emulator's fingers, and letting go of
 * every finger pressed, for when the picture can no longer hear them lift. A press takes the
 * keyboard for the picture; the mouse's other buttons than its main one press nothing.
 */
function useDevicePointer(
    task: number,
    screen: RefObject<HTMLDivElement | null>,
    shape: RefObject<PictureSize>,
    keys: RefObject<HTMLTextAreaElement | null>,
) {
    const fingers = useRef<Fingers>(NO_FINGERS);
    const moved = useRef(new Map<number, number>());
    const letGo = useCallback(() => {
        for (const touch of fingersLetGo(fingers.current)) {
            void api.deviceTouch(task, touch).catch(ignore);
        }
        fingers.current = NO_FINGERS;
        moved.current.clear();
    }, [task]);
    const send = (kind: "down" | "move" | "up" | "cancel", event: PointerEvent<HTMLDivElement>) => {
        const where = { box: boxOf(screen), picture: shape.current };
        const touched = touchOf(kind, event.pointerId, event, where, fingers.current);
        fingers.current = touched.fingers;
        if (touched.touch) {
            void api.deviceTouch(task, touched.touch).catch(ignore);
        }
    };
    const handlers = {
        onPointerDown: (event: PointerEvent<HTMLDivElement>) => {
            if (!pressesFinger(event)) {
                return;
            }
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
        onContextMenu: (event: MouseEvent<HTMLDivElement>) => event.preventDefault(),
    };
    return { handlers, letGo };
}

/**
 * The wheel on the picture, passed on once per frame of the screen with the scrolls of that
 * frame added up (`addedWheel`), as a finger's moves are passed on at most so often; and
 * dropping a scroll not passed on yet, for when the picture goes.
 */
function useDeviceWheel(
    task: number,
    screen: RefObject<HTMLDivElement | null>,
    shape: RefObject<PictureSize>,
) {
    const pending = useRef<DeviceWheel | null>(null);
    const frame = useRef(0);
    const letGo = useCallback(() => {
        cancelAnimationFrame(frame.current);
        pending.current = null;
    }, []);
    const onWheel = (event: WheelEvent<HTMLDivElement>) => {
        const wheel = wheelOf(event, boxOf(screen), shape.current);
        if (wheel === null) {
            return;
        }
        const first = pending.current === null;
        pending.current = addedWheel(pending.current, wheel);
        if (first) {
            frame.current = requestAnimationFrame(() => {
                const scroll = pending.current;
                pending.current = null;
                if (scroll) {
                    void api.deviceWheel(task, scroll).catch(ignore);
                }
            });
        }
    };
    return { onWheel, letGo };
}

/**
 * What the pointer, the wheel and the keys do on the picture, passed on to the emulator, and
 * what the pane says of text that did not all reach it. Whatever is held on the emulator is let
 * go when the picture can no longer hear it lift: the keys when the picture or the window loses
 * the keyboard, and the keys and fingers when the emulator stops running or the pane goes.
 * That is a layout effect's cleanup, so that it comes before the pane asks for no more pictures
 * (`useDevicePictures`), whose effect is passive and so is cleaned up after it.
 */
export function useDeviceInput(
    task: number,
    screen: RefObject<HTMLDivElement | null>,
    shape: RefObject<PictureSize>,
    keys: RefObject<HTMLTextAreaElement | null>,
    running: boolean,
) {
    const pointer = useDevicePointer(task, screen, shape, keys);
    const wheel = useDeviceWheel(task, screen, shape);
    const { keyboard, note, letGo: keysUp } = useDeviceKeyboard(task);
    const fingersUp = pointer.letGo;
    const wheelDropped = wheel.letGo;
    useLayoutEffect(() => {
        if (!running) {
            return;
        }
        return () => {
            fingersUp();
            keysUp();
            wheelDropped();
        };
    }, [running, fingersUp, keysUp, wheelDropped]);
    useEffect(() => {
        window.addEventListener("blur", keysUp);
        return () => window.removeEventListener("blur", keysUp);
    }, [keysUp]);
    return { pointer: { ...pointer.handlers, onWheel: wheel.onWheel }, keyboard, note };
}
