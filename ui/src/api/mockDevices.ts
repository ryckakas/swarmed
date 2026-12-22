// The tasks' devices in the sample data, as the core runs them (`devices.rs`): an iOS Simulator
// and an Android emulator per task, made on first use. Nothing runs: a first start writes the
// device down as being made at once, booting in the sidebar though it is not made and has no id,
// for `MADE_IN`, as the core's `simctl create` or copy of the virtual device takes; one stopped
// meanwhile has its start refused, as the core refuses it. A device made already is written down
// booting at once. Either is booted `BOOTS_IN` later, as the core's records say it, and its start
// resolves then, as the core waits on the boot; one start of a device at a time, as the core's
// gate holds it. `fix-login-redirect`'s simulator runs from the
// start, `shop-142`'s emulator boots until `SAMPLE_BOOTED_AFTER` after the window opens, and
// `invoice-export`'s runs in a window of its own, started so before the settings said to draw it
// in the pane (`SAMPLE_DEVICES`). An emulator keeps the display it started with, on its mark
// (`windowed`), as the core's record does; one that does not run says the setting's. The
// settings' choices are read after `CHOICES_READ_IN`, so their room is
// held meanwhile. An Android SDK folder with `missing` in it has no emulator, and one with `bare`
// stands for a Mac with neither Xcode nor the SDK, so that each reason shows in the settings.
// A start is refused as the core refuses it: for a chat, a platform with nothing picked, and
// past `max_devices`, which the sample sets one above the three that run. An agent's start of
// the emulator in pane display opens its Device pane (`mockDevicePane.ts`) once taken on.

import type { Api } from "./client";
import type {
    AgentEvent,
    DeviceChoices,
    DeviceMark,
    DevicePlatform,
    DeviceState,
    Project,
    Settings,
    Task,
} from "./types";

/** What the sample devices need of the rest of the mock. */
export interface DeviceHost {
    projects(): Project[];
    settings(): Settings;
    /** Says something apart from any session, such as that the tree changed. */
    announce(event: AgentEvent): void;
    /** An agent asked for the task's emulator, which is drawn in its Device pane. */
    paneAsked(task: number, session: number): void;
    /** The task's device stopped: its Device pane shows it no more. */
    stopped(task: number, platform: DevicePlatform): void;
}

/** The devices that run in the sample from the start, by their task's name. */
export const SAMPLE_DEVICES: Record<string, DeviceMark[]> = {
    "fix-login-redirect": [{ platform: "ios", ready: true, windowed: true }],
    "shop-142": [{ platform: "android", ready: false, windowed: false }],
    "invoice-export": [{ platform: "android", ready: true, windowed: true }],
};

/**
 * How long a sample device takes to be made and written down once started, as the core asks
 * `simctl` and makes it, or copies the virtual device, before its record says it boots.
 */
export const MADE_IN = 2500;

/** How long the task's emulator cannot be read after `device unread`. */
export const UNREADABLE_FOR = 10_000;

/** How long a sample device takes to boot once written down. */
export const BOOTS_IN = 4000;

/** When `shop-142`'s emulator, booting from the start, has booted. */
export const SAMPLE_BOOTED_AFTER = 60_000;

/** How long the devices to pick from take to be read, as asking `simctl` and the emulator does. */
export const CHOICES_READ_IN = 1500;

/** Where the sample's Android SDK is found when the settings name none. */
const SAMPLE_SDK = "/Users/you/Library/Android/sdk";

