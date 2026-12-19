// A guided reading of a pull request, as its Guide tab steps through it: the steps, a file's
// diff cut to the lines a stop points at, whether a guide is of the head read, and the message
// that asks about a stop. Pure, so it can be tested; the tab and the store only call these.
// What the writer wrote came from a diff and a description anyone could write: the tab draws
// it as plain text or `UntrustedMarkdown`, and a message quotes it, for the user to read
// before it is sent.

import type {
    Guide,
    GuideStop,
    GuideWriter,
    LineRange,
    MechanicalGroup,
    MechanicalKind,
    ModelList,
    PullUnderReview,
} from "./api/types";
import { CLAUDE } from "./claude";
import { age } from "./cleanup";
import type { FileInDiff } from "./diff";
import { modelName } from "./models";
import { quoted } from "./reviewing";

/** One step of a guide, as the tab shows them one at a time. */
export type GuideStep =
    /** A stop, `number` counted from 1 among the stops. */
    | { kind: "stop"; stop: GuideStop; number: number }
    | { kind: "mechanical"; groups: MechanicalGroup[] }
    /** The files no stop or group names, and what was cut from what the writer was given. */
    | { kind: "not_covered"; files: UncoveredFile[]; cut: string | null };

/** A file the guide does not cover: read and left out, or never read since it did not fit. */
export interface UncoveredFile {
    path: string;
    unread: boolean;
}

/**
 * The steps of a guide: its stops in order, then the mechanical changes if there are any, then
 * the files not covered if there are any, those read first and those never read after.
 */
export function guideSteps(guide: Guide): GuideStep[] {
    const steps: GuideStep[] = guide.stops.map((stop, index) => ({
        kind: "stop",
        stop,
        number: index + 1,
    }));
    if (guide.mechanical.length > 0) {
        steps.push({ kind: "mechanical", groups: guide.mechanical });
    }
    const files = [
        ...guide.not_covered.map((path) => ({ path, unread: false })),
        ...guide.unread.map((path) => ({ path, unread: true })),
    ];
    if (files.length > 0) {
        steps.push({ kind: "not_covered", files, cut: guide.cut });
    }
    return steps;
}

/** Step `at` kept inside a guide of `count` steps: the first for none. */
export function stepWithin(at: number, count: number): number {
    return Math.max(0, Math.min(at, count - 1));
}

/** What a step is called above it: "Stop 2 of 5", or the name of the step after the stops. */
export function stepTitle(step: GuideStep, stops: number): string {
    switch (step.kind) {
        case "stop":
            return `Stop ${step.number} of ${stops}`;
        case "mechanical":
            return "Mechanical changes";
        case "not_covered":
            return "Not covered";
    }
}

const KINDS: Record<MechanicalKind, string> = {
    rename: "Renamed",
    formatting: "Formatting",
    generated: "Generated",
    lockfile: "Lockfiles",
    snapshot: "Snapshots",
    other: "Other",
};

/** A kind of mechanical change, as its group is headed. */
export function kindSaid(kind: MechanicalKind): string {
    return KINDS[kind] ?? kind;
}

/** Whether a guide was written on another head than `head`, the one read. */
export function guideOutOfDate(guide: Pick<Guide, "head">, head: string): boolean {
    return guide.head !== head;
}

/**
 * Whether the pull request shown is read again for `guide`: one on another head than `head`,
 * the one read, may be of a newer one (written afresh, or by another window or the command
 * line), which only a reading tells. Once per guide head, in `readFor`: after that reading a
 * guide that still differs is of an older head, and is out of date.
 */
export function readAgainFor(
    guide: Pick<Guide, "head"> | null,
    head: string,
    readFor: ReadonlySet<string>,
): boolean {
    return guide !== null && guide.head !== head && !readFor.has(guide.head);
}

/** The model the agent newly chosen to write guides starts on: Claude Code's is Sonnet. */
export function guideModelFor(agent: string): string {
    return agent === CLAUDE ? "sonnet" : "";
}

