import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeContext } from "./fakeAudio";
import { createGame } from "./game";
import type { Game } from "./index";
import { loadRun, saveRun } from "./run";
import { RUN } from "./tuning";
import type { World } from "./types";
import { newWorld, press } from "./world";

/** The parts of a document the game reads. */
class FakeDocument extends EventTarget {
    hidden = false;
    activeElement: unknown = null;
    /** The window, which tells the page is going (`pagehide`). */
    readonly defaultView = new EventTarget();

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

const RUN_KEY = "swarmed.game.run";
/** What `localStorage` holds, and how many times the run was written to it. */
const kept = new Map<string, string>();
let writes = 0;

/** The world of the run kept, or null when none is. */
function savedWorld(): Record<string, unknown> | null {
    const text = kept.get(RUN_KEY);
    return text === undefined ? null : JSON.parse(text).world;
}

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
    kept.clear();
    writes = 0;
    vi.stubGlobal("localStorage", {
        getItem: (key: string) => kept.get(key) ?? null,
        setItem: (key: string, value: string) => {
            writes += key === RUN_KEY ? 1 : 0;
            kept.set(key, value);
        },
        removeItem: (key: string) => kept.delete(key),
    });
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

    it("turns its sound off and on with M, keeping the choice, and plays on as it was", () => {
        const { game, canvas, world } = running();
        expect(canvas.key("KeyM").defaultPrevented).toBe(true);
        expect(kept.get("swarmed.game.sound")).toBe("off");
        expect([world.phase, world.paused, asking()]).toEqual(["banner", false, true]);
        canvas.key("KeyM", { repeat: true });
        expect(kept.get("swarmed.game.sound")).toBe("off");
        game.pause();
        canvas.key("KeyM");
        expect(kept.get("swarmed.game.sound")).toBe("on");
        expect([world.paused, asking()]).toEqual([true, false]);
        canvas.key("KeyM");
        game.detach();
        const next = attached(newWorld(2, 0));
        next.canvas.key("KeyM");
        expect(kept.get("swarmed.game.sound")).toBe("on");
    });

    it("mutes from outside as M does, telling whoever watches of either", () => {
        const { game, canvas, world } = running();
        const heard: boolean[] = [];
        const stop = game.watchSound(() => heard.push(game.sound));
        expect(game.sound).toBe(true);
        game.setSound(false);
        expect([game.sound, kept.get("swarmed.game.sound")]).toEqual([false, "off"]);
        game.setSound(false);
        canvas.key("KeyM");
        expect(heard).toEqual([false, true]);
        expect([world.paused, asking()]).toEqual([false, true]);
        stop();
        game.setSound(false);
        expect(heard).toEqual([false, true]);
        expect(kept.get("swarmed.game.sound")).toBe("off");
    });

    it("takes the world's cues every frame, heard or not", () => {
        const { world } = running();
        expect(world.cues).toEqual([]);
        world.hero.cooldown = 0;
        world.cues.push("fire");
        runFrame(1000);
        expect(world.cues).toEqual([]);
    });

    it("keeps only its own keys from the page", () => {
        const { canvas } = running();
        expect(canvas.key("ArrowUp").defaultPrevented).toBe(true);
        expect(canvas.key("Space").defaultPrevented).toBe(true);
        expect(canvas.key("KeyE").defaultPrevented).toBe(true);
        expect(canvas.key("KeyT").defaultPrevented).toBe(false);
        expect(canvas.key("KeyW", { metaKey: true }).defaultPrevented).toBe(false);
    });

    it("never answers the question with a click, Space or the page losing the keyboard", () => {
        const { canvas, world } = running();
        canvas.key("KeyR");
        canvas.click();
        canvas.key("Space");
        canvas.blur();
        canvas.focus();
        expect([world.paused, world.restartAsked, asking()]).toEqual([true, true, false]);
        canvas.key("Enter");
        expect([world.phase, world.paused, world.restartAsked]).toEqual(["banner", false, false]);
    });

    it("restarts from outside as R does, taking the keyboard for the answer", () => {
        const { game, canvas, world } = running();
        canvas.blur();
        world.score = 300;
        game.restart();
        expect(canvas.ownerDocument.activeElement).toBe(canvas);
        expect([world.paused, world.restartAsked, asking()]).toEqual([true, true, false]);
        canvas.key("Enter");
        expect([world.score, world.paused, asking()]).toEqual([0, false, true]);
        const title = newWorld(2, 0);
        const fresh = attached(title, false);
        fresh.game.restart();
        expect([title.phase, title.restartAsked, asking()]).toEqual(["banner", false, true]);
        fresh.game.detach();
        game.detach();
        const detached = newWorld(3, 0);
        createGame(detached).restart();
        expect(detached.phase).toBe("title");
    });
});

