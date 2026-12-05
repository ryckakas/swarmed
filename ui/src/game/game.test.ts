import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createGame } from "./game";
import type { Game } from "./index";
import type { World } from "./types";
import { newWorld, press } from "./world";

/** The parts of a document the game reads. */
class FakeDocument extends EventTarget {
    hidden = false;
    activeElement: unknown = null;

    /** Hides or shows the document, as switching windows or tabs does. */
    show(shown: boolean): void {
        this.hidden = !shown;
        this.dispatchEvent(new Event("visibilitychange"));
    }
}

/** The parts of a canvas the game reads, with no drawing (`getContext` gives none). */
class FakeCanvas extends EventTarget {
    width = 320;
    height = 180;
    tabIndex = 0;
    readonly ownerDocument = new FakeDocument();

    hasAttribute(name: string): boolean {
        return name === "tabindex";
    }

    getContext(): null {
        return null;
    }

    focus(): void {
        this.ownerDocument.activeElement = this;
        this.dispatchEvent(new Event("focus"));
    }

    blur(): void {
        this.ownerDocument.activeElement = null;
        this.dispatchEvent(new Event("blur"));
    }

    click(): void {
        this.dispatchEvent(new Event("click"));
    }

    /** Presses the key at `code`; returns the event, to see whether the game kept it. */
    key(code: string, more: { metaKey?: boolean; repeat?: boolean } = {}): Event {
        const event = Object.assign(new Event("keydown", { cancelable: true }), {
            code,
            metaKey: false,
            ctrlKey: false,
            altKey: false,
            repeat: false,
            ...more,
        });
        this.dispatchEvent(event);
        return event;
    }
}

const frames = new Map<number, FrameRequestCallback>();
let handles = 0;

/** Whether the game has asked for a frame it has not had. */
const asking = () => frames.size > 0;

/** Gives every frame asked for at `now` milliseconds. */
function runFrame(now: number): void {
    const due = [...frames.values()];
    frames.clear();
    for (const callback of due) {
        callback(now);
    }
}

beforeEach(() => {
    frames.clear();
    vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => {
        handles += 1;
        frames.set(handles, callback);
        return handles;
    });
    vi.stubGlobal("cancelAnimationFrame", (handle: number) => frames.delete(handle));
});

afterEach(() => {
    vi.unstubAllGlobals();
});

/** A game on `world`, attached to a fresh canvas. */
function attached(world: World, focused = true): { game: Game; canvas: FakeCanvas } {
    const game = createGame(world);
    const canvas = new FakeCanvas();
    if (focused) {
        canvas.focus();
    }
    game.attach(canvas as unknown as HTMLCanvasElement);
    return { game, canvas };
}

/** A game in play (a level's banner), attached to a canvas with focus, its loop running. */
function running(): { game: Game; canvas: FakeCanvas; world: World } {
    const world = newWorld(1, 0);
    const { game, canvas } = attached(world);
    canvas.key("Enter");
    expect(world.phase).toBe("banner");
    expect(asking()).toBe(true);
    return { game, canvas, world };
}

describe("the game in its canvas", () => {
    it("never starts its loop by attaching, not even to a canvas that has focus", () => {
        const title = newWorld(1, 0);
        attached(title);
        expect(asking()).toBe(false);
        const banner = newWorld(1, 0);
        press(banner, "confirm");
        const { game, canvas } = attached(banner);
        expect(asking()).toBe(false);
        game.detach();
        game.attach(canvas as unknown as HTMLCanvasElement);
        expect(asking()).toBe(false);
        expect(banner.paused).toBe(true);
    });

    it("asks for no frame on the title, when paused or when the run is over", () => {
        const world = newWorld(1, 0);
        const { canvas } = attached(world);
        for (const code of ["KeyP", "Space", "Escape", "ArrowUp"]) {
            canvas.key(code);
        }
        canvas.click();
        expect([world.phase, asking()]).toEqual(["title", false]);
        canvas.key("Enter", { repeat: true });
        expect([world.phase, asking()]).toEqual(["title", false]);
        canvas.key("Enter");
        expect([world.phase, asking()]).toEqual(["banner", true]);
        canvas.key("KeyP");
        expect([world.paused, asking()]).toEqual([true, false]);
        canvas.key("KeyP");
        expect([world.paused, asking()]).toEqual([false, true]);
        world.phase = "over";
        runFrame(1000);
        expect(asking()).toBe(false);
        canvas.key("Space");
        canvas.click();
        expect(asking()).toBe(false);
    });

    it("pauses when its canvas loses focus or the document is hidden, and stays paused", () => {
        const { canvas, world } = running();
        canvas.blur();
        expect([world.paused, asking()]).toEqual([true, false]);
        canvas.focus();
        expect([world.paused, asking()]).toEqual([true, false]);
        canvas.click();
        expect([world.paused, asking()]).toEqual([false, true]);
        canvas.ownerDocument.show(false);
        expect([world.paused, asking()]).toEqual([true, false]);
        canvas.ownerDocument.show(true);
        expect([world.paused, asking()]).toEqual([true, false]);
    });

    it("resumes only on P, Enter, Space or J, or a click on the canvas", () => {
        const { game, canvas, world } = running();
        game.pause();
        expect([world.paused, asking()]).toEqual([true, false]);
        for (const code of ["Escape", "KeyQ", "ArrowUp", "KeyW", "Tab"]) {
            canvas.key(code);
            expect(world.paused, code).toBe(true);
        }
        canvas.key("KeyP", { metaKey: true });
        game.detach();
        game.attach(canvas as unknown as HTMLCanvasElement);
        expect([world.paused, asking()]).toEqual([true, false]);
        for (const code of ["KeyP", "Enter", "Space", "KeyJ"]) {
            canvas.key(code);
            expect([world.paused, asking()], code).toEqual([false, true]);
            game.pause();
        }
        canvas.click();
        expect([world.paused, asking()]).toEqual([false, true]);
    });

    it("pauses and stops listening when detached", () => {
        const { game, canvas, world } = running();
        game.detach();
        expect([world.paused, asking()]).toEqual([true, false]);
        canvas.key("KeyP");
        canvas.click();
        expect(world.paused).toBe(true);
        game.detach();
    });

    it("keeps only its own keys from the page", () => {
        const { canvas } = running();
        expect(canvas.key("ArrowUp").defaultPrevented).toBe(true);
        expect(canvas.key("Space").defaultPrevented).toBe(true);
        expect(canvas.key("KeyQ").defaultPrevented).toBe(false);
        expect(canvas.key("KeyW", { metaKey: true }).defaultPrevented).toBe(false);
    });
});
