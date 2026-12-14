/**
 * The game as the launcher holds it: a world, drawn into whichever canvas it is attached to.
 *
 * The world outlives its canvas: when the panel folds or New brood goes, the game is detached,
 * paused, and found as it was on the next attach. It outlives the app run too: it is saved
 * (`run.ts`) whenever it stops running (a pause, a blur, a hidden document, detaching, its end),
 * every `RUN.saveEvery` seconds of play while it runs, and as the page goes, so quitting in the
 * middle of play loses at most that much. Game over clears the save, and so does every new run
 * (`startsRun`): from the title or game over, or by R once the player said they are sure. It
 * pauses by itself whenever the player could not be playing: the canvas loses focus (a click into
 * the box, another window), the document is hidden, or it is detached; P and Escape pause from the
 * keyboard. It never resumes by itself, not on attach and not on focus: only P, Enter, Space or a
 * click on the canvas does, so the player is never killed by a game that started without them.
 *
 * Each frame plays what the world asked to be heard since the last (`takeCues`), and hums the beam
 * while it burns, through the game's speaker (`audio.ts`), which opens on the first key or click a
 * browser allows it to and rests when nothing plays. M turns the sound off and on, kept as the
 * best is, and so does the launcher's button (`setSound`), which hears of every change
 * (`watchSound`) to show it; the hum stops whenever the loop does. The launcher's restart button
 * (`restart`) is R: it hands the canvas the keyboard first, so the question R asks during a run is
 * answered in the game, by Enter or Escape, never by the text box the keyboard was in.
 *
 * The frame loop runs only while the game is attached, its canvas has focus, the document is
 * shown and the world is running (a banner or play, not paused): an idle game costs nothing.
 * Every other change (a key on the title, a pause) draws one frame and stops. Focus and
 * visibility are read as they are whenever that is decided, never waited for as events, so
 * attaching again to a canvas that already has focus (React's StrictMode attaches twice) changes
 * nothing; attaching never starts the loop anyway, since a detached world is never running.
 */

import { loadSound, Speaker, saveSound } from "./audio";
import { saveBest } from "./best";
import { drawWorld } from "./draw";
import type { Game } from "./index";
import { type Action, actionFor, isHeld, noInput } from "./input";
import { startLoop } from "./loop";
import { clearRun, saveRun } from "./run";
import { art } from "./sprites";
import { beaming } from "./supers";
import { RUN, SCREEN } from "./tuning";
import { isRunning, pause, press, resume, startsRun, step, takeCues, type World } from "./world";

/** A game playing `world`, which keeps `world.best` once it beats what was kept. */
export function createGame(world: World): Game {
    return new Play(world);
}

/**
 * The game and its listeners. It is its own listener (`handleEvent`), so attaching adds no
 * closures, and one abort drops every listener at once.
 */
class Play implements Game, EventListenerObject {
    private readonly world: World;
    private readonly input = noInput();
    private readonly speaker = new Speaker(loadSound());
    private readonly soundWatchers = new Set<() => void>();
    private canvas: HTMLCanvasElement | null = null;
    private context: CanvasRenderingContext2D | null = null;
    private listening: AbortController | null = null;
    private stopLoop: (() => void) | null = null;
    private kept: number;
    /** The world's time when it was last saved or cleared. */
    private savedAt: number;
    /** Whether the world was running when last looked at, to save it as it stops. */
    private wasRunning: boolean;

    constructor(world: World) {
        this.world = world;
        this.kept = world.best;
        this.savedAt = world.time;
        this.wasRunning = isRunning(world);
    }

    attach(canvas: HTMLCanvasElement): void {
        if (canvas === this.canvas) {
            return;
        }
        this.detach();
        this.canvas = canvas;
        if (canvas.width !== SCREEN.width || canvas.height !== SCREEN.height) {
            canvas.width = SCREEN.width;
            canvas.height = SCREEN.height;
        }
        if (!canvas.hasAttribute("tabindex")) {
            canvas.tabIndex = 0;
        }
        this.context = canvas.getContext("2d");
        if (this.context) {
            this.context.imageSmoothingEnabled = false;
        }
        this.listening = new AbortController();
        const options = { signal: this.listening.signal };
        for (const type of ["keydown", "keyup", "blur", "click"]) {
            canvas.addEventListener(type, this, options);
        }
        canvas.ownerDocument.addEventListener("visibilitychange", this, options);
        canvas.ownerDocument.defaultView?.addEventListener("pagehide", this, options);
        this.render();
    }

    detach(): void {
        pause(this.world);
        this.keepRun();
        this.release();
        this.stopLoop?.();
        this.stopLoop = null;
        this.speaker.hush();
        this.listening?.abort();
        this.listening = null;
        this.keepBest();
        this.canvas = null;
        this.context = null;
    }

    pause(): void {
        pause(this.world);
        this.changed();
    }