/** A commit as the tab names it: its first seven characters. */
export function shortOid(oid: string): string {
    return oid.slice(0, 7);
}

/**
 * Who wrote a guide, in words: the agent's name, and its model where one was chosen, by the
 * name the agent gives it in `models` (else as it is).
 */
export function writerSaid(writer: GuideWriter, agentName: string, models: ModelList): string {
    return writer.model ? `${agentName} on ${modelName(models, writer.model)}` : agentName;
}

/**
 * When a guide was written, in seconds since 1970, from the store's way of writing times
 * (`2026-12-05 09:30:00`, in UTC), a timestamp in seconds, or ISO 8601; `null` if it reads as
 * none of them.
 */
export function writtenMoment(at: string): number | null {
    if (/^\d+$/.test(at)) {
        return Number(at);
    }
    const stored = /^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d$/.test(at) ? `${at.replace(" ", "T")}Z` : at;
    const moment = Date.parse(stored);
    return Number.isNaN(moment) ? null : moment / 1000;
}

/** When a guide was written, said as an age, or as it was written if it cannot be read. */
export function writtenSaid(at: string, now: number): string {
    const moment = writtenMoment(at);
    return moment === null ? at : age(moment, now);
}

/** A file a stop points at, and its lines: `null` for the whole file's diff. */
export interface StopFile {
    path: string;
    ranges: LineRange[] | null;
}

/**
 * The files a stop points at, each once, in the order the stop first names them, with every
 * range it names in it; a file named once without lines is shown whole.
 */
export function stopFiles(stop: GuideStop): StopFile[] {
    const files = new Map<string, LineRange[] | null>();
    for (const place of stop.places) {
        const before = files.has(place.path) ? (files.get(place.path) ?? null) : [];
        files.set(
            place.path,
            before === null || place.lines === null ? null : [...before, place.lines],
        );
    }
    return [...files].map(([path, ranges]) => ({ path, ranges }));
}

/** Lines as a place names them: `12-14`, or `12` for one line. */
export function rangeSaid(range: LineRange): string {
    return range.from === range.to ? `${range.from}` : `${range.from}-${range.to}`;
}

/** A file and the lines in it a stop points at: `src/a.ts:12-14, 30`, or the path alone. */
export function placeSaid(file: StopFile): string {
    return file.ranges === null
        ? file.path
        : `${file.path}:${file.ranges.map(rangeSaid).join(", ")}`;
}

/** The lines kept around those a stop points at, as a diff keeps around a change. */
const CONTEXT = 3;

const HUNK_HEAD = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@(.*)$/;

/** A line of a hunk, with where it stands. */
interface HunkLine {
    /** As the diff has it, its sign first. */
    raw: string;
    /** Whether it is code: not a note such as "\ No newline at end of file". */
    code: boolean;
    old: boolean;
    new: boolean;
    /** The old and new line numbers the hunk had reached at it, before it. */
    oldAt: number;
    newAt: number;
}

interface Hunk {
    /** What git wrote after the second `@@`: the function it is in, as git saw it. */
    section: string;
    lines: HunkLine[];
}

/** A line of a hunk as the diff writes it, at the numbers the hunk had reached. */
function hunkLine(raw: string, oldAt: number, newAt: number): HunkLine {
    const sign = raw[0];
    return {
        raw,
        code: sign === "+" || sign === "-" || sign === " ",
        old: sign === "-" || sign === " ",
        new: sign === "+" || sign === " ",
        oldAt,
        newAt,
    };
}

