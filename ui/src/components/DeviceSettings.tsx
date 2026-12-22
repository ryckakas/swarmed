import { type ReactNode, useEffect, useState } from "react";
import { api } from "../api";
import type { AndroidDisplay, DeviceChoices, DevicePlatform, Settings } from "../api/types";
import { MAX_IDLE_MINUTES, minutesWithin } from "../browser";
import {
    avdChoices,
    choiceOptions,
    DEVICE_LIMITS,
    devicesWithin,
    platformMissing,
} from "../devices";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { Picker } from "./Picker";
import { ChangesRow, CountField, Row } from "./SettingsRow";
import { Skeleton } from "./Skeleton";
import { Switch } from "./Switch";

/** What the devices are picked from: `null` while read, or why they could not be (`failed`). */
interface Read {
    choices: DeviceChoices | null;
    failed: string | null;
}

/**
 * The devices to pick from, asked of the core once the section is shown and again when the SDK
 * changes, since that is where the emulator lists them. Only an answer for the section still
 * shown, and for the SDK last asked about, is taken.
 */
function useDeviceChoices(sdk: string): Read {
    const [read, setRead] = useState<Read>({ choices: null, failed: null });
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked again when the SDK changes
    useEffect(() => {
        let current = true;
        setRead({ choices: null, failed: null });
        api.deviceChoices().then(
            (choices) => current && setRead({ choices, failed: null }),
            (error: unknown) => current && setRead({ choices: null, failed: String(error) }),
        );
        return () => {
            current = false;
        };
    }, [sdk]);
    return read;
}

/** Where a task's Android emulator is shown, as the choice names each. */
const ANDROID_DISPLAYS: [AndroidDisplay, string][] = [
    ["pane", "In a pane beside the conversation"],
    ["window", "In a window of its own"],
];

/**
 * A task's own iOS Simulator and Android emulator (`devices.rs`): what each is made as, picked
 * from what this Mac has, where the emulator is shown and whether it starts from a snapshot,
 * then the Android SDK that runs them, how many may run at once and when an unused one stops.
 * The pickers keep their room while what they offer is read; a platform that offers nothing
 * says why in their place.
 */
export function DeviceSettings({ settings }: { settings: Settings }) {
    const words = useWords();
    const read = useDeviceChoices(settings.android_sdk);
    const { task, tasks, agents } = words.terms;
    return (
        <section className="settings-group" aria-label="Devices">
            <h3>Devices</h3>
            <p className="aside">
                Each {task} can have an iOS Simulator and an Android emulator of its own, made the
                first time it is started: from a session's header, or by its {agents}, whose tools
                are pointed at it and at no other. The simulator runs in a window of its own; the
                emulator is drawn in the {task}'s Device pane, or in its own window, as set below.
                What is installed on one stays with the {task}, and goes when it is removed. A
                platform with no device picked gives {tasks} none.
            </p>
            <Row
                label="iOS Simulator"
                hint={`What a ${task}'s simulator is made as, and on which iOS. One already made stays what it was made as.`}
            >
                <Offered platform="ios" read={read}>
                    <IosPickers settings={settings} read={read} />
                </Offered>
            </Row>
            <Row
                label="Android emulator"
                hint={`The virtual device a ${task}'s own is copied from: its settings, not its data, so what one ${task} installs never meets another's.`}
            >
                <Offered platform="android" read={read}>
                    <AvdPicker settings={settings} read={read} />
                </Offered>
            </Row>
            <AndroidDisplayRow settings={settings} />
            <QuickBootRow settings={settings} />
            <SdkRow settings={settings} found={read.choices?.android?.sdk ?? null} />
            <AtOnceRow settings={settings} />
            <IdleRow settings={settings} />
        </section>
    );
}

/**
 * A platform's pickers once what they offer is read, held at their size before (`children`), or
 * why the platform offers nothing, in their place.
 */
