/**
 * The game's sound: plays the cues the world asks for (`takeCues`) and the beam's hum through Web
 * Audio, and keeps whether the player wants sound.
 *
 * A browser lets a page make a sound only once the player has done something on it, so nothing is
 * opened before the game's first key or click (`wake`): a game only looked at, or the mascot intro,
 * never opens an audio context. Each sound is rendered the first time it plays (`synth.ts`) and
 * kept. The mix goes through a compressor, so a pile of explosions does not clip.
 *
 * A cue plays at most once a frame, at most every `gap` of its own (`sounds.ts`), and not while
 * `SOUND.voices` sounds play already. After `SOUND.rest` seconds with nothing playing the audio
 * context is suspended, so a game paused or put away costs nothing; the next sound wakes it. A game
 * put away stops what plays before it rests (`hush`): suspending alone would only freeze a sound,
 * and the rest of it would play when the game comes back.
 *
 * M, or the button over the game, turns the sound off and on (`Game.setSound`). The choice is
 * kept on this machine in `localStorage` under `swarmed.game.sound`, as the best score is
 * (`best.ts`), and sound is on until the player turns it off. Turned off, what plays fades out at
 * once, and nothing is opened or rendered.
 */

import { HUM, SOUNDS } from "./sounds";
import { render, type Sound } from "./synth";
import { SOUND } from "./tuning";
import type { Cue } from "./types";

const KEY = "swarmed.game.sound";

/** How long a change of the whole mix's loudness takes, in seconds: quick, but no click. */
const SWITCH = 0.01;

const MILLISECONDS = 1000;

/** Whether the player wants sound: yes, unless they turned it off, or storage cannot be read. */
export function loadSound(): boolean {
    try {
        return globalThis.localStorage.getItem(KEY) !== "off";
    } catch {
        return true;
    }
}

/** Keeps whether the player wants sound. A refusal is let go: the choice lasts this app run. */
export function saveSound(on: boolean): void {
    try {
        globalThis.localStorage.setItem(KEY, on ? "on" : "off");
    } catch {
        // No storage: the choice lives on only in this run.
    }
}

/** Whether `cue` may play at `now`, in seconds, when it last played at `last`. */
export function due(cue: Cue, now: number, last: number | undefined): boolean {
    return last === undefined || now - last >= SOUNDS[cue].gap;
}

/** The hum as it plays: its looped source and the gain it fades in and out by. */
interface Hum {
    readonly source: AudioBufferSourceNode;
    readonly gain: GainNode;
}

/** The game's speaker: one audio context, opened on the player's first key or click. */
export class Speaker {
    private wanted: boolean;
    private context: AudioContext | null = null;
    private output: GainNode | null = null;
    private readonly buffers = new Map<Cue | "hum", AudioBuffer>();
    private readonly played = new Map<Cue, number>();
    /** The sounds playing, the hum apart: stopped when the game is put away. */
    private readonly playing = new Set<AudioBufferSourceNode>();
    private hum: Hum | null = null;
    private resting: ReturnType<typeof setTimeout> | undefined;

    constructor(on: boolean) {
        this.wanted = on;
    }

    /** Whether the player wants sound. */
    get on(): boolean {
        return this.wanted;
    }

    /**
     * Opens the sound, or wakes it from its rest. For the player's key or click: the first sound a
     * browser allows is one opened in answer to the player.
     */
    wake(): void {
        if (!this.wanted) {
            return;
        }
        const context = this.context ?? this.open();
        if (context) {
            this.stir(context);
            this.rest();
        }
    }

    /** Plays `cues`, each once, as far as their gaps and the voices free allow. */
    play(cues: readonly Cue[]): void {
        const context = this.context;
        const output = this.output;
        if (!(this.wanted && context && output) || cues.length === 0) {
            return;
        }
        const now = performance.now() / MILLISECONDS;
        for (const cue of new Set(cues)) {
            if (this.playing.size < SOUND.voices && due(cue, now, this.played.get(cue))) {
                this.played.set(cue, now);
                this.start(context, output, cue);
            }
        }
    }

    /** Hums the beam while `on`, fading in as it starts and out as it stops. */
    humming(on: boolean): void {
        if (on && this.wanted && !this.hum) {
            this.startHum();
        } else if (!(on && this.wanted) && this.hum) {
            this.stopHum(this.hum);
        }
    }