const SAMPLE_CHOICES: DeviceChoices = {
    ios: {
        device_types: [
            { id: "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro", name: "iPhone 17 Pro" },
            { id: "com.apple.CoreSimulator.SimDeviceType.iPhone-17", name: "iPhone 17" },
            { id: "com.apple.CoreSimulator.SimDeviceType.iPhone-Air", name: "iPhone Air" },
            {
                id: "com.apple.CoreSimulator.SimDeviceType.iPad-Pro-13-inch-M5-12GB",
                name: "iPad Pro 13-inch (M5)",
            },
        ],
        runtimes: [
            { id: "com.apple.CoreSimulator.SimRuntime.iOS-27-0", name: "iOS 27.0" },
            { id: "com.apple.CoreSimulator.SimRuntime.iOS-26-2", name: "iOS 26.2" },
        ],
    },
    android: { avds: ["Pixel_9_API_36", "Pixel_Tablet_API_35"], sdk: SAMPLE_SDK },
    ios_missing: null,
    android_missing: null,
};

/** The task's device as the core says it in an error: by its platform's name, then why. */
export function refused(task: Task, platform: DevicePlatform, reason: string): Error {
    const name = platform === "ios" ? "iOS" : "Android";
    return new Error(`the ${name} device of \`${task.name}\`: ${reason}`);
}

/** Why the sample's Android has nothing to pick, for an SDK folder that says so. */
function androidMissing(sdk: string): string | null {
    return sdk.includes("missing") || sdk.includes("bare")
        ? `no Android emulator is in ${sdk}: install it with Android Studio's SDK Manager, or set the SDK's folder in Settings`
        : null;
}

/** The sample's devices: what each task has made, and what runs, on the tasks' own marks. */
export class MockDevices {
    /** The id of each task's device made, by task and platform. */
    private made = new Map<string, string>();
    /** The devices written down as being made, by task and platform, not made yet. */
    private making = new Set<string>();
    /** Each device's start under way, by task and platform: one at a time. */
    private starts = new Map<string, Promise<DeviceState>>();
    /** The emulators' ports, by task: the lowest even one free, kept, as the core does. */
    private ports = new Map<number, number>();
    /** Until when each task's emulator cannot be read (`device unread`), by task. */
    private unreadableUntil = new Map<number, number>();

    constructor(private host: DeviceHost) {
        setTimeout(() => {
            const sample = this.tasks().find((task) => task.name === "shop-142");
            if (sample) {
                this.booted(sample.id, "android");
            }
        }, SAMPLE_BOOTED_AFTER);
    }

    private tasks(): Task[] {
        return this.host.projects().flatMap((project) => project.tasks);
    }

    /** The task, which must be there and not archived. */
    task(id: number): Task {
        const task = this.tasks().find((one) => one.id === id && !one.archived);
        if (!task) {
            throw new Error(`the devices of \`task ${id}\`: there is no such task`);
        }
        return task;
    }

    private idOf(task: Task, platform: DevicePlatform): string {
        const key = `${task.id}-${platform}`;
        const known = this.made.get(key);
        if (known !== undefined) {
            return known;
        }
        const made =
            platform === "ios"
                ? `0D5C${String(task.id % 10_000).padStart(4, "0")}-7A3B-4C21-9E8F-1B2C3D4E5F60`
                : `emulator-${this.portOf(task.id)}`;
        this.made.set(key, made);
        return made;
    }

    private portOf(task: number): number {
        const taken = new Set(this.ports.values());
        let port = 5554;
        while (taken.has(port)) {
            port += 2;
        }
        this.ports.set(task, port);
        return port;
    }

    /**
     * The task's emulator cannot be read for `UNREADABLE_FOR`, as a record unreadable: long
     * enough to show its pane again, however often it reads, and short enough to read it again.
     */
    unreadable(id: number) {
        this.unreadableUntil.set(id, Date.now() + UNREADABLE_FOR);
    }

    /** How the task's device stands, as `deviceState` reads it, unless it cannot be read now. */
    read(id: number, platform: DevicePlatform): DeviceState {
        if (platform === "android" && (this.unreadableUntil.get(id) ?? 0) > Date.now()) {
            throw refused(this.task(id), platform, "its record could not be read");
        }
        return this.state(id, platform);
    }

