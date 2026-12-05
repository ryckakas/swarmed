/**
 * A level's plan: four waves of the swarm and then the boss, and how a wave enters.
 *
 * A wave's size is `6 + 3·wave + 4·(level−1)`, wave counted from 1, and its mix moves to the
 * tougher kinds level on level: spitters from the start, carapaces from level 2. The formula
 * holds for every level, so after the third level's boss the levels only grow.
 *
 * A wave enters in groups of up to five of one kind, a group every 1.6 s, each in a formation
 * picked by the run's generator: a line, a V or a sine column. Groups of the kinds take turns, so
 * a wave mixes as it comes rather than ending on its toughest.
 */

import { sizeOf } from "./enemies";
import { pick, type Rng, random } from "./rng";
import { HUD, MIX, SCREEN, WAVE } from "./tuning";
import type { EnemyKind, Path, Spawn } from "./types";

/** One step of a level: a wave of the swarm, or the boss. */
export type Entry =
    | { kind: "wave"; level: number; wave: number; counts: Record<EnemyKind, number> }
    | { kind: "boss"; level: number };

/** How a group stands as it enters. */
export type Formation = "line" | "v" | "sine";

/** How many come in wave `wave` (from 1) of `level` (from 1). */
export function waveSize(level: number, wave: number): number {
    return WAVE.base + WAVE.perWaveSize * wave + WAVE.perLevelSize * (level - 1);
}

/** How many of each kind come in wave `wave` of `level`. */
export function waveCounts(level: number, wave: number): Record<EnemyKind, number> {
    const size = waveSize(level, wave);
    const spitterShare = Math.min(
        MIX.spitterMax,
        MIX.spitterBase + MIX.spitterPerLevel * (level - 1) + MIX.spitterPerWave * (wave - 1),
    );
    const carapaceShare =
        level < MIX.carapaceFrom
            ? 0
            : Math.min(
                  MIX.carapaceMax,
                  MIX.carapacePerLevel * (level - 1) + MIX.carapacePerWave * (wave - 1),
              );
    const spitter = Math.floor(size * spitterShare);
    const carapace = Math.floor(size * carapaceShare);
    return { skitter: size - spitter - carapace, spitter, carapace };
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
    const kinds: EnemyKind[] = ["skitter", "spitter", "carapace"];
    const left = { ...counts };
    const groups: { kind: EnemyKind; size: number }[] = [];
    while (kinds.some((kind) => left[kind] > 0)) {
        for (const kind of kinds) {
            const size = Math.min(WAVE.groupSize, left[kind]);
            if (size > 0) {
                groups.push({ kind, size });
                left[kind] -= size;
            }
        }
    }
    return groups;
}

/** Everything a wave sends, in the order it enters. */
export function spawnQueue(counts: Record<EnemyKind, number>, rng: Rng): Spawn[] {
    return waveGroups(counts).flatMap((group, index) =>
        formationSpawns(group.kind, group.size, pick(rng, ["line", "v", "sine"]), rng).map(
            (spawn) => ({ ...spawn, at: WAVE.firstGap + index * WAVE.groupGap }),
        ),
    );
}

/** A group of `size` of `kind` standing in `formation`, just off the right edge. */
export function formationSpawns(
    kind: EnemyKind,
    size: number,
    formation: Formation,
    rng: Rng,
): Spawn[] {
    const height = sizeOf(kind).height;
    const reach = formation === "v" ? Math.ceil((size - 1) / 2) * WAVE.vSpread : 0;
    const top = HUD.height + WAVE.margin + reach;
    const bottom = SCREEN.height - WAVE.margin - height - reach;
    const centre = top + random(rng) * Math.max(0, bottom - top);
    return Array.from({ length: size }, (_, index) => ({
        at: 0,
        kind,
        ...slot(formation, index, centre),
    }));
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