function Offered({
    platform,
    read,
    children,
}: {
    platform: DevicePlatform;
    read: Read;
    children: ReactNode;
}) {
    const missing = platformMissing(platform, read.choices, read.failed);
    if (missing !== null) {
        // At least as tall as the skeletons it replaces (`data-platform`), so nothing moves.
        return (
            <p className="settings-hint device-missing" data-platform={platform}>
                {missing}
            </p>
        );
    }
    if (read.choices === null) {
        // iOS picks a device type and a runtime; Android a virtual device.
        return (
            <span className="device-pickers" aria-busy={true}>
                <span className="unseen">Reading the devices this Mac has…</span>
                <Skeleton className="device-skeleton-picker" />
                {platform === "ios" && <Skeleton className="device-skeleton-picker" />}
            </span>
        );
    }
    return <span className="device-pickers">{children}</span>;
}

function IosPickers({ settings, read }: { settings: Settings; read: Read }) {
    const change = useStore((state) => state.changeSettings);
    const ios = read.choices?.ios;
    return (
        <>
            <Picker
                label="The kind of iOS Simulator a task's own is made as"
                value={settings.ios_device_type}
                onChange={(ios_device_type) => void change(api, { ios_device_type })}
                options={choiceOptions(ios?.device_types ?? [], settings.ios_device_type, "None")}
                className="device-picker"
            />
            <Picker
                label="The iOS a task's simulator is made on"
                value={settings.ios_runtime}
                onChange={(ios_runtime) => void change(api, { ios_runtime })}
                options={choiceOptions(ios?.runtimes ?? [], settings.ios_runtime, "The newest iOS")}
                className="device-picker"
            />
        </>
    );
}

function AvdPicker({ settings, read }: { settings: Settings; read: Read }) {
    const change = useStore((state) => state.changeSettings);
    const avds = avdChoices(read.choices?.android?.avds ?? []);
    return (
        <Picker
            label="The Android virtual device a task's own is copied from"
            value={settings.android_avd}
            onChange={(android_avd) => void change(api, { android_avd })}
            options={choiceOptions(avds, settings.android_avd, "None")}
            className="device-picker"
        />
    );
}

/**
 * Where a task's emulator is shown: drawn in its Device pane, with no window of its own (the
 * default), or in the emulator's own window. Each way says what it changes, and that a change
 * waits for the emulator's next start, which boots it afresh.
 */