    state(id: number, platform: DevicePlatform): DeviceState {
        const task = this.task(id);
        const mark = task.devices.find((one) => one.platform === platform);
        const key = `${id}-${platform}`;
        // One running in the sample from the start was made before the window opened; one
        // being made runs, to boot, but is not made yet.
        const made = !this.making.has(key) && (mark !== undefined || this.made.has(key));
        return {
            task_id: id,
            platform,
            made,
            running: mark !== undefined,
            ready: mark?.ready ?? false,
            id: made ? this.idOf(task, platform) : null,
            name: made ? this.nameOf(task, platform) : null,
            windowed: mark?.windowed ?? this.startsWindowed(platform),
        };
    }

    /**
     * Whether a device would start with a window of its own: the simulator always, the emulator
     * as the settings say. One that runs keeps what it started with, on its mark.
     */
    private startsWindowed(platform: DevicePlatform): boolean {
        return platform === "ios" || this.host.settings().android_display === "window";
    }

    private nameOf(task: Task, platform: DevicePlatform): string {
        if (platform === "android") {
            return `swarmed_${task.id}`;
        }
        const project = this.host.projects().find((one) => one.id === task.project_id);
        return `${project?.name ?? "?"}/${task.name} (Swarmed)`;
    }

    /** Why the task's device may not start now, as the core refuses it; `null` when it may. */
    private refusal(task: Task, platform: DevicePlatform): Error | null {
        const settings = this.host.settings();
        const project = this.host.projects().find((one) => one.id === task.project_id);
        if (project?.chats) {
            return refused(task, platform, "a chat has no device");
        }
        const picked = platform === "ios" ? settings.ios_device_type : settings.android_avd;
        if (picked.trim() === "") {
            return refused(task, platform, "no device is picked for it: pick one in Settings");
        }
        const missing = platform === "android" ? androidMissing(settings.android_sdk) : null;
        if (missing !== null) {
            return refused(task, platform, missing);
        }
        const others = this.tasks()
            .filter((one) => !one.archived)
            .flatMap((one) => one.devices.map((mark) => ({ task: one.id, mark })))
            .filter((one) => !(one.task === task.id && one.mark.platform === platform));
        if (others.length >= settings.max_devices) {
            const most = settings.max_devices;
            return refused(
                task,
                platform,
                `the settings allow ${most} at once, and as many run already: stop one, or allow more in Settings`,
            );
        }
        return null;
    }

    /**
     * Starts the task's device, making it first, and resolves once it has booted, as the core's
     * `device_open` does; one that runs already resolves at once, or once it has booted. A
     * second start while one is under way waits for it, then starts again if it must.
     */
    async open(id: number, platform: DevicePlatform): Promise<DeviceState> {
        const key = `${id}-${platform}`;
        const under = this.starts.get(key);
        if (under !== undefined) {
            await under.catch(() => undefined);
            return this.open(id, platform);
        }
        const started = this.started(id, platform);
        this.starts.set(key, started);
        try {
            return await started;
        } finally {
            this.starts.delete(key);
        }
    }

    private async started(id: number, platform: DevicePlatform): Promise<DeviceState> {
        const task = this.task(id);
        const running = task.devices.find((one) => one.platform === platform);
        if (running === undefined) {
            const refusal = this.refusal(task, platform);
            if (refusal !== null) {
                throw refusal;
            }
            this.written(task, platform);
            await this.make(task, platform);
            await new Promise((done) => setTimeout(done, BOOTS_IN));
            this.booted(id, platform);
        } else if (!running.ready) {
            await new Promise((done) => setTimeout(done, BOOTS_IN));
            this.booted(id, platform);
        }
        return this.state(id, platform);
    }

    /** The task's device written down, booting: being made, or made already. */
    private written(task: Task, platform: DevicePlatform) {
        if (!task.devices.some((one) => one.platform === platform)) {
            const windowed = this.startsWindowed(platform);
            task.devices = [...task.devices, { platform, ready: false, windowed }];
            this.host.announce({ type: "tree_changed" });
        }
    }

