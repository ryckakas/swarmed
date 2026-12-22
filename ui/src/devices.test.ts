import { describe, expect, it } from "vitest";
import type { DeviceChoices, DeviceMark, Project, Task } from "./api/types";
import {
    avdChoices,
    badgeLabel,
    choiceOptions,
    deviceButtonLabel,
    deviceMenu,
    deviceStartsUnseen,
    devicesShown,
    devicesWithin,
    marksInOrder,
    menuChoice,
    missingSaid,
    opensPane,
    pickedPlatforms,
    platformMissing,
    withDeviceStart,
    withoutDeviceStart,
} from "./devices";

const iosReady: DeviceMark = { platform: "ios", ready: true, windowed: true };
const iosBooting: DeviceMark = { platform: "ios", ready: false, windowed: true };
// The emulator started in pane display, without a window, and one started with a window.
const androidReady: DeviceMark = { platform: "android", ready: true, windowed: false };
const androidBooting: DeviceMark = { platform: "android", ready: false, windowed: false };
const windowedReady: DeviceMark = { platform: "android", ready: true, windowed: true };
const windowedBooting: DeviceMark = { platform: "android", ready: false, windowed: true };

describe("devicesWithin", () => {
    it("keeps a count typed within what the core takes, rounded", () => {
        expect(devicesWithin("3")).toBe(3);
        expect(devicesWithin("4.6")).toBe(5);
    });

    it("holds a count outside it to its nearest end, since the core refuses one outside", () => {
        expect(devicesWithin("0")).toBe(1);
        expect(devicesWithin("-2")).toBe(1);
        expect(devicesWithin("20")).toBe(8);
    });

    it("takes the default for nothing, or what is no number", () => {
        expect(devicesWithin("")).toBe(2);
        expect(devicesWithin("  ")).toBe(2);
        expect(devicesWithin("many")).toBe(2);
    });
});

describe("pickedPlatforms", () => {
    it("lists the platforms with a device picked, iOS first", () => {
        expect(pickedPlatforms({ ios_device_type: "iPhone", android_avd: "Pixel" })).toEqual([
            "ios",
            "android",
        ]);
        expect(pickedPlatforms({ ios_device_type: "", android_avd: "Pixel" })).toEqual(["android"]);
    });

    it("lists none where nothing is picked, blanks included", () => {
        expect(pickedPlatforms({ ios_device_type: " ", android_avd: "" })).toEqual([]);
    });
});

describe("marksInOrder", () => {
    it("puts the simulator before the emulator, whatever order they came in", () => {
        expect(marksInOrder([androidBooting, iosReady])).toEqual([iosReady, androidBooting]);
        expect(marksInOrder([])).toEqual([]);
    });
});

/** A tree of one repository holding these tasks, by id, with these devices running. */
const tree = (tasks: Record<number, DeviceMark[]>, archived: number[] = []): Project[] => [
    {
        id: 1,
        name: "storefront",
        tasks: Object.entries(tasks).map(
            ([id, devices]) =>
                ({ id: Number(id), devices, archived: archived.includes(Number(id)) }) as Task,
        ),
    } as Project,
];

describe("devicesShown", () => {
    it("draws what the tree shows, iOS first", () => {
        expect(devicesShown([androidReady, iosBooting])).toEqual([iosBooting, androidReady]);
        expect(devicesShown([])).toEqual([]);
    });

    it("draws a start the tree does not show yet booting, beside what it shows", () => {
        expect(devicesShown([], ["android"])).toEqual([androidBooting]);
        // In window display, the emulator starts with a window of its own; the simulator always.
        expect(devicesShown([], ["android", "ios"], true)).toEqual([iosBooting, windowedBooting]);
        expect(devicesShown([androidReady], ["ios"])).toEqual([iosBooting, androidReady]);
    });

    it("draws a device the tree shows as it shows it, never a start of it over it", () => {
        expect(devicesShown([iosReady], ["ios"])).toEqual([iosReady]);
    });
});

