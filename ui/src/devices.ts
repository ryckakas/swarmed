// A task's own iOS Simulator and Android emulator (`devices.rs`), put into words: what the
// sidebar's badges say, what the session's header offers for them, and what the settings pick
// them from; and what is drawn while a start from this window is under way, before the core has
// written the device down. Pure, so it can be tested.

import type {
    DeviceChoice,
    DeviceChoices,
    DeviceMark,
    DevicePlatform,
    Project,
    Settings,
} from "./api/types";

/** Both, in the order everything lists them: iOS first, as the core does. */
export const PLATFORMS: DevicePlatform[] = ["ios", "android"];

/** How many devices the settings may let run at once, as the core takes it (`DEVICE_LIMITS`). */
export const DEVICE_LIMITS = { min: 1, max: 8 } as const;

/** How many devices may run at once unless the settings say otherwise (`DEVICES_AT_ONCE`). */
export const DEVICES_AT_ONCE = 2;

/** What a platform's device is called. */
export function deviceName(platform: DevicePlatform): string {
    return platform === "ios" ? "iOS Simulator" : "Android emulator";
}

/** How many devices typed may run at once, within what the core takes; the default for none. */
export function devicesWithin(typed: string): number {
    const count = Math.round(Number(typed));
    if (typed.trim() === "" || !Number.isFinite(count)) {
        return DEVICES_AT_ONCE;
    }
    return Math.min(DEVICE_LIMITS.max, Math.max(DEVICE_LIMITS.min, count));
}

/** The platforms the settings pick a device for: a task has no device of one with none. */
export function pickedPlatforms(
    settings: Pick<Settings, "ios_device_type" | "android_avd">,
): DevicePlatform[] {
    const picked = { ios: settings.ios_device_type, android: settings.android_avd };
    return PLATFORMS.filter((platform) => picked[platform].trim() !== "");
}

/** A task's running devices in the order its row shows them, iOS first. */
export function marksInOrder(marks: DeviceMark[]): DeviceMark[] {
    return PLATFORMS.flatMap((platform) => marks.filter((mark) => mark.platform === platform));
}

/**
 * The devices started from this window that the tree does not show yet, by task id. The core
 * writes a device down as its start takes it on, as being made (`simctl create`, or the virtual
 * device copied) or booting, and the window sees that only once it reads the tree again; running
 * work is never hidden, so each is drawn booting from the press until then.
 */
export type DevicesStarting = Record<number, DevicePlatform[]>;

/**
 * What a task's devices are drawn as, iOS first: those the tree shows, and each start under way
 * that it does not show yet, booting, with a window of its own as it will start: the simulator
 * always, the emulator as the settings say (`androidWindowed`).
 */
export function devicesShown(
    marks: DeviceMark[],
    starting: DevicePlatform[] = [],
    androidWindowed = false,
): DeviceMark[] {
    const unseen = starting
        .filter((platform) => !marks.some((mark) => mark.platform === platform))
        .map(
            (platform): DeviceMark => ({
                platform,
                ready: false,
                windowed: platform === "ios" || androidWindowed,
            }),
        );
    return marksInOrder([...marks, ...unseen]);
}

/** Task `taskId`'s devices as the tree shows them; `null` where it lists no such task at work. */
function marksOf(projects: Project[], taskId: number): DeviceMark[] | null {
    const tasks = projects.flatMap((project) => project.tasks);
    const task = tasks.find((one) => one.id === taskId && !one.archived);
    return task?.devices ?? null;
}

/**
 * The starts with task `taskId`'s device on `platform` under way too; the same object for one
 * under way already, and for one the tree shows, booting or running, which draws itself.
 */
export function withDeviceStart(
    starting: DevicesStarting,
    projects: Project[],
    taskId: number,
    platform: DevicePlatform,
): DevicesStarting {
    const marks = marksOf(projects, taskId) ?? [];
    const under = starting[taskId] ?? [];
    if (under.includes(platform) || marks.some((mark) => mark.platform === platform)) {
        return starting;
    }
    return { ...starting, [taskId]: [...under, platform] };
}