    /**
     * Makes the task's device if it is not made yet, as the core does, for `MADE_IN`: written
     * down as being made meanwhile, with no id. Stopped meanwhile, the start is refused.
     */
    private async make(task: Task, platform: DevicePlatform) {
        const key = `${task.id}-${platform}`;
        if (this.made.has(key)) {
            return;
        }
        this.making.add(key);
        await new Promise((done) => setTimeout(done, MADE_IN));
        if (!this.making.delete(key)) {
            throw refused(task, platform, "it was stopped while it was made");
        }
        this.idOf(task, platform);
    }

    /** The task's device has booted, if it still boots. */
    private booted(id: number, platform: DevicePlatform) {
        const task = this.tasks().find((one) => one.id === id);
        const mark = task?.devices.find((one) => one.platform === platform);
        if (task && mark && !mark.ready) {
            task.devices = task.devices.map((one) =>
                one.platform === platform ? { ...one, ready: true } : one,
            );
            this.host.announce({ type: "tree_changed" });
        }
    }

    /** Stops the task's device; one being made is forgotten, and its start refused. */
    stop(id: number, platform: DevicePlatform) {
        const task = this.task(id);
        const key = `${id}-${platform}`;
        if (!this.making.delete(key) && task.devices.some((one) => one.platform === platform)) {
            // One that ran in the sample from the start is made, and kept so.
            this.idOf(task, platform);
        }
        if (task.devices.some((one) => one.platform === platform)) {
            task.devices = task.devices.filter((one) => one.platform !== platform);
            this.host.stopped(id, platform);
            this.host.announce({ type: "tree_changed" });
        }
    }

    /** What the devices can be picked from, read after a moment, or why a platform has none. */
    async choices(): Promise<DeviceChoices> {
        await new Promise((done) => setTimeout(done, CHOICES_READ_IN));
        const sdk = this.host.settings().android_sdk;
        const bare = sdk.includes("bare");
        const android = androidMissing(sdk);
        return {
            ios: bare ? null : structuredClone(SAMPLE_CHOICES.ios),
            android:
                android === null
                    ? { avds: [...(SAMPLE_CHOICES.android?.avds ?? [])], sdk: sdk || SAMPLE_SDK }
                    : null,
            ios_missing: bare ? "Xcode was not found: the iOS Simulator comes with it" : null,
            android_missing: android,
        };
    }

    /**
     * What an agent's `show_browser` with `device` answers, once the device has booted (the
     * core's `device_for_agent`): its id and how to use it. Throws why it could not start. The
     * emulator in pane display opens its Device pane for the task on screen as its start is
     * taken on (`session` asked), as the core publishes `show`.
     */
    async forAgent(id: number, platform: DevicePlatform, session: number): Promise<string> {
        const opening = this.open(id, platform);
        const inPane = platform === "android" && this.host.settings().android_display === "pane";
        // Taken on at once, unless refused or waiting on a start under way.
        const task = this.tasks().find((one) => one.id === id);
        if (inPane && task?.devices.some((one) => one.platform === platform)) {
            this.host.paneAsked(id, session);
        }
        const state = await opening;
        const device = state.id ?? "";
        if (platform === "ios") {
            return `The task's own iOS Simulator runs: ${state.name}, UDID ${device}. Build for it with \`xcodebuild -destination id=${device}\`, and use \`xcrun simctl <command> ${device}\`, never \`booted\`. Do not boot, create or erase another simulator.`;
        }
        return `The task's own Android emulator runs as ${device}. Use \`adb -s ${device}\`; ANDROID_SERIAL names it too. Do not start another emulator.`;
    }
}

export type DeviceApi = Pick<Api, "deviceChoices" | "deviceState" | "deviceOpen" | "deviceStop">;

export function devicesApi(devices: MockDevices): DeviceApi {
    return {
        deviceChoices: () => devices.choices(),
        deviceState: async (id, platform) => devices.read(id, platform),
        deviceOpen: (id, platform) => devices.open(id, platform),
        deviceStop: async (id, platform) => devices.stop(id, platform),
    };
}