describe("withDeviceStart and withoutDeviceStart", () => {
    const projects = tree({ 4: [], 7: [iosReady] });

    it("notes a start of a device the tree does not show, once", () => {
        const one = withDeviceStart({}, projects, 4, "ios");
        expect(one).toEqual({ 4: ["ios"] });
        const two = withDeviceStart(one, projects, 4, "android");
        expect(two).toEqual({ 4: ["ios", "android"] });
        expect(withDeviceStart(two, projects, 4, "ios")).toBe(two);
    });

    it("notes nothing for a device the tree shows, which draws itself", () => {
        const none = {};
        expect(withDeviceStart(none, projects, 7, "ios")).toBe(none);
        expect(withDeviceStart(none, projects, 7, "android")).toEqual({ 7: ["android"] });
    });

    it("drops a start that ended, and its task with its last one", () => {
        const starting = { 4: ["ios" as const, "android" as const] };
        expect(withoutDeviceStart(starting, 4, "ios")).toEqual({ 4: ["android"] });
        expect(withoutDeviceStart({ 4: ["ios"] }, 4, "ios")).toEqual({});
        expect(withoutDeviceStart(starting, 9, "ios")).toBe(starting);
    });
});

describe("deviceStartsUnseen", () => {
    it("keeps a start the tree does not show yet, as the same object", () => {
        const starting = { 4: ["ios" as const] };
        expect(deviceStartsUnseen(starting, tree({ 4: [] }))).toBe(starting);
    });

    it("drops a start once the tree shows its device, booting or running", () => {
        const starting = { 4: ["ios" as const, "android" as const] };
        expect(deviceStartsUnseen(starting, tree({ 4: [iosBooting] }))).toEqual({
            4: ["android"],
        });
        expect(deviceStartsUnseen(starting, tree({ 4: [iosReady, androidBooting] }))).toEqual({});
    });

    it("drops a start with its task, gone or put away", () => {
        const starting = { 4: ["ios" as const], 7: ["android" as const] };
        expect(deviceStartsUnseen(starting, tree({ 7: [] }))).toEqual({ 7: ["android"] });
        expect(deviceStartsUnseen(starting, tree({ 4: [], 7: [] }, [7]))).toEqual({ 4: ["ios"] });
    });
});

describe("badgeLabel", () => {
    it("offers to bring a running simulator's window forward", () => {
        expect(badgeLabel(iosReady, "task")).toBe(
            "Its iOS Simulator runs, until it sits unused for a while or the task is put away: bring its window forward",
        );
    });

    it("says a booting simulator's window opens once it has booted", () => {
        expect(badgeLabel(iosBooting, "task")).toBe(
            "Its iOS Simulator is booting: its window opens once it has booted",
        );
    });

    it("says the emulator's window is its own, never offering to bring it forward", () => {
        for (const mark of [windowedReady, windowedBooting]) {
            const label = badgeLabel(mark, "hive");
            expect(label).toContain("its window is the emulator's own");
            expect(label).not.toContain(": bring");
        }
        expect(badgeLabel(windowedReady, "hive")).toContain("the hive is put away");
        expect(badgeLabel(windowedBooting, "hive")).toContain("is booting");
    });

    it("says an emulator started without a window is drawn in the Device pane", () => {
        for (const mark of [androidReady, androidBooting]) {
            const label = badgeLabel(mark, "hive");
            expect(label).toContain("drawn in the hive's Device pane, with no window of its own");
            expect(label).not.toContain("its window is the emulator's own");
        }
    });
});