    /** Turns the sound off or on. Turned on, it wakes and says so with a blip. */
    toggle(): void {
        this.wanted = !this.wanted;
        const context = this.context;
        if (context && this.output) {
            const level = this.wanted ? SOUND.volume : 0;
            this.output.gain.setTargetAtTime(level, context.currentTime, SWITCH);
        }
        if (this.wanted) {
            this.wake();
            this.play(["resume"]);
        } else {
            this.humming(false);
        }
    }

    /** Stops every sound and the hum, at once, and rests now: the game is put away. */
    hush(): void {
        this.hum?.source.stop();
        this.hum = null;
        for (const source of this.playing) {
            source.stop();
        }
        this.playing.clear();
        clearTimeout(this.resting);
        this.resting = undefined;
        this.context?.suspend().catch(ignore);
    }

    /** A new audio context, its mix going through a compressor; null where there is no sound. */
    private open(): AudioContext | null {
        if (typeof AudioContext === "undefined") {
            return null;
        }
        try {
            const context = new AudioContext();
            const output = context.createGain();
            output.gain.value = SOUND.volume;
            const compressor = context.createDynamicsCompressor();
            output.connect(compressor);
            compressor.connect(context.destination);
            this.context = context;
            this.output = output;
            return context;
        } catch {
            return null;
        }
    }

    private start(context: AudioContext, output: GainNode, cue: Cue): void {
        const { sound, vary } = SOUNDS[cue];
        const source = context.createBufferSource();
        source.buffer = this.bufferOf(context, cue, sound);
        source.playbackRate.value = 1 + (Math.random() * 2 - 1) * vary;
        source.connect(output);
        source.addEventListener("ended", () => this.ended(source), { once: true });
        this.playing.add(source);
        this.stir(context);
        source.start();
    }

    private ended(source: AudioBufferSourceNode): void {
        this.playing.delete(source);
        this.rest();
    }

    private startHum(): void {
        const context = this.context;
        const output = this.output;
        if (!(context && output)) {
            return;
        }
        const source = context.createBufferSource();
        source.buffer = this.bufferOf(context, "hum", HUM);
        source.loop = true;
        const gain = context.createGain();
        gain.gain.setValueAtTime(0, context.currentTime);
        gain.gain.linearRampToValueAtTime(1, context.currentTime + SOUND.fade);
        source.connect(gain);
        gain.connect(output);
        this.stir(context);
        source.start();
        this.hum = { source, gain };
    }

    private stopHum(hum: Hum): void {
        this.hum = null;
        const context = this.context;
        if (context) {
            const now = context.currentTime;
            hum.gain.gain.cancelScheduledValues(now);
            hum.gain.gain.setValueAtTime(hum.gain.gain.value, now);
            hum.gain.gain.linearRampToValueAtTime(0, now + SOUND.fade);
            hum.source.stop(now + SOUND.fade);
        }
        this.rest();
    }

    /** `sound` as a buffer of `context`'s, rendered the first time it is asked for. */
    private bufferOf(context: AudioContext, name: Cue | "hum", sound: Sound): AudioBuffer {
        const kept = this.buffers.get(name);
        if (kept) {
            return kept;
        }
        const samples = render(sound, context.sampleRate);
        const buffer = context.createBuffer(1, Math.max(1, samples.length), context.sampleRate);
        buffer.getChannelData(0).set(samples);
        this.buffers.set(name, buffer);
        return buffer;
    }

    /** Keeps the sound from its rest, waking it if it rests already. */
    private stir(context: AudioContext): void {
        clearTimeout(this.resting);
        this.resting = undefined;
        if (context.state === "suspended") {
            context.resume().catch(ignore);
        }
    }

    /** Rests the sound after `SOUND.rest` seconds, unless something plays by then. */
    private rest(): void {
        clearTimeout(this.resting);
        this.resting = undefined;
        const context = this.context;
        if (!context || this.playing.size > 0 || this.hum) {
            return;
        }
        this.resting = setTimeout(() => {
            this.resting = undefined;
            context.suspend().catch(ignore);
        }, SOUND.rest * MILLISECONDS);
    }
}

/** Lets a refusal go: a context that will not wake or rest only stays as it is. */
function ignore(): void {
    // Nothing to do.
}