/** The starts without that one, which ended: booted or refused. The same object if it was not. */
export function withoutDeviceStart(
    starting: DevicesStarting,
    taskId: number,
    platform: DevicePlatform,
): DevicesStarting {
    const under = starting[taskId] ?? [];
    if (!under.includes(platform)) {
        return starting;
    }
    const left = under.filter((one) => one !== platform);
    const kept = { ...starting };
    if (left.length === 0) {
        delete kept[taskId];
    } else {
        kept[taskId] = left;
    }
    return kept;
}

/**
 * The starts the tree read now does not show yet: one goes once the tree shows its device,
 * booting or running, from where its record draws it, and with its task, once that is no longer
 * listed or is put away. The same object if none went.
 */
export function deviceStartsUnseen(
    starting: DevicesStarting,
    projects: Project[],
): DevicesStarting {
    let kept = starting;
    for (const [id, platforms] of Object.entries(starting)) {
        const taskId = Number(id);
        const marks = marksOf(projects, taskId);
        for (const platform of platforms) {
            if (marks === null || marks.some((mark) => mark.platform === platform)) {
                kept = withoutDeviceStart(kept, taskId, platform);
            }
        }
    }
    return kept;
}

/**
 * What a running device's badge says, in its title and to a screen reader. Only the
 * simulator's window can be brought forward: the emulator's is its own, which Swarmed cannot
 * raise, so its badge says where it is instead of offering to: for one started without a window
 * (`windowed`), the task's Device pane.
 */
export function badgeLabel(mark: DeviceMark, task: string): string {
    const name = deviceName(mark.platform);
    const until = `until it sits unused for a while or the ${task} is put away`;
    if (mark.platform === "ios") {
        return mark.ready
            ? `Its ${name} runs, ${until}: bring its window forward`
            : `Its ${name} is booting: its window opens once it has booted`;
    }
    const own = !mark.windowed
        ? `it is drawn in the ${task}'s Device pane, with no window of its own`
        : "its window is the emulator's own, which Swarmed cannot bring forward";
    return mark.ready ? `Its ${name} runs, ${until}; ${own}` : `Its ${name} is booting; ${own}`;
}

/** How a device stands in words, for the header's menu: running, booting, or not running. */
function standing(mark: DeviceMark | undefined): string {
    if (mark === undefined) {
        return "not running";
    }
    return mark.ready ? "runs" : "booting";
}

/** One platform's part of the header's menu: its device and how it stands, then what to do. */
export interface DeviceMenuGroup {
    platform: DevicePlatform;
    label: string;
    options: [value: string, label: string][];
}

/**
 * What the session's header offers for each platform picked: to start the task's device, or
 * once it is written down to stop it, and once the simulator has booted to bring its window
 * forward. One booting, or still being made (written down as booting, with no id yet), has no
 * window to bring forward; and the emulator's never can be, so it offers only to stop. A start
 * under way that the tree does not show yet (`starting`) is booting and offers nothing: the core
 * has nothing written down to stop until then. In pane display (`androidInPane`), the emulator
 * starts in its Device pane; one written down, booting or running, can be shown there if it was
 * started without a window of its own (`windowed`), whatever the settings say now.
 */
export function deviceMenu(
    picked: DevicePlatform[],
    marks: DeviceMark[],
    starting: DevicePlatform[] = [],
    androidInPane = false,
): DeviceMenuGroup[] {
    return picked.map((platform) => {
        const mark = marks.find((one) => one.platform === platform);
        const name = deviceName(platform);
        if (mark === undefined && starting.includes(platform)) {
            return { platform, label: `${name}: booting`, options: [] };
        }
        const options = menuOptions(platform, mark, platform === "android" && androidInPane);
        return { platform, label: `${name}: ${standing(mark)}`, options };
    });
}

