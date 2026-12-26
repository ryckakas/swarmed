import { type Finger, lifted, pressing, pressTold, wentDown } from "../safePress";

// A long press on the phone screens, told from a tap and from scrolling, and the presses that are
// nobody's because what they would land on only just came under the finger. `useHold.ts` tells it
// what the browser says; without a page of its own, so that it can be tested.
//
// Android says that something was pressed long (`contextmenu`), as does a screen reader, and a
// right click. iOS never does, so the time is measured here as well, and whichever comes first
// opens the sheet.
//
// The finger is still on the glass as the sheet comes up under it, and what the browser tells as it
// is lifted would press whatever lies there by then: the sheet, what is beside it, the row again.
// So would the second tap of a double tap, on what the first one brought or uncovered. Both are
// stopped for the whole page by one rule (`isStray`). `SafePresses` keeps its own, longer watch
// over what must not be pressed by mistake.
//
// A finger that comes down to stop a gliding box means that alone, and not what it happens to lie
// on. A browser may tell a press of it all the same, which the same rule stops, but only in a box
// that asked for it (`stopsOnly`): one can also move by itself, as a conversation does while its
// agent writes, and a tap on that, or on what lies over it, is meant.

/** How long, in milliseconds, a finger rests on a row until that is a long press. */
export const HOLD_MS = 500;

/** How far, in CSS pixels, a finger that rests may move: less than a browser takes for scrolling. */
export const RESTS_WITHIN = 10;

/** How long, in milliseconds, after a list last moved a finger still comes down to stop it. */
export const GLIDES_FOR_MS = 150;

/** How soon, in milliseconds, after a tap another is the second of a double tap. */
export const SECOND_TAP_MS = 300;

/** A finger, or a mouse's button, going down. */
export interface Down {
    id: number;
    x: number;
    y: number;
    at: number;
    /** Whether no other was on the glass (`isPrimary`). */
    alone: boolean;
    /** Whether it is a finger or a pen: a mouse has a right button for this. */
    touches: boolean;
}

/** The fingers on a page. Every time is an event's own (`timeStamp`). */
export class Fingers {
    private fingers: Finger[] = [];
    /** The one that went down last. */
    private last: Down | null = null;
    /** Whether that one may still become a long press. */
    private rests = false;
    /** What is called once it was one: that of the row it went down on, if that has any. */
    private aimedAt: (() => void) | null = null;
    private timer: ReturnType<typeof setTimeout> | undefined;
    private scrolledAt = Number.NEGATIVE_INFINITY;
    private changedAt = Number.NEGATIVE_INFINITY;
    /** The boxes that asked for it (`stopsOnly`), and when each last moved. */
    private readonly boxes = new Map<unknown, number>();
    /** Those of them that glided as the fingers still to press something came down. */
    private stopped: unknown[] = [];

    down(finger: Down) {
        this.letGo();
        // One that goes down alone ends whatever was still to come of those before it.
        this.fingers = wentDown(finger.alone ? [] : this.fingers, finger.id, finger.at, false);
        this.last = finger;
        const glides = (movedAt: number) => finger.touches && finger.at - movedAt < GLIDES_FOR_MS;
        this.rests = finger.alone && finger.touches && !glides(this.scrolledAt);
        const gliding = [...this.boxes].filter(([, movedAt]) => glides(movedAt));
        this.stopped = [...(finger.alone ? [] : this.stopped), ...gliding.map(([box]) => box)];
    }

    moved(id: number, x: number, y: number) {
        const { last } = this;
        if (last?.id === id && Math.hypot(x - last.x, y - last.y) >= RESTS_WITHIN) {
            this.letGo();
        }
    }

    /** It was lifted, or the browser took it for scrolling. */
    up(id: number, at: number) {
        this.fingers = lifted(this.fingers, id, at);
        if (this.last?.id === id) {
            this.letGo();
        }
    }

    /** Something moved under the fingers: `box`, as the browser names it. */
    scrolled(at: number, box: unknown = null) {
        this.scrolledAt = at;
        if (this.boxes.has(box)) {
            this.boxes.set(box, at);
        }
        this.letGo();
    }

    /**
     * Has a finger that comes down while `box` glides only stop it, and press nothing in it, until
     * what this returns is called.
     */
    stopsOnly(box: unknown): () => void {
        this.boxes.set(box, Number.NEGATIVE_INFINITY);
        return () => {
            this.boxes.delete(box);
        };
    }

    /**
     * What the finger that just went down lies on can be pressed long: `held` is called once it
     * was. Returns what calls that off, as when it goes.
     */
    hold(held: () => void): () => void {
        const { last } = this;
        if (last === null || !this.rests) {
            return () => undefined;
        }
        this.aimedAt = held;
        const timer = setTimeout(() => this.reached(last.at + HOLD_MS), HOLD_MS);
        this.timer = timer;
        return () => {
            if (this.timer === timer) {
                this.letGo();
            }
        };
    }

    /**
     * The browser took something at `at` for a long press or a right click, on what `held` is
     * for. Of a finger it counts only while that rests, as the browser does not know what else
     * speaks against it, and for the row the finger went down on, as the browser gives it to one
     * close by. Anything else that asks, a mouse, a key or a screen reader, means it.
     */
    asksForMore(at: number, held: () => void) {
        if (this.last?.touches === true && pressing(this.fingers, at).length > 0) {
            this.reached(at);
            return;
        }
        this.spent(at);
        held();
    }

    /** What lies under the fingers is another thing since `at`: a sheet came, changed or went. */
    changed(at: number) {
        this.changedAt = at;
    }

    /**
     * Whether a press told at `at` is nobody's: its finger went down before what is on the screen
     * came there, or so soon after that it is the second tap of a double tap; or it came down to
     * stop a box that asked for it, and what is pressed lies `within` that. Never one that comes
     * with no finger, as a screen reader's.
     */
    isStray(at: number, within: (box: unknown) => boolean = () => false): boolean {
        const downs = pressing(this.fingers, at).map((finger) => finger.down);
        if (downs.length === 0) {
            return false;
        }
        return Math.min(...downs) < this.changedAt + SECOND_TAP_MS || this.stopped.some(within);
    }

    /** A press was told, which was all that was to come of the fingers lifted. */
    told() {
        this.fingers = pressTold(this.fingers);
    }

    /** The finger that rests was long enough on what it went down on. */
    private reached(at: number) {
        const { aimedAt } = this;
        if (aimedAt !== null) {
            this.spent(at);
            aimedAt();
        }
    }

    /** The finger that rests did what it was to do, and presses nothing any more. */
    private spent(at: number) {
        this.letGo();
        this.changed(at);
    }

    private letGo() {
        clearTimeout(this.timer);
        this.rests = false;
        this.aimedAt = null;
    }
}
