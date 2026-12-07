/**
 * A level's plan: four waves of the swarm and then the boss, and how a wave enters.
 *
 * A wave's size is `12 + 5·wave + 6·(level−1)`, wave counted from 1, less 2 for each level it
 * comes before level 3, so the first two levels ease in. Quantity over quality: most of every wave
 * is the swarm's many, mites and skitters, and the tough kinds take their shares (`MIX`) as they
 * come in: spitters from the start (but for level 1's first wave), carapaces from level 2,
 * stingers from level 3 and hatchers from level 4, each a little more level on level and wave on
 * wave. From level 3 the formula alone holds, so after the third level's boss the levels only
 * grow.
 *
 * A wave enters in groups of one kind, a group every 1.1 s, as many as the kind's `group`: mites in
 * a buzzing cloud, the others in a formation picked by the run's generator, a line, a V or a sine
 * column. Groups of the kinds take turns, so a wave mixes as it comes rather than ending on its
 * toughest.
 *
 * A wave's units are of its level's rank (`rankOf`), and from the second wave a growing share of
 * them come one rank up, their colour telling which. From level 3 a wave brings husks too
 * (`husksFor`), and from level 4 mists (`mistsFor`), which drift in one by one.
 */

import { groupOf, rankOf, sizeOf } from "./enemies";
import { between, pick, type Rng, random } from "./rng";
import { HUD, HUSK, MIST, MIX, RANK, SCREEN, type Share, WAVE } from "./tuning";
import type { Bulk, EnemyKind, Husk, Mist, Path, Spawn } from "./types";

/** A wave of the swarm: its place in the run, and how many of each kind it sends. */
export interface WaveEntry {
    kind: "wave";
    level: number;
    wave: number;
    counts: Record<EnemyKind, number>;
}

/** One step of a level: a wave of the swarm, or the boss. */
export type Entry = WaveEntry | { kind: "boss"; level: number };

/** How a group stands as it enters. */
export type Formation = "line" | "v" | "sine" | "cloud";

/** The kinds, in the order their groups take turns. */
export const KINDS: readonly EnemyKind[] = [
    "mite",
    "skitter",
    "spitter",
    "carapace",
    "stinger",
    "hatcher",
];

/** The tough kinds, which take shares of a wave; the rest is mites and skitters. */
const TOUGH = ["spitter", "carapace", "stinger", "hatcher"] as const;

/** How many come in wave `wave` (from 1) of `level` (from 1). */
export function waveSize(level: number, wave: number): number {
    const ease = WAVE.ease * Math.max(0, WAVE.easeUntil - level);
    return WAVE.base + WAVE.perWaveSize * wave + WAVE.perLevelSize * (level - 1) - ease;
}

/** The share of a wave a tough kind takes. */
function shareOf(share: Share, level: number, wave: number): number {
    if (level < share.from) {
        return 0;
    }
    const grown = share.base + share.perLevel * (level - share.from) + share.perWave * (wave - 1);
    return Math.min(share.most, grown);
}

/** How many of each kind come in wave `wave` of `level`. */
export function waveCounts(level: number, wave: number): Record<EnemyKind, number> {
    const size = waveSize(level, wave);
    const counts: Record<EnemyKind, number> = {
        mite: 0,
        skitter: 0,
        spitter: 0,
        carapace: 0,
        stinger: 0,
        hatcher: 0,
    };
    for (const kind of TOUGH) {
        counts[kind] = Math.floor(size * shareOf(MIX[kind], level, wave));
    }
    const many = size - TOUGH.reduce((sum, kind) => sum + counts[kind], 0);
    counts.mite = Math.floor(many * MIX.mites);
    counts.skitter = many - counts.mite;
    return counts;
}

/** Level `level`'s plan: its waves, then the boss. */
export function levelPlan(level: number): Entry[] {
    const waves: Entry[] = Array.from({ length: WAVE.perLevel }, (_, index) => ({
        kind: "wave",
        level,
        wave: index + 1,
        counts: waveCounts(level, index + 1),
    }));
    return [...waves, { kind: "boss", level }];
}

/** The wave's groups, one kind each, the kinds taking turns. */
export function waveGroups(counts: Record<EnemyKind, number>): { kind: EnemyKind; size: number }[] {
    const left = { ...counts };
    const groups: { kind: EnemyKind; size: number }[] = [];
    while (KINDS.some((kind) => left[kind] > 0)) {
        for (const kind of KINDS) {
            const size = Math.min(groupOf(kind), left[kind]);
            if (size > 0) {
                groups.push({ kind, size });
                left[kind] -= size;
            }
        }
    }
    return groups;
}