/**
 * What the header's menu offers for a platform's device, written down as `mark` or not: a start
 * goes as the settings say (`startsInPane`), and one that runs is shown in the pane only if it
 * was started without a window, whatever the settings say now.
 */
function menuOptions(
    platform: DevicePlatform,
    mark: DeviceMark | undefined,
    startsInPane: boolean,
): [string, string][] {
    const name = deviceName(platform);
    if (mark === undefined) {
        return [[`open:${platform}`, `Start the ${name}${startsInPane ? " in the pane" : ""}`]];
    }
    const stop: [string, string] = [`stop:${platform}`, `Stop the ${name}`];
    if (platform === "ios" && mark.ready) {
        return [[`open:${platform}`, `Bring the ${name}'s window forward`], stop];
    }
    return mark.windowed ? [stop] : [[`pane:${platform}`, `Show the ${name} in the pane`], stop];
}

/** What the header's menu can ask for: a start, a stop, or the emulator shown in its pane. */
export type MenuAction = "open" | "stop" | "pane";

/** What a choice in the header's menu asks for; `null` for the menu's title. */
export function menuChoice(value: string): { action: MenuAction; platform: DevicePlatform } | null {
    const [action, platform] = value.split(":");
    if (!(action === "open" || action === "stop" || action === "pane")) {
        return null;
    }
    if (action === "pane") {
        // Only the emulator is drawn in a pane.
        return platform === "android" ? { action, platform } : null;
    }
    return platform === "ios" || platform === "android" ? { action, platform } : null;
}

/**
 * Whether a choice in the header's menu opens the Device pane: showing the emulator there, and
 * starting it while the settings draw it there (`androidInPane`); never a stop.
 */
export function opensPane(
    choice: { action: MenuAction; platform: DevicePlatform } | null,
    androidInPane: boolean,
): boolean {
    if (choice === null || choice.platform !== "android") {
        return false;
    }
    return choice.action === "pane" || (choice.action === "open" && androidInPane);
}

/** The header button's name: what it offers, and which devices run. */
export function deviceButtonLabel(marks: DeviceMark[], task: string): string {
    const offered = `The ${task}'s own devices: start one, bring it forward or stop it`;
    const running = marksInOrder(marks).map(
        (mark) => `the ${deviceName(mark.platform)} ${mark.ready ? "runs" : "is booting"}`,
    );
    return running.length === 0 ? offered : `${offered}. Now ${running.join(" and ")}`;
}

/**
 * A picker's options: none first, then those listed; the one picked is kept, by its id, even
 * where it is not listed (a runtime since removed, or a list that could not be read), so the
 * menu never shows another than what the settings hold.
 */
export function choiceOptions(
    listed: DeviceChoice[],
    picked: string,
    none: string,
): [string, string][] {
    const known = picked === "" || listed.some((choice) => choice.id === picked);
    const all = known ? listed : [...listed, { id: picked, name: picked }];
    return [["", none], ...all.map((choice): [string, string] => [choice.id, choice.name])];
}

/** The Android virtual devices as choices, named as Android Studio shows them: with spaces. */
export function avdChoices(avds: string[]): DeviceChoice[] {
    return avds.map((avd) => ({ id: avd, name: avd.replaceAll("_", " ") }));
}

/** What the settings say of a platform that offers nothing to pick, as a sentence. */
export function missingSaid(reason: string): string {
    const said = reason.trim();
    const capital = said.charAt(0).toUpperCase() + said.slice(1);
    return /[.!?]$/.test(capital) ? capital : `${capital}.`;
}

/**
 * Why a platform offers nothing to pick, in words: what the core said, or that the choices
 * could not be asked for at all (`failed`). `null` while they are read, and where it offers some.
 */
export function platformMissing(
    platform: DevicePlatform,
    choices: DeviceChoices | null,
    failed: string | null,
): string | null {
    if (failed !== null) {
        return missingSaid(`the devices could not be listed: ${failed}`);
    }
    const reason = platform === "ios" ? choices?.ios_missing : choices?.android_missing;
    return reason ? missingSaid(reason) : null;
}