/** The hunks of one file's diff, and what comes before the first. */
function hunksOf(text: string): { head: string[]; hunks: Hunk[] } {
    const head: string[] = [];
    const hunks: Hunk[] = [];
    let oldAt = 0;
    let newAt = 0;
    for (const raw of text.split("\n")) {
        const start = HUNK_HEAD.exec(raw);
        const hunk = hunks.at(-1);
        if (start) {
            oldAt = Number(start[1]);
            newAt = Number(start[2]);
            hunks.push({ section: start[3] ?? "", lines: [] });
        } else if (hunk === undefined) {
            head.push(raw);
        } else {
            const line = hunkLine(raw, oldAt, newAt);
            oldAt += line.old ? 1 : 0;
            newAt += line.new ? 1 : 0;
            hunk.lines.push(line);
        }
    }
    return { head, hunks };
}

/**
 * Whether a line of code is among `ranges`, counted on the new side. A removed line stands
 * where the new file goes on after it, so the lines a change took away go with what took
 * their place.
 */
function inRanges(line: HunkLine, ranges: LineRange[]): boolean {
    return line.code && ranges.some((range) => range.from <= line.newAt && line.newAt <= range.to);
}

/** Which lines of a hunk are kept: those in `ranges`, `context` lines around them, and notes. */
function keptLines(lines: HunkLine[], ranges: LineRange[], context: number): boolean[] {
    const kept = lines.map(() => false);
    lines.forEach((line, index) => {
        if (inRanges(line, ranges)) {
            for (let near = index - context; near <= index + context; near++) {
                if (near >= 0 && near < kept.length) {
                    kept[near] = true;
                }
            }
        }
    });
    // A note says something of the line before it, and goes where that goes.
    return kept.map((keep, index) => (lines[index]?.code ? keep : (kept[index - 1] ?? false)));
}

/** A hunk's header for `lines`, which start at the numbers the first of them stands at. */
function headerOf(lines: HunkLine[], section: string): string {
    const first = lines[0];
    const olds = lines.filter((line) => line.old).length;
    const news = lines.filter((line) => line.new).length;
    return `@@ -${first?.oldAt ?? 0},${olds} +${first?.newAt ?? 0},${news} @@${section}`;
}

/** A stretch of lines kept together, and where in its hunk it starts. */
interface Stretch {
    start: number;
    lines: HunkLine[];
}

/** The lines of a hunk that are kept, in stretches of lines next to each other. */
function stretchesOf(hunk: Hunk, kept: boolean[]): Stretch[] {
    const stretches: Stretch[] = [];
    hunk.lines.forEach((line, index) => {
        const last = stretches.at(-1);
        if (!kept[index]) {
            return;
        }
        if (last && last.start + last.lines.length === index) {
            last.lines.push(line);
        } else {
            stretches.push({ start: index, lines: [line] });
        }
    });
    return stretches;
}

/**
 * A hunk cut to its lines that are kept, a header of its own over each stretch of them. Only
 * one that starts where the hunk does keeps what git wrote of the function it is in.
 */
function cutHunk(hunk: Hunk, ranges: LineRange[]): string[] {
    const kept = keptLines(hunk.lines, ranges, CONTEXT);
    return stretchesOf(hunk, kept).flatMap((stretch) => [
        headerOf(stretch.lines, stretch.start === 0 ? hunk.section : ""),
        ...stretch.lines.map((line) => line.raw),
    ]);
}

/**
 * One file's diff cut to the lines that overlap `ranges` (new-side line numbers), with three
 * lines around them, each stretch under a header of its own, so that the lines keep their
 * numbers, and a comment on one its place (`commentKey`). No ranges, or none that the diff
 * holds, is the whole diff.
 */
export function cutDiff(text: string, ranges: LineRange[] | null): string {
    if (ranges === null || ranges.length === 0) {
        return text;
    }
    const { head, hunks } = hunksOf(text);
    const cut = hunks.flatMap((hunk) => cutHunk(hunk, ranges));
    return cut.length === 0 ? text : [...head, ...cut].join("\n");
}

/** How many lines of a place a message holds at most. */
const LINES_IN_A_MESSAGE = 120;

/** What stands between two stretches of lines in a message: the lines left out. */
const GAP = "    …";