function AndroidDisplayRow({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const { task, agents } = words.terms;
    return (
        <ChangesRow
            label="Show the Android emulator"
            said={`Where a ${task}'s Android emulator is shown.`}
            changes={[
                `In a pane beside the conversation: it runs with no window of its own, and its screen is drawn in the ${task}'s Device pane, where you tap, swipe and type on it. Its pictures are made only while the pane is on screen and the window shows, and never kept.`,
                "In a window of its own: the emulator draws its screen there itself, as Android Studio's does, and Swarmed cannot bring that window forward.",
                `A change applies at the emulator's next start, which boots it afresh: one that runs keeps its way until then, and its pane offers to start it again. ${capitalized(agents)} reach it through adb either way.`,
            ]}
            after={`${capitalized(agents)} cannot change this.`}
        >
            <Picker
                label={`Where a ${task}'s Android emulator is shown`}
                value={settings.android_display}
                onChange={(value) => void change(api, { android_display: value as AndroidDisplay })}
                options={ANDROID_DISPLAYS}
            />
        </ChangesRow>
    );
}

/**
 * Whether a task's emulator starts from its snapshot (quick boot), off unless turned on: a
 * quicker start traded for disk and for what a crash loses, so each side is said beside it.
 */
function QuickBootRow({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const { task, agents } = words.terms;
    return (
        <ChangesRow
            label="Android quick boot"
            said={`A ${task}'s emulator starts from the snapshot it saved as it last stopped, instead of booting afresh.`}
            changes={[
                `On: it starts in a few seconds, but each ${task}'s keeps a snapshot of about 4 GB more on disk, and after a crash everything written on it since it last stopped cleanly is lost.`,
                "Off: it boots afresh in about 15 seconds, keeps everything installed on it even after a crash, and needs no snapshot.",
            ]}
            after={`Turned off, a snapshot saved while it was on is deleted at the next start. ${capitalized(agents)} cannot change this.`}
        >
            <Switch
                label={`Start a ${task}'s Android emulator from its snapshot`}
                checked={settings.android_quick_boot}
                onChange={(android_quick_boot) => void change(api, { android_quick_boot })}
            />
        </ChangesRow>
    );
}

/** The Android SDK's folder, typed as the browser's program is; the one found shows unset. */
function SdkRow({ settings, found }: { settings: Settings; found: string | null }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const [sdk, setSdk] = useState(settings.android_sdk);
    const keep = () => {
        if (sdk.trim() !== settings.android_sdk) {
            void change(api, { android_sdk: sdk.trim() });
        }
    };
    return (
        <Row
            label="Android SDK"
            hint={`The folder whose emulator and adb run the emulators. Empty: ANDROID_HOME or ANDROID_SDK_ROOT if Swarmed was started with them, which an app opened from the Finder is not, else where Android Studio puts it. ${capitalized(words.terms.agents)} cannot change this: it names programs Swarmed runs.`}
        >
            <input
                className="key-input mono android-sdk"
                aria-label="The Android SDK's folder"
                placeholder={found ?? "Found by itself"}
                spellCheck={false}
                value={sdk}
                onChange={(event) => setSdk(event.target.value)}
                onBlur={keep}
                onKeyDown={(event) => event.key === "Enter" && keep()}
            />
        </Row>
    );
}

function AtOnceRow({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const { task, agents } = words.terms;
    return (
        <ChangesRow
            label="Devices at once"
            said={`How many devices may run at once, every ${task}'s simulator and emulator counted together, whoever started them.`}
            changes={[
                "Each device takes several gigabytes of memory while it runs, an Android emulator 6 to 7 GB, so each one more can slow this Mac down.",
                `A start past it, by you or by ${agents}, is refused with why: no device is stopped to make room. Stop one, or allow more here.`,
                "Lowering it stops none that runs: it counts at the next start.",
            ]}
            after={`From ${DEVICE_LIMITS.min} to ${DEVICE_LIMITS.max}. ${capitalized(agents)} cannot change this.`}
        >
            <CountField
                label="How many devices may run at once"
                value={settings.max_devices}
                min={DEVICE_LIMITS.min}
                max={DEVICE_LIMITS.max}
                step={1}
                unit="devices"
                within={devicesWithin}
                keep={(max_devices) => void change(api, { max_devices })}
            />
        </ChangesRow>
    );
}

function IdleRow({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const { task, agents } = words.terms;
    return (
        <ChangesRow
            label="Stop when unused"
            said={`A device is stopped once none of its ${task}'s sessions did anything, and nobody started it or brought it forward, for this many minutes.`}
            changes={[
                "Fewer minutes give its memory back sooner.",
                "Testing by hand in its window does not count as use: one only tested by hand for that long is stopped under you. For a long test by hand, allow more minutes, or 0.",
                `It starts again when started, by you or by ${agents}, and boots first, which takes a while.`,
                "What was installed on it stays: stopping erases nothing.",
                `0 never stops one for this: it runs until its ${task} is put away or Swarmed quits.`,
            ]}
            after={`${capitalized(agents)} cannot change this.`}
        >
            <CountField
                label="Stop a device unused for this many minutes"
                value={settings.device_idle_minutes}
                min={0}
                max={MAX_IDLE_MINUTES}
                step={5}
                unit="minutes"
                within={minutesWithin}
                keep={(device_idle_minutes) => void change(api, { device_idle_minutes })}
            />
        </ChangesRow>
    );
}
