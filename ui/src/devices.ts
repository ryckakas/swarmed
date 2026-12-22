// A task's own iOS Simulator and Android emulator (`devices.rs`), put into words: what the
// sidebar's badges say, what the session's header offers for them, and what the settings pick
// them from. Pure, so it can be tested.

import type {
    DeviceChoice,
    DeviceChoices,
    DeviceMark,
    DevicePlatform,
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
 * What a running device's badge says, in its title and to a screen reader. Only the
 * simulator's window can be brought forward: the emulator's is its own, which Swarmed cannot
 * raise, so its badge says where it is instead of offering to.
 */
export function badgeLabel(mark: DeviceMark, task: string): string {
    const name = deviceName(mark.platform);
    const until = `until it sits unused for a while or the ${task} is put away`;
    if (mark.platform === "ios") {
        return mark.ready
            ? `Its ${name} runs, ${until}: bring its window forward`
            : `Its ${name} is booting: its window opens once it has booted`;
    }
    const own = "its window is the emulator's own, which Swarmed cannot bring forward";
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
 * once it runs to bring the simulator's window forward, and to stop it. The emulator's window
 * cannot be brought forward, so a running one offers only to stop.
 */
export function deviceMenu(picked: DevicePlatform[], marks: DeviceMark[]): DeviceMenuGroup[] {
    return picked.map((platform) => {
        const mark = marks.find((one) => one.platform === platform);
        const name = deviceName(platform);
        const options: [string, string][] = [];
        if (mark === undefined) {
            options.push([`open:${platform}`, `Start the ${name}`]);
        } else if (platform === "ios") {
            options.push([`open:${platform}`, `Bring the ${name}'s window forward`]);
        }
        if (mark !== undefined) {
            options.push([`stop:${platform}`, `Stop the ${name}`]);
        }
        return { platform, label: `${name}: ${standing(mark)}`, options };
    });
}

/** What a choice in the header's menu asks for; `null` for the menu's title. */
export function menuChoice(
    value: string,
): { action: "open" | "stop"; platform: DevicePlatform } | null {
    const [action, platform] = value.split(":");
    if (!(action === "open" || action === "stop")) {
        return null;
    }
    return platform === "ios" || platform === "android" ? { action, platform } : null;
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