describe("deviceMenu", () => {
    it("offers to start each platform picked whose device does not run", () => {
        expect(deviceMenu(["ios", "android"], [])).toEqual([
            {
                platform: "ios",
                label: "iOS Simulator: not running",
                options: [["open:ios", "Start the iOS Simulator"]],
            },
            {
                platform: "android",
                label: "Android emulator: not running",
                options: [["open:android", "Start the Android emulator"]],
            },
        ]);
    });

    it("offers to bring a running simulator forward and to stop it", () => {
        const [ios] = deviceMenu(["ios"], [iosReady]);
        expect(ios?.label).toBe("iOS Simulator: runs");
        expect(ios?.options).toEqual([
            ["open:ios", "Bring the iOS Simulator's window forward"],
            ["stop:ios", "Stop the iOS Simulator"],
        ]);
    });

    it("offers only to stop a simulator booting or being made, which has no window yet", () => {
        const [ios] = deviceMenu(["ios"], [iosBooting]);
        expect(ios?.label).toBe("iOS Simulator: booting");
        expect(ios?.options).toEqual([["stop:ios", "Stop the iOS Simulator"]]);
    });

    it("offers only to stop an emulator with a window, which cannot be brought forward", () => {
        const [android] = deviceMenu(["android"], [windowedBooting]);
        expect(android?.label).toBe("Android emulator: booting");
        expect(android?.options).toEqual([["stop:android", "Stop the Android emulator"]]);
    });

    it("says a start the tree does not show yet is booting, offering nothing until it is made", () => {
        expect(deviceMenu(["ios", "android"], [windowedReady], ["ios"])).toEqual([
            { platform: "ios", label: "iOS Simulator: booting", options: [] },
            {
                platform: "android",
                label: "Android emulator: runs",
                options: [["stop:android", "Stop the Android emulator"]],
            },
        ]);
        // Once the tree shows it, being made or booting, its record decides: it can be stopped.
        expect(deviceMenu(["ios"], [iosBooting], ["ios"])[0]?.options).toEqual([
            ["stop:ios", "Stop the iOS Simulator"],
        ]);
    });

    it("starts the emulator in its pane in pane display, and shows one written down there", () => {
        const [stopped] = deviceMenu(["android"], [], [], true);
        expect(stopped?.options).toEqual([
            ["open:android", "Start the Android emulator in the pane"],
        ]);
        for (const mark of [androidBooting, androidReady]) {
            expect(deviceMenu(["android"], [mark], [], true)[0]?.options).toEqual([
                ["pane:android", "Show the Android emulator in the pane"],
                ["stop:android", "Stop the Android emulator"],
            ]);
        }
        // A start the tree does not show yet still offers nothing.
        expect(deviceMenu(["android"], [], ["android"], true)[0]?.options).toEqual([]);
        // The simulator has a window of its own whatever the emulator's display.
        expect(deviceMenu(["ios"], [iosReady], [], true)[0]?.options).toEqual([
            ["open:ios", "Bring the iOS Simulator's window forward"],
            ["stop:ios", "Stop the iOS Simulator"],
        ]);
    });

    it("offers the pane by how the running emulator started, the settings only for a start", () => {
        // Started in a window, then the settings turned to the pane: it still has its window.
        expect(deviceMenu(["android"], [windowedReady], [], true)[0]?.options).toEqual([
            ["stop:android", "Stop the Android emulator"],
        ]);
        // Started in the pane, then the settings turned to a window: it is still drawn there.
        expect(deviceMenu(["android"], [androidReady], [], false)[0]?.options).toEqual([
            ["pane:android", "Show the Android emulator in the pane"],
            ["stop:android", "Stop the Android emulator"],
        ]);
        expect(deviceMenu(["android"], [], [], false)[0]?.options).toEqual([
            ["open:android", "Start the Android emulator"],
        ]);
    });

    it("leaves out a platform not picked, even with its device still running", () => {
        expect(deviceMenu(["android"], [iosReady]).map((group) => group.platform)).toEqual([
            "android",
        ]);
    });
});

