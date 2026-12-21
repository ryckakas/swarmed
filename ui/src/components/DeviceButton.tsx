import { useMemo } from "react";
import { api } from "../api";
import type { Task } from "../api/types";
import { deviceButtonLabel, deviceMenu, menuChoice, pickedPlatforms } from "../devices";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { PhoneIcon } from "./IconButton";

/**
 * The task's own devices (`devices.rs`), in a session's header beside its browser: a phone with
 * the same native menu as the other pickers lying unseen over it, a part for each platform the
 * settings pick a device for. Each says how its device stands, and offers to start it, or once
 * it runs to bring the simulator's window forward and to stop it. A start waits on the boot; the
 * sidebar marks it booting meanwhile, and what was refused is said as the browser's is. Nothing
 * where no device is picked, and in a chat, which has none. Marked while one runs.
 */
export function DeviceButton({ task, chat }: { task: Task; chat: boolean }) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const iosType = useStore((state) => state.settings?.ios_device_type ?? "");
    const avd = useStore((state) => state.settings?.android_avd ?? "");
    const picked = useMemo(
        () => pickedPlatforms({ ios_device_type: iosType, android_avd: avd }),
        [iosType, avd],
    );
    if (chat || picked.length === 0) {
        return null;
    }
    const label = deviceButtonLabel(task.devices, words.terms.task);
    const chosen = (value: string) => {
        const choice = menuChoice(value);
        if (choice === null) {
            return;
        }
        const asked =
            choice.action === "open"
                ? api.deviceOpen(task.id, choice.platform)
                : api.deviceStop(task.id, choice.platform);
        asked.catch(report);
    };
    return (
        <span
            className="icon-button device-button"
            title={label}
            data-running={task.devices.length > 0}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <PhoneIcon />
            </svg>
            <select aria-label={label} value="" onChange={(event) => chosen(event.target.value)}>
                <option value="">The {words.terms.task}'s own devices:</option>
                {deviceMenu(picked, task.devices).map((group) => (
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
