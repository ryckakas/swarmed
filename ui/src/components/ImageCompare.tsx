import { type CSSProperties, useLayoutEffect, useState } from "react";
import type { FileChange, FileVersion, VersionSide } from "../api/types";
import { useKeptRead } from "../useKeptRead";
import {
    type CompareMode,
    type Fit,
    fitted,
    onionOpacity,
    opensInViewer,
    type Size,
    sideThere,
    swipeClip,
    type Versions,
    versionSaid,
} from "../versions";
import { Skeleton } from "./Skeleton";

/** One version as read: what the core gave, and an image's size in pixels once decoded. */
interface Read {
    version: FileVersion;
    size: Size | null;
}

/** Each version as read, or why it could not be. */
type Pair = Record<VersionSide, Read | string>;

/** What each version is called where it is said. */
const SIDE_NAMES: Record<VersionSide, string> = { old: "Before", new: "After" };

/** An image's size in pixels, once it is decoded; `null` if it cannot be. */
async function measured(address: string): Promise<Size | null> {
    const image = new Image();
    image.src = address;
    try {
        await image.decode();
    } catch {
        return null;
    }
    return { width: image.naturalWidth, height: image.naturalHeight };
}

async function readSide(versions: Versions, side: VersionSide): Promise<Read | string> {
    try {
        const version = await versions.read(side);
        const size = version.kind === "image" ? await measured(version.address) : null;
        return { version, size };
    } catch (error) {
        return String(error);
    }
}

/** Both versions, each decoded before either is drawn, so the stage is drawn once, at its scale. */
async function readPair(versions: Versions): Promise<Pair> {
    const [old, next] = await Promise.all([readSide(versions, "old"), readSide(versions, "new")]);
    return { old, new: next };
}

function sizeOf(read: Read | string | undefined): Size | null {
    return typeof read === "object" ? read.size : null;
}

/** The room inside `element`, measured again as it is drawn wider or narrower. */
function useRoom(element: HTMLElement | null): Size | null {
    const [room, setRoom] = useState<Size | null>(null);
    useLayoutEffect(() => {
        if (!element) {
            return;
        }
        const measure = () => setRoom({ width: element.clientWidth, height: element.clientHeight });
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(element);
        return () => observer.disconnect();
    }, [element]);
    return room;
}

interface Props {
    /** Side by side, swipe, onion skin, or the one image there is. */
    mode: CompareMode;
    /** How the file changed: an image added or deleted is shown alone, on the side it is on. */
    kind: FileChange["kind"];
    versions: Versions;
}

/**
 * A changed image as it was and as it is, drawn as `mode` says: side by side, one over the other
 * with a divider to swipe or an opacity to fade (each a native slider, so a drag and the arrow
 * keys move it, and nothing moves as the pointer passes), or alone for one added or deleted.
 * Both are drawn at one scale from the top left corner, so a change of size shows, over a
 * checkerboard where they are clear. The stage holds its height while they are read, and what
 * was read stays shown while they are read again. What is not an image says what it is, with a
 * way to open it in the system's viewer.
 */
export function ImageCompare({ mode, kind, versions }: Props) {
    const pair = useKeptRead(versions.key, versions.version, () => readPair(versions));
    const [stage, setStage] = useState<HTMLDivElement | null>(null);
    const room = useRoom(stage);
    const read = typeof pair === "string" ? null : pair;
    const fit = room === null ? null : fitted(sizeOf(read?.old), sizeOf(read?.new), room);
    const shown = { read, fit, stage: setStage, open: versions.open };
    return (
        <div className="image-compare change-view" aria-busy={pair === null}>
            {pair === null && <p className="unseen">Reading both versions…</p>}
            {typeof pair === "string" && <p className="changes-note changes-error">{pair}</p>}
            {mode === "side" && <SideBySide {...shown} />}
            {(mode === "swipe" || mode === "onion") && <Overlaid {...shown} mode={mode} />}
            {mode === "image" && <Alone {...shown} side={sideThere(kind)} />}
        </div>
    );
}

/** What each way of drawing them is given. */
interface Shown {
    /** Both versions, or `null` while they are read. */
    read: Pair | null;
    fit: Fit | null;
    /** Takes the stage whose room the images are fitted to. */
    stage(element: HTMLDivElement | null): void;
    open(side: VersionSide): void;
}

const SIDES: VersionSide[] = ["old", "new"];

/** Two columns, the version before on the left. */
function SideBySide({ read, fit, stage, open }: Shown) {
    return (
        <div className="compare-sides">
            {SIDES.map((side, at) => (
                <div key={side} className="compare-column">
                    <div className="compare-stage" ref={at === 0 ? stage : undefined}>
                        {read === null ? (
                            <Skeleton className="compare-skeleton" />
                        ) : (
                            <Single read={read[side]} fit={fit} side={side} />
                        )}
                    </div>
                    <Said side={side} read={read?.[side] ?? null} open={open} />
                </div>
            ))}
        </div>
    );
}

/** The one version there is of an image added or deleted, on `side`, told by the change. */
function Alone({ read, fit, stage, open, side }: Shown & { side: VersionSide }) {
    return (
        <>
            <div className="compare-stage" ref={stage}>
                {read === null ? (
                    <Skeleton className="compare-skeleton" />
                ) : (
                    <Single read={read[side]} fit={fit} side={side} />
                )}
            </div>
            <Said side={side} read={read?.[side] ?? null} open={open} />
        </>
    );
}