describe("menuChoice", () => {
    it("reads what a choice asks for, and nothing of the menu's title", () => {
        expect(menuChoice("open:ios")).toEqual({ action: "open", platform: "ios" });
        expect(menuChoice("stop:android")).toEqual({ action: "stop", platform: "android" });
        expect(menuChoice("")).toBeNull();
        expect(menuChoice("open:windows")).toBeNull();
        expect(menuChoice("erase:ios")).toBeNull();
        expect(menuChoice("pane:android")).toEqual({ action: "pane", platform: "android" });
        expect(menuChoice("pane:ios")).toBeNull();
    });
});

describe("opensPane", () => {
    it("opens the pane to show the emulator there, whatever the settings say", () => {
        for (const inPane of [true, false]) {
            expect(opensPane({ action: "pane", platform: "android" }, inPane)).toBe(true);
        }
    });

    it("opens the pane for a start only while the settings draw the emulator there", () => {
        expect(opensPane({ action: "open", platform: "android" }, true)).toBe(true);
        expect(opensPane({ action: "open", platform: "android" }, false)).toBe(false);
    });

    it("opens nothing for a stop, the simulator or the menu's title", () => {
        expect(opensPane({ action: "stop", platform: "android" }, true)).toBe(false);
        expect(opensPane({ action: "open", platform: "ios" }, true)).toBe(false);
        expect(opensPane(null, true)).toBe(false);
    });
});

describe("deviceButtonLabel", () => {
    it("says what it offers, then which devices run, the simulator first", () => {
        expect(deviceButtonLabel([], "task")).toBe(
            "The task's own devices: start one, bring it forward or stop it",
        );
        expect(deviceButtonLabel([androidBooting, iosReady], "task")).toBe(
            "The task's own devices: start one, bring it forward or stop it. Now the iOS Simulator runs and the Android emulator is booting",
        );
    });
});

describe("choiceOptions", () => {
    const listed = [
        { id: "com.apple.iPhone-17-Pro", name: "iPhone 17 Pro" },
        { id: "com.apple.iPhone-Air", name: "iPhone Air" },
    ];

    it("puts none first, then what is listed, in its order", () => {
        expect(choiceOptions(listed, "com.apple.iPhone-Air", "None")).toEqual([
            ["", "None"],
            ["com.apple.iPhone-17-Pro", "iPhone 17 Pro"],
            ["com.apple.iPhone-Air", "iPhone Air"],
        ]);
    });

    it("keeps one picked that is not listed, by its id", () => {
        expect(choiceOptions([], "com.apple.iOS-26-0", "The newest")).toEqual([
            ["", "The newest"],
            ["com.apple.iOS-26-0", "com.apple.iOS-26-0"],
        ]);
    });
});

describe("avdChoices", () => {
    it("names each virtual device with spaces, keeping its name as the emulator lists it", () => {
        expect(avdChoices(["Pixel_9_API_36"])).toEqual([
            { id: "Pixel_9_API_36", name: "Pixel 9 API 36" },
        ]);
    });
});

describe("missingSaid and platformMissing", () => {
    const choices: DeviceChoices = {
        ios: null,
        android: { avds: [], sdk: "/sdk" },
        ios_missing: "Xcode was not found: the iOS Simulator comes with it",
        android_missing: null,
    };

    it("says the core's reason as a sentence", () => {
        expect(missingSaid("xcode was not found")).toBe("Xcode was not found.");
        expect(missingSaid("Done already.")).toBe("Done already.");
    });

    it("says why a platform offers nothing, and nothing for one that offers some", () => {
        expect(platformMissing("ios", choices, null)).toBe(
            "Xcode was not found: the iOS Simulator comes with it.",
        );
        expect(platformMissing("android", choices, null)).toBeNull();
    });

    it("says nothing while the choices are read", () => {
        expect(platformMissing("ios", null, null)).toBeNull();
    });

    it("says the choices could not be listed, for both, when asking failed", () => {
        for (const platform of ["ios", "android"] as const) {
            expect(platformMissing(platform, null, "Error: refused")).toBe(
                "The devices could not be listed: Error: refused.",
            );
        }
    });
});
