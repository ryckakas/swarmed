// How loudly each kind of notice notifies, as the settings keep it (`notify`), the sound a notice
// with sound plays (`notify_sound`), and the repositories muted. Pure, so it can be tested.

import type { NoticeKind, NotifyLevel, Project, Settings } from "./api/types";
import { repositoriesOf } from "./chats";

/** The levels the core reads, in the order they are offered. */
const LEVELS: readonly NotifyLevel[] = ["sound", "quiet", "off"];

/** `notify_sound` for the system's own sound. */
export const SYSTEM_SOUND = "default";

/** `notify_sound` for no sound at all. */
export const NO_SOUND = "none";

/** How loudly `kind` notifies: as the user chose, or with sound, as a kind left out does. */
export function levelOf(settings: Pick<Settings, "notify">, kind: NoticeKind): NotifyLevel {
    const chosen = settings.notify?.[kind];
    return chosen !== undefined && LEVELS.includes(chosen) ? chosen : "sound";
}

/**
 * The levels with `kind` at `level`. The level is always written, Sound too, as the core keeps
 * what the user chose: a kind left out is one never chosen. Kinds this window does not know, kept
 * by a newer Swarmed, stay as they are.
 */
export function withNotifyLevel(
    levels: Record<string, NotifyLevel> | undefined,
    kind: NoticeKind,
    level: NotifyLevel,
): Record<string, NotifyLevel> {
    return { ...levels, [kind]: level };
}

/**
 * The sound the menu shows as chosen: the system's for a blank one, as the core reads it, and a
 * sound there is by its listed name, which the core matches whatever its case.
 */
export function chosenSound(sounds: string[] | null, chosen: string): string {
    const said = chosen.trim();
    const lower = said.toLowerCase();
    if (lower === "" || lower === SYSTEM_SOUND) {
        return SYSTEM_SOUND;
    }
    if (lower === NO_SOUND) {
        return NO_SOUND;
    }
    return sounds?.find((name) => name.toLowerCase() === lower) ?? said;
}

/**
 * The sounds a notice can play, as menu options: the system's own, none, then those this Mac has
 * (`null` while they are read). The one chosen is listed even before they come, or when this Mac
 * lacks it, so the menu shows it from the start and keeps its room.
 */
export function soundChoices(sounds: string[] | null, chosen: string): [string, string][] {
    const shown = chosenSound(sounds, chosen);
    const named = sounds ?? [];
    const own = shown !== SYSTEM_SOUND && shown !== NO_SOUND && !named.includes(shown);
    const listed = own ? [...named, shown] : named;
    return [
        [SYSTEM_SOUND, "System default"],
        [NO_SOUND, "None"],
        ...listed.map((name): [string, string] => [name, name]),
    ];
}

/** The repositories whose notices are muted, in the order the sidebar lists them. */
export function mutedRepositories(projects: Project[]): Project[] {
    return repositoriesOf(projects).filter((project) => project.muted);
}

/** What the bell on a repository's row does, by whether it is muted now. */
export function muteLabel(muted: boolean, repository: string): string {
    return `${muted ? "Unmute" : "Mute"} notifications of ${repository}`;
}