/** A place's lines as a message holds them, indented, so that they read as code. */
function linesFor(file: StopFile, diff: FileInDiff | undefined): string[] {
    if (diff === undefined) {
        return ["    (its diff is not in the pull request as read)"];
    }
    if (diff.binary) {
        return ["    (a binary file: no lines to show)"];
    }
    const stretches = hunksOf(diff.text).hunks.flatMap((hunk) => {
        const kept =
            file.ranges === null
                ? hunk.lines.map((line) => line.code)
                : keptLines(hunk.lines, file.ranges, 0);
        return stretchesOf(hunk, kept).map((stretch) =>
            stretch.lines.filter((line) => line.code).map((line) => `    ${line.raw}`),
        );
    });
    const lines = stretches.flatMap((stretch, index) =>
        index === 0 ? stretch : [GAP, ...stretch],
    );
    const shown = lines.slice(0, LINES_IN_A_MESSAGE);
    const more = stretches.flat().length - shown.filter((line) => line !== GAP).length;
    return more > 0 ? [...shown, `    (${more} more lines, in the pull request's diff)`] : shown;
}

/** What a stop is about, as a message names the pull request: its number, title and address. */
export type PullAsked = Pick<PullUnderReview, "number" | "title" | "url">;

/**
 * The message that asks about a stop, for the user to read, add the question to, and send: a
 * first line naming the stop and the pull request, as a session is titled after it; its
 * address; what the guide says of the stop, quoted, since an agent wrote it from text anyone
 * could write; then each file and lines it points at, with those lines. It ends there, where
 * the user types the question.
 */
export function stopMessage(
    pull: PullAsked,
    stopIndex: number,
    stop: GuideStop,
    diffs: FileInDiff[],
): string {
    const byPath = new Map(diffs.map((diff) => [diff.path, diff]));
    const said = [stop.title, ...(stop.why.trim() === "" ? [] : ["", stop.why])].join("\n");
    const parts = [
        `Stop ${stopIndex + 1} of the guide to ${pull.title} (pull request #${pull.number})`,
        pull.url,
        "",
        "An agent wrote a guide to this pull request from its diff. It says of this stop:",
        quoted(said),
    ];
    if (stop.look_closely) {
        parts.push("", "It marks it Look closely: it needs a decision only a maintainer can make.");
    }
    for (const file of stopFiles(stop)) {
        parts.push("", placeSaid(file), ...linesFor(file, byPath.get(file.path)));
    }
    return parts.join("\n");
}

/** A pull request's guide as the window holds it, by `draftKey`: in memory only. */
export interface GuideHeld {
    /** The guide kept; `null` for none. */
    guide: Guide | null;
    /** Whether one is being written now. */
    writing: boolean;
    /** Why the last reading or writing failed; `null` if it did not. */
    problem: GuideProblem | null;
    /** How many writes were started, so that a reading asked before one is not taken after it. */
    writes: number;
}

/** Why reading the kept guide, or writing one, failed: in the core's words. */
export interface GuideProblem {
    reading: boolean;
    said: string;
}

/** What is held of a pull request's guide before it is read. */
export const NOTHING_HELD: GuideHeld = { guide: null, writing: false, problem: null, writes: 0 };

/**
 * Whether a reading of the kept guide asked when `asked` writes were started is taken: not
 * while one is being written, nor once one was written since, which it would put back.
 */
export function readTaken(held: GuideHeld | undefined, asked: number): boolean {
    return held === undefined || (!held.writing && held.writes === asked);
}

/** What is held once a guide starts being written: the one before stays, in full, meanwhile. */
export function writingStarted(held: GuideHeld): GuideHeld {
    return { ...held, writing: true, problem: null, writes: held.writes + 1 };
}

/** What is held once a guide was written, or with `problem` was refused. */
export function writeDone(
    held: GuideHeld,
    done: { guide: Guide } | { problem: GuideProblem },
): GuideHeld {
    return { ...held, writing: false, ...done };
}
