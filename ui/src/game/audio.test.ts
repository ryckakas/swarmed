import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { due, loadSound, Speaker, saveSound } from "./audio";
import { SOUNDS } from "./sounds";
import { SOUND } from "./tuning";

/** An audio parameter, set at once whatever the ramp. */
class FakeParam {
    value = 1;

    setValueAtTime(value: number): void {
        this.value = value;
    }

    setTargetAtTime(value: number): void {
        this.value = value;
    }

    linearRampToValueAtTime(value: number): void {
        this.value = value;
    }

    cancelScheduledValues(): void {
        // Nothing is scheduled: every change is at once.
    }
}

class FakeNode {
    connect<T>(node: T): T {
        return node;
    }
}

class FakeGain extends FakeNode {
    readonly gain = new FakeParam();
}

class FakeSource extends EventTarget {
    buffer: FakeBuffer | null = null;
    loop = false;
    readonly playbackRate = new FakeParam();
    started = false;
    stopped = false;

    connect<T>(node: T): T {
        return node;
    }

    start(): void {
        this.started = true;
    }

    stop(): void {
        this.stopped = true;
    }

    /** Plays out, as a sound does at its end. */
    end(): void {
        this.dispatchEvent(new Event("ended"));
    }
}

class FakeBuffer {
    readonly data: Float32Array;

    constructor(length: number) {
        this.data = new Float32Array(length);
    }

    getChannelData(): Float32Array {
        return this.data;
    }
}

/** The parts of an audio context the speaker uses, keeping what it made. */
class FakeContext {
    static made: FakeContext[] = [];
    state: "running" | "suspended" = "running";
    readonly currentTime = 0;
    readonly sampleRate = 8000;
    readonly destination = new FakeNode();
    readonly sources: FakeSource[] = [];
    readonly gains: FakeGain[] = [];
    buffers = 0;

    constructor() {
        FakeContext.made.push(this);
    }

    createGain(): FakeGain {
        const gain = new FakeGain();
        this.gains.push(gain);
        return gain;
    }

    createDynamicsCompressor(): FakeNode {
        return new FakeNode();
    }

    createBufferSource(): FakeSource {
        const source = new FakeSource();
        this.sources.push(source);
        return source;
    }

    createBuffer(_channels: number, length: number): FakeBuffer {
        this.buffers += 1;
        return new FakeBuffer(length);
    }

    resume(): Promise<void> {
        this.state = "running";
        return Promise.resolve();
    }

    suspend(): Promise<void> {
        this.state = "suspended";
        return Promise.resolve();
    }
}

/** The one context the speaker opened. */
function opened(): FakeContext {
    expect(FakeContext.made).toHaveLength(1);
    const context = FakeContext.made[0];
    if (!context) {
        throw new Error("no context");
    }
    return context;
}

/** The sounds started on `context`, the hum's loop left out. */
function started(context: FakeContext): FakeSource[] {
    return context.sources.filter((source) => source.started && !source.loop);
}