/** Everything a wave sends, in the order it enters, each of its rank. */
export function spawnQueue(entry: WaveEntry, rng: Rng): Spawn[] {
    const rank = rankOf(entry.level);
    const promoted = RANK.promotePerWave * (entry.wave - 1);
    return waveGroups(entry.counts).flatMap((group, index) =>
        formationSpawns(group.kind, group.size, formationOf(group.kind, rng), rng).map((spawn) => ({
            ...spawn,
            at: WAVE.firstGap + index * WAVE.groupGap,
            rank: Math.min(RANK.top, rank + Number(random(rng) < promoted)),
        })),
    );
}

function formationOf(kind: EnemyKind, rng: Rng): Formation {
    return kind === "mite" ? "cloud" : pick(rng, ["line", "v", "sine"]);
}

/** A group of `size` of `kind` standing in `formation`, just off the right edge, of rank 0. */
export function formationSpawns(
    kind: EnemyKind,
    size: number,
    formation: Formation,
    rng: Rng,
): Spawn[] {
    const height = sizeOf(kind).height;
    const reach = reachOf(formation, size);
    const top = HUD.height + WAVE.margin + reach;
    const bottom = SCREEN.height - WAVE.margin - height - reach;
    const centre = top + random(rng) * Math.max(0, bottom - top);
    return Array.from({ length: size }, (_, index) => ({
        at: 0,
        kind,
        rank: 0,
        ...(formation === "cloud" ? puff(centre, rng) : slot(formation, index, centre)),
    }));
}

/** How far a formation reaches above and below its centre. */
function reachOf(formation: Formation, size: number): number {
    if (formation === "cloud") {
        return WAVE.cloudHeight / 2;
    }
    return formation === "v" ? Math.ceil((size - 1) / 2) * WAVE.vSpread : 0;
}

function slot(
    formation: Formation,
    index: number,
    centre: number,
): { x: number; y: number; path: Path; phase: number } {
    const x = SCREEN.width + WAVE.enterX;
    if (formation === "v") {
        const rank = Math.ceil(index / 2);
        const side = index % 2 === 1 ? -1 : 1;
        return {
            x: x + rank * WAVE.vDepth,
            y: centre + side * rank * WAVE.vSpread,
            path: "straight",
            phase: 0,
        };
    }
    const path: Path = formation === "sine" ? "sine" : "straight";
    return { x: x + index * WAVE.spacing, y: centre, path, phase: index * WAVE.sinePhase };
}

/** One of a cloud: somewhere in a box around `centre`, buzzing on its own beat. */
function puff(centre: number, rng: Rng): { x: number; y: number; path: Path; phase: number } {
    return {
        x: SCREEN.width + WAVE.enterX + random(rng) * WAVE.cloudDepth,
        y: centre + between(rng, -0.5, 0.5) * WAVE.cloudHeight,
        path: "sine",
        phase: random(rng) * Math.PI * 2,
    };
}

/** What drifts in with the waves, husks or mists: from when, how many at most, how spaced. */
interface Drifting {
    readonly from: number;
    readonly most: number;
    readonly lead: number;
    readonly gap: number;
    readonly largeShare: number;
    readonly margin: number;
    readonly small: { readonly height: number };
    readonly large: { readonly height: number };
}

/**
 * How many of `kind` wave `wave` of `level` brings: none before `kind.from`, then one, and one
 * more every other wave and every level on, up to `kind.most`.
 */
function driftCount(kind: Drifting, level: number, wave: number): number {
    if (level < kind.from) {
        return 0;
    }
    return Math.min(kind.most, level - kind.from + 1 + Math.floor((wave - 1) / 2));
}

/** `count` of `kind` off the right edge one behind another, at random heights in the play area. */
function driftLine(
    kind: Drifting,
    count: number,
    rng: Rng,
): { size: Bulk; x: number; y: number }[] {
    return Array.from({ length: count }, (_, index) => {
        const size: Bulk = random(rng) < kind.largeShare ? "large" : "small";
        const top = HUD.height + kind.margin;
        const bottom = SCREEN.height - kind.margin - kind[size].height;
        return {
            size,
            x: SCREEN.width + kind.lead + index * kind.gap,
            y: between(rng, top, bottom),
        };
    });
}

/** How many husks wave `wave` of `level` brings. */
export function husksFor(level: number, wave: number): number {
    return driftCount(HUSK, level, wave);
}

/** The husks of wave `wave` of `level`, off the right edge one behind another. */
export function huskLine(level: number, wave: number, rng: Rng): Husk[] {
    return driftLine(HUSK, husksFor(level, wave), rng);
}

/** How many mists wave `wave` of `level` brings. */
export function mistsFor(level: number, wave: number): number {
    return driftCount(MIST, level, wave);
}

/** The mists of wave `wave` of `level`, off the right edge one behind another. */
export function mistLine(level: number, wave: number, rng: Rng): Mist[] {
    return driftLine(MIST, mistsFor(level, wave), rng);
}
