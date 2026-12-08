/**
 * A fake of the parts of Web Audio the game's speaker uses (`audio.ts`), for its tests and the
 * game's: an audio context that keeps what it made, sources that say whether they were started
 * and stopped, and parameters set at once whatever the ramp. Only tests import it.
 */

/** An audio parameter, set at once whatever the ramp. */
export class FakeParam {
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

export class FakeNode {
    connect<T>(node: T): T {
        return node;
    }
}

export class FakeGain extends FakeNode {
    readonly gain = new FakeParam();
}

export class FakeSource extends EventTarget {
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

export class FakeBuffer {
    readonly data: Float32Array;

    constructor(length: number) {
        this.data = new Float32Array(length);
    }

    getChannelData(): Float32Array {
        return this.data;
    }
}

/** The parts of an audio context the speaker uses, keeping what it made. */
export class FakeContext {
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
