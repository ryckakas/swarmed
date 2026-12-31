import { api } from "../api";
import type { Settings } from "../api/types";
import { useStore } from "../store";
import { ChangesRow } from "./SettingsRow";
import { Switch } from "./Switch";

/**
 * What a Mac kept awake does as its lid is closed, as far as it is known (`keep_awake.rs`).
 * `docs/configuration.md` says the same.
 */
export const LID_CLOSED =
    "With the lid closed it goes to sleep on battery, and may go on running on its power adapter.";

/** What the switch below is called, which the phone app's own names while this one is on. */
export const AWAKE_LABEL = "Keep this Mac awake";

/**
 * The switch that keeps this Mac awake for as long as Swarmed runs (`keep_awake`). The one for the
 * phone app alone is among that app's rows (`PhoneSettings.tsx`).
 */
export function AwakeWhileRunning({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    return (
        <ChangesRow
            label={AWAKE_LABEL}
            said="Agents stop while the Mac sleeps. This keeps it from going to sleep by itself for as long as Swarmed runs, whether or not an agent works."
            changes={[
                "The Mac stays on day and night then, and uses power. Its display still goes to sleep.",
                "It stays on without its power adapter too, until the battery is empty.",
                LID_CLOSED,
                "It ends when Swarmed quits, and your energy settings stay as they are.",
            ]}
            after="Agents cannot turn it on."
        >
            <Switch
                label={AWAKE_LABEL}
                checked={settings.keep_awake}
                onChange={(keep_awake) => void change(api, { keep_awake })}
            />
        </ChangesRow>
    );
}