describe("the game kept between app runs", () => {
    it("is saved whenever it stops running: a pause, a blur, a hidden document, detaching", () => {
        const { game, canvas, world } = running();
        const stops: [string, () => void][] = [
            ["pause", () => canvas.key("KeyP")],
            ["blur", () => canvas.blur()],
            ["hidden", () => canvas.ownerDocument.show(false)],
            ["detach", () => game.detach()],
        ];
        for (const [name, stop] of stops) {
            kept.clear();
            stop();
            expect(savedWorld()?.paused, name).toBe(true);
            expect(savedWorld()?.phase, name).toBe(world.phase);
            canvas.ownerDocument.show(true);
            game.attach(canvas as unknown as HTMLCanvasElement);
            canvas.click();
            expect([world.paused, asking()], name).toEqual([false, true]);
        }
    });

    it("is saved at most once every few seconds of play while it runs, and as the page goes", () => {
        const { canvas, world } = running();
        world.hero.shield = 1000;
        expect(writes).toBe(0);
        let now = 0;
        while (world.time < 3 * RUN.saveEvery - 0.1) {
            now += 100;
            runFrame(now);
        }
        expect(world.paused).toBe(false);
        expect(writes).toBe(2);
        expect(savedWorld()?.time).toBeGreaterThanOrEqual(2 * RUN.saveEvery);
        canvas.ownerDocument.defaultView.dispatchEvent(new Event("pagehide"));
        expect(writes).toBe(3);
        expect(savedWorld()?.time).toBe(world.time);
    });

    it("clears the save on game over, and as a new game starts from the title or game over", () => {
        const { canvas, world } = running();
        canvas.key("KeyP");
        canvas.key("KeyP");
        expect(kept.has(RUN_KEY)).toBe(true);
        world.phase = "over";
        runFrame(1000);
        expect([asking(), kept.has(RUN_KEY)]).toEqual([false, false]);
        kept.set(RUN_KEY, "another window's run");
        canvas.key("Enter");
        expect([world.phase, kept.has(RUN_KEY)]).toEqual(["banner", false]);
        const title = attached(newWorld(2, 0));
        kept.set(RUN_KEY, "another window's run");
        title.canvas.key("Enter");
        expect(kept.has(RUN_KEY)).toBe(false);
    });

    it("keeps the run while R asks and after going back, and clears it once a new run starts", () => {
        const { canvas, world } = running();
        world.hero.shield = 1000;
        world.score = 700;
        runFrame(0);
        runFrame(500);
        canvas.key("KeyR");
        expect([world.paused, world.restartAsked, asking()]).toEqual([true, true, false]);
        expect(savedWorld()?.score).toBe(700);
        expect(savedWorld()).not.toHaveProperty("restartAsked");
        canvas.key("Escape");
        expect([world.paused, world.restartAsked]).toEqual([true, false]);
        expect(savedWorld()?.score).toBe(700);
        canvas.key("KeyR");
        canvas.key("Enter");
        expect([world.phase, world.score, world.paused, asking()]).toEqual([
            "banner",
            0,
            false,
            true,
        ]);
        expect(kept.has(RUN_KEY)).toBe(false);
        let now = 500;
        while (world.time < RUN.saveEvery + 0.1) {
            now += 100;
            runFrame(now);
        }
        expect(savedWorld()?.score).toBe(0);
    });

    it("comes back paused, and resumes only when the player says so, not on attach or focus", () => {
        const { game: first, world } = running();
        world.hero.shield = 1000;
        runFrame(0);
        runFrame(500);
        first.detach();
        // As saved during play: the run kept is not paused, since quitting stopped nothing.
        world.paused = false;
        saveRun(world);
        expect(savedWorld()?.paused).toBe(false);
        const back = loadRun();
        expect(back?.paused).toBe(true);
        if (!back) {
            return;
        }
        const { game, canvas } = attached(back);
        expect([back.paused, asking()]).toEqual([true, false]);
        canvas.blur();
        canvas.focus();
        canvas.ownerDocument.show(false);
        canvas.ownerDocument.show(true);
        game.detach();
        game.attach(canvas as unknown as HTMLCanvasElement);
        expect([back.paused, asking()]).toEqual([true, false]);
        expect([back.time, back.score, back.wave]).toEqual([world.time, world.score, world.wave]);
        canvas.key("KeyP");
        expect([back.paused, asking()]).toEqual([false, true]);
    });

    it("does not restore a run kept on the title or over", () => {
        const { world } = running();
        saveRun(world);
        const text = kept.get(RUN_KEY) ?? "";
        for (const phase of ["title", "over"]) {
            kept.set(RUN_KEY, text.replace('"phase":"banner"', `"phase":"${phase}"`));
            expect(loadRun(), phase).toBeNull();
        }
    });
});

describe("the game's sound", () => {
    beforeEach(() => {
        FakeContext.made = [];
        vi.stubGlobal("AudioContext", FakeContext);
    });

    it("plays what the world asks for, hums the beam only while it runs, and stops all as it goes", () => {
        const { game, canvas, world } = running();
        expect(FakeContext.made).toHaveLength(1);
        const context = FakeContext.made[0];
        if (!context) {
            throw new Error("no context");
        }
        const hum = () => context.sources.find((source) => source.loop);
        expect(context.sources.map((source) => source.started)).toEqual([true]);
        world.banner = 0;
        world.hero.special = { kind: "beam", left: 7, cooldown: 0, firing: false };
        canvas.key("KeyK");
        runFrame(1000);
        runFrame(1100);
        expect(world.phase).toBe("playing");
        expect(hum()?.started).toBe(true);
        expect(hum()?.stopped).toBe(false);
        canvas.blur();
        expect(hum()?.stopped).toBe(true);
        canvas.click();
        canvas.key("KeyK");
        runFrame(1200);
        runFrame(1300);
        expect(context.sources.filter((source) => source.loop && !source.stopped)).toHaveLength(1);
        game.detach();
        expect(context.sources.every((source) => source.stopped || !source.started)).toBe(true);
        expect(context.state).toBe("suspended");
    });
});
