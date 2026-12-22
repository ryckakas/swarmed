import { useMemo } from "react";
import { api } from "../api";
import type { Task } from "../api/types";
import {
    deviceButtonLabel,
    deviceMenu,
    devicesShown,
    menuChoice,
    opensPane,
    pickedPlatforms,
} from "../devices";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { PhoneIcon } from "./IconButton";
import { macOnly } from "./OnTheMac";

/**
 * The task's own devices (`devices.rs`), in a session's header beside its browser: a phone with
 * the same native menu as the other pickers lying unseen over it, a part for each platform the
 * settings pick a device for. Each says how its device stands, and offers to start it, or once
 * it is written down to stop it, and once the simulator has booted to bring its window forward
 * (`deviceMenu`). A start waits on the boot, and is drawn booting from the press, here and in the
 * sidebar, until a tree read shows it written down (`devicesStarting`); what was refused is said
 * as the browser's is, but for a start stopped from here while it was made. In pane display
 * (`android_display`), the emulator starts drawn in the task's Device pane, and a start opens the
 * pane too; one that runs can be shown there if it started without a window, whatever the
 * settings say now. Nothing where no device is picked, and in a chat, which has none. Marked
 * while one runs, boots or is made.
 */
export function DeviceButton({ task, chat }: { task: Task; chat: boolean }) {
    const words = useWords();
    const openDevice = useStore((state) => state.openDevice);
    const stopDevice = useStore((state) => state.stopDevice);
    const starting = useStore((state) => state.devicesStarting[task.id]);
    const iosType = useStore((state) => state.settings?.ios_device_type ?? "");
    const avd = useStore((state) => state.settings?.android_avd ?? "");
    const inPane = useStore((state) => (state.settings?.android_display ?? "pane") === "pane");
    const toggleDevicePane = useStore((state) => state.toggleDevicePane);
    const picked = useMemo(
        () => pickedPlatforms({ ios_device_type: iosType, android_avd: avd }),
        [iosType, avd],
    );
    if (chat || picked.length === 0) {
        return null;
    }
    const shown = devicesShown(task.devices, starting);
    const label = deviceButtonLabel(shown, words.terms.task);
    const chosen = (value: string) => {
        const choice = menuChoice(value);
        if (opensPane(choice, inPane)) {
            toggleDevicePane(task.id, true);
        }
        if (choice?.action === "open") {
            void openDevice(api, task.id, choice.platform);
        } else if (choice?.action === "stop") {
            void stopDevice(api, task.id, choice.platform);
        }
    };
    return (
        <span className="icon-button device-button" title={label} data-running={shown.length > 0}>
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <PhoneIcon />
            </svg>
            <select
                aria-label={label}
                value=""
                onChange={(event) => chosen(event.target.value)}
                {...macOnly("device_open")}
            >
                <option value="">The {words.terms.task}'s own devices:</option>
                {deviceMenu(picked, task.devices, starting, inPane).map((group) => (
                    <optgroup key={group.platform} label={group.label}>
                        {group.options.map(([value, said]) => (
                            <option key={value} value={value}>
                                {said}
                            </option>
                        ))}
                    </optgroup>
                ))}
            </select>
        </span>
    );
}