/** One version in its stage: the image, or in words what it is instead. */
function Single(props: { read: Read | string; fit: Fit | null; side: VersionSide }) {
    const { read, fit, side } = props;
    if (typeof read === "object" && read.version.kind === "image") {
        return (
            <div className="compare-canvas" data-enlarged={fit?.enlarged || undefined}>
                <Picture read={read} fit={fit} side={side} />
            </div>
        );
    }
    return <p className="compare-instead">{instead(read)}</p>;
}

/** What stands in a stage for what is no image: why it was not read, or what it is. */
function instead(read: Read | string): string {
    if (typeof read === "string") {
        return read;
    }
    return read.version.kind === "absent" ? "Not there" : "No image to show";
}

/** Both images in one stage, the newer over the older, cut at a divider or faded. */
function Overlaid({ read, fit, stage, open, mode }: Shown & { mode: "swipe" | "onion" }) {
    const [swipe, setSwipe] = useState(50);
    const [onion, setOnion] = useState(50);
    const over: CSSProperties =
        mode === "swipe" ? { clipPath: swipeClip(swipe) } : { opacity: onionOpacity(onion) };
    return (
        <>
            <div className="compare-stage" ref={stage}>
                {read === null ? (
                    <Skeleton className="compare-skeleton" />
                ) : (
                    <div
                        className="compare-canvas compare-both"
                        style={canvasSize(fit)}
                        data-enlarged={fit?.enlarged || undefined}
                    >
                        <Picture read={read.old} fit={fit} side="old" />
                        <div className="compare-over" style={over}>
                            <Picture read={read.new} fit={fit} side="new" />
                        </div>
                        {mode === "swipe" && <SwipeDivider value={swipe} onChange={setSwipe} />}
                    </div>
                )}
            </div>
            {mode === "onion" && (
                <OnionSlider value={onion} onChange={setOnion} disabled={read === null} />
            )}
            <div className="compare-said-row">
                <Said side="old" read={read?.old ?? null} open={open} />
                <Said side="new" read={read?.new ?? null} open={open} />
            </div>
        </>
    );
}

/** The box both images are drawn in: their widest and tallest, or the stage without sizes. */
function canvasSize(fit: Fit | null): CSSProperties {
    const height = fit === null ? "100%" : `${fit.height}px`;
    // The divider is drawn as tall as the box (`--canvas-height`).
    return {
        width: fit === null ? "100%" : fit.width,
        height,
        "--canvas-height": height,
    } as CSSProperties;
}

/**
 * The divider between before and after: a native slider laid over the images, its thumb drawn
 * as the divider, so a drag, a press beside it and the arrow keys move it. It reaches half a
 * thumb past each edge, so that its thumb's middle is where the new image is cut.
 */
function SwipeDivider(props: { value: number; onChange(value: number): void }) {
    const { value, onChange } = props;
    return (
        <input
            type="range"
            className="compare-swipe"
            min={0}
            max={100}
            step={1}
            value={value}
            aria-label="Divider between before and after"
            aria-valuetext={`${value}% before`}
            onChange={(event) => onChange(event.currentTarget.valueAsNumber)}
        />
    );
}

/** How far the newer image is faded in over the older, from before to after. */
function OnionSlider(props: { value: number; onChange(value: number): void; disabled: boolean }) {
    const { value, onChange, disabled } = props;
    return (
        <label className="compare-onion">
            <span>Before</span>
            <input
                type="range"
                min={0}
                max={100}
                step={1}
                value={value}
                disabled={disabled}
                aria-label="Opacity of after over before"
                aria-valuetext={`${value}% after`}
                onChange={(event) => onChange(event.currentTarget.valueAsNumber)}
            />
            <span>After</span>
        </label>
    );
}

/** One version's image at the scale both share, or nothing for a version that is none. */
function Picture(props: { read: Read | string; fit: Fit | null; side: VersionSide }) {
    const { read, fit, side } = props;
    if (typeof read === "string" || read.version.kind !== "image") {
        return null;
    }
    const { size } = read;
    // An image with no size of its own (an SVG may have none) fills the box instead.
    const sized = fit !== null && size !== null && size.width > 0 && size.height > 0;
    const style = sized ? { width: size.width * fit.scale, height: size.height * fit.scale } : {};
    return (
        <img
            className="compare-image"
            src={read.version.address}
            alt={SIDE_NAMES[side]}
            draggable={false}
            data-fitted={sized || undefined}
            style={style}
        />
    );
}

/**
 * What is said under a version: its name, its size in pixels and bytes or what it is, and for
 * what is no image but the system's viewer shows (`opensInViewer`) a way to open it there. Its
 * line's room is held while it is read.
 */
function Said(props: {
    side: VersionSide;
    read: Read | string | null;
    open(side: VersionSide): void;
}) {
    const { side, read, open } = props;
    const opens = typeof read === "object" && read !== null && opensInViewer(read.version);
    return (
        <p className="compare-said">
            <span className="compare-said-name">{SIDE_NAMES[side]}</span>
            {read === null && <Skeleton width="14ch" />}
            {typeof read === "string" && <span className="changes-error">could not be read</span>}
            {typeof read === "object" && read !== null && (
                <span>{versionSaid(read.version, read.size)}</span>
            )}
            {opens && (
                <button type="button" className="changes-refresh" onClick={() => open(side)}>
                    Open in viewer
                </button>
            )}
        </p>
    );
}