    get sound(): boolean {
        return this.speaker.on;
    }

    setSound(on: boolean): void {
        if (on !== this.speaker.on) {
            this.toggleSound();
            this.changed();
        }
    }

    watchSound(listener: () => void): () => void {
        this.soundWatchers.add(listener);
        return () => this.soundWatchers.delete(listener);
    }

    restart(): void {
        if (!this.canvas) {
            return;
        }
        this.speaker.wake();
        this.canvas.focus();
        this.take("restart");
        this.changed();
    }

    handleEvent(event: Event): void {
        if (isKey(event)) {
            this.onKey(event);
            return;
        }
        if (event.type === "pagehide") {
            // As the page goes, whether it runs or not: the last chance to keep the run.
            this.save();
            return;
        }
        if (event.type === "click") {
            this.speaker.wake();
            this.canvas?.focus();
            resume(this.world);
        } else if (event.type === "blur" || this.canvas?.ownerDocument.hidden) {
            this.release();
            pause(this.world);
        }
        this.changed();
    }

    private onKey(event: KeyboardEvent): void {
        if (event.type === "keyup") {
            this.onKeyUp(event);
            return;
        }
        if (event.metaKey) {
            this.release();
        }
        const action = actionFor(event);
        if (!action) {
            return;
        }
        event.preventDefault();
        this.speaker.wake();
        if (isHeld(action)) {
            this.input[action] = true;
        }
        if (event.repeat) {
            return;
        }
        if (action === "sound") {
            this.toggleSound();
        } else {
            this.take(action);
        }
        this.changed();
    }

    /** Takes a key pressed once, and clears the run kept once a new one starts. */
    private take(action: Action): void {
        const fresh = startsRun(this.world, action);
        press(this.world, action);
        if (fresh) {
            this.savedAt = this.world.time;
            clearRun();
        }
    }

    /** Lets go of a held key, whatever modifier is down by now. */
    private onKeyUp(event: KeyboardEvent): void {
        const action = actionFor({
            code: event.code,
            metaKey: false,
            ctrlKey: false,
            altKey: false,
        });
        if (action && isHeld(action)) {
            event.preventDefault();
            this.input[action] = false;
        }
    }

    /** Turns the sound off or on, keeps the choice, and tells whoever watches. */
    private toggleSound(): void {
        this.speaker.toggle();
        saveSound(this.speaker.on);
        for (const listener of this.soundWatchers) {
            listener();
        }
    }

    private release(): void {
        Object.assign(this.input, noInput());
    }

    /** Starts or stops the frame loop as the game should, then draws the world as it is. */
    private changed(): void {
        this.sync();
        this.render();
    }

    private shouldRun(): boolean {
        const canvas = this.canvas;
        return (
            canvas !== null &&
            isRunning(this.world) &&
            !canvas.ownerDocument.hidden &&
            canvas.ownerDocument.activeElement === canvas
        );
    }

    private sync(): void {
        const run = this.shouldRun();
        if (run && !this.stopLoop) {
            this.stopLoop = startLoop(this);
        } else if (!run && this.stopLoop) {
            this.stopLoop();
            this.stopLoop = null;
        }
    }

    /** One fixed step, for the loop. */
    update(dt: number): void {
        step(this.world, this.input, dt);
    }

    /**
     * One frame, for the loop: drawn and heard, then the loop stopped if the world stopped. The
     * beam hums only while the loop runs, so a pause or a lost focus silences it.
     */
    render(): void {
        if (this.context) {
            drawWorld(this.context, this.world, art(), this.speaker.on);
        }
        const run = this.shouldRun();
        this.speaker.play(takeCues(this.world));
        this.speaker.humming(run && beaming(this.world));
        this.keepBest();
        this.keepRun();
        if (this.stopLoop && !run) {
            this.stopLoop();
            this.stopLoop = null;
        }
    }

    /**
     * Saves the run as the world stops running, and every `RUN.saveEvery` seconds of play while it
     * runs. A world that stops on the title or over clears the save instead (`saveRun`).
     */
    private keepRun(): void {
        const running = isRunning(this.world);
        const due = running ? this.world.time - this.savedAt >= RUN.saveEvery : this.wasRunning;
        this.wasRunning = running;
        if (due) {
            this.save();
        }
    }

    private save(): void {
        this.savedAt = this.world.time;
        saveRun(this.world);
    }

    /** Keeps a beaten best, once the world is not running (paused or over), not on every kill. */
    private keepBest(): void {
        if (this.world.best > this.kept && !isRunning(this.world)) {
            this.kept = this.world.best;
            saveBest(this.kept);
        }
    }
}

/** Whether `event` is a key's, told by its type: `KeyboardEvent` is not defined outside a page. */
function isKey(event: Event): event is KeyboardEvent {
    return event.type === "keydown" || event.type === "keyup";
}