describe("the speaker", () => {
    beforeEach(() => {
        FakeContext.made = [];
        vi.useFakeTimers();
        vi.stubGlobal("AudioContext", FakeContext);
    });

    afterEach(() => {
        vi.useRealTimers();
        vi.unstubAllGlobals();
    });

    it("opens nothing before the player's key or click, and nothing at all with sound off", () => {
        const speaker = new Speaker(true);
        speaker.play(["fire"]);
        expect(FakeContext.made).toEqual([]);
        const off = new Speaker(false);
        off.wake();
        off.play(["fire"]);
        expect(FakeContext.made).toEqual([]);
        speaker.wake();
        speaker.wake();
        opened();
    });

    it("plays each cue once a frame, rendering its sound only the first time", () => {
        const speaker = new Speaker(true);
        speaker.wake();
        const context = opened();
        speaker.play(["sector", "pop", "pop", "pop"]);
        expect(started(context)).toHaveLength(2);
        expect(context.sources[0]?.buffer?.data.some((value) => value !== 0)).toBe(true);
        vi.advanceTimersByTime(1000);
        speaker.play(["sector"]);
        expect(started(context)).toHaveLength(3);
        expect(context.buffers).toBe(2);
    });

    it("plays a cue again only once its gap has passed", () => {
        expect(due("fire", 10, undefined)).toBe(true);
        expect(due("fire", 10 + SOUNDS.fire.gap / 2, 10)).toBe(false);
        expect(due("fire", 10 + SOUNDS.fire.gap, 10)).toBe(true);
        const speaker = new Speaker(true);
        speaker.wake();
        const context = opened();
        speaker.play(["fire"]);
        speaker.play(["fire"]);
        expect(started(context)).toHaveLength(1);
        vi.advanceTimersByTime(SOUNDS.fire.gap * 1000);
        speaker.play(["fire"]);
        expect(started(context)).toHaveLength(2);
    });

    it("lets a sound go while the most it plays at once are playing", () => {
        const speaker = new Speaker(true);
        speaker.wake();
        const context = opened();
        for (let index = 0; index < SOUND.voices + 4; index += 1) {
            vi.advanceTimersByTime(1000);
            speaker.play(["pop"]);
        }
        expect(started(context)).toHaveLength(SOUND.voices);
        started(context)[0]?.end();
        vi.advanceTimersByTime(1000);
        speaker.play(["pop"]);
        expect(started(context)).toHaveLength(SOUND.voices + 1);
    });

    it("hums the beam while asked, once, and stops it", () => {
        const speaker = new Speaker(true);
        speaker.wake();
        const context = opened();
        speaker.humming(true);
        speaker.humming(true);
        const hums = context.sources.filter((source) => source.loop);
        expect(hums).toHaveLength(1);
        expect(hums[0]?.started).toBe(true);
        speaker.humming(false);
        expect(hums[0]?.stopped).toBe(true);
    });

    it("rests once nothing has played for a while, and wakes for the next sound", () => {
        const speaker = new Speaker(true);
        speaker.wake();
        const context = opened();
        speaker.play(["hit"]);
        vi.advanceTimersByTime(SOUND.rest * 1000 * 2);
        expect(context.state).toBe("running");
        started(context)[0]?.end();
        vi.advanceTimersByTime(SOUND.rest * 1000 - 1);
        expect(context.state).toBe("running");
        vi.advanceTimersByTime(1);
        expect(context.state).toBe("suspended");
        speaker.play(["hit"]);
        expect(context.state).toBe("running");
    });

    it("stops every sound and the hum and rests at once when put away, leaving nothing to finish", () => {
        const speaker = new Speaker(true);
        speaker.wake();
        const context = opened();
        speaker.humming(true);
        speaker.play(["fall", "sector"]);
        expect(context.sources.filter((source) => source.started)).toHaveLength(3);
        speaker.hush();
        expect(context.state).toBe("suspended");
        expect(context.sources.every((source) => source.stopped)).toBe(true);
        for (const source of context.sources) {
            source.end();
        }
        vi.advanceTimersByTime(1000);
        speaker.play(["fall"]);
        expect(started(context)).toHaveLength(3);
        expect(context.state).toBe("running");
    });

    it("fades out and stays quiet when turned off, and blips when turned back on", () => {
        const speaker = new Speaker(true);
        speaker.wake();
        const context = opened();
        const output = context.gains[0];
        expect(output?.gain.value).toBe(SOUND.volume);
        speaker.humming(true);
        speaker.toggle();
        expect(speaker.on).toBe(false);
        expect(output?.gain.value).toBe(0);
        expect(context.sources[0]?.stopped).toBe(true);
        speaker.play(["fire"]);
        speaker.humming(true);
        expect(context.sources).toHaveLength(1);
        speaker.toggle();
        expect(speaker.on).toBe(true);
        expect(output?.gain.value).toBe(SOUND.volume);
        expect(started(context)).toHaveLength(1);
    });

    it("plays nowhere without Web Audio", () => {
        vi.stubGlobal("AudioContext", undefined);
        const speaker = new Speaker(true);
        expect(() => {
            speaker.wake();
            speaker.play(["fire"]);
            speaker.humming(true);
            speaker.toggle();
            speaker.hush();
        }).not.toThrow();
    });
});

describe("whether the player wants sound", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("is on until turned off, and kept", () => {
        const kept = new Map<string, string>();
        vi.stubGlobal("localStorage", {
            getItem: (key: string) => kept.get(key) ?? null,
            setItem: (key: string, value: string) => kept.set(key, value),
        });
        expect(loadSound()).toBe(true);
        saveSound(false);
        expect(kept.get("swarmed.game.sound")).toBe("off");
        expect(loadSound()).toBe(false);
        saveSound(true);
        expect(loadSound()).toBe(true);
    });

    it("is on, and lets a refusal go, where storage cannot be used", () => {
        vi.stubGlobal("localStorage", {
            getItem: () => {
                throw new Error("no storage");
            },
            setItem: () => {
                throw new Error("no storage");
            },
        });
        expect(loadSound()).toBe(true);
        expect(() => saveSound(false)).not.toThrow();
    });
});
