import { api } from "../api";
import type { Settings } from "../api/types";
import { type Awake, awakeAs, awakeOf } from "../awake";
import { useStore } from "../store";
import { Segmented } from "./Segmented";
import { Row } from "./SettingsRow";

/**
 * What a Mac kept awake does as its lid is closed, as far as it is known (`keep_awake.rs`).
 * `docs/configuration.md` says the same.
 */
export const LID_CLOSED =
    "With the lid closed it goes to sleep on battery, and may go on running on its power adapter.";

/** What the choice below is called, which the phone app's own names while it is not off. */
export const AWAKE_LABEL = "Keep this Mac awake";

const CHOICES: [value: Awake, label: string][] = [
    ["off", "Off"],
    ["working", "While there is work"],
    ["running", "While Swarmed runs"],
];

/**
 * When this Mac is kept awake for its agents (`keep_awake`, `keep_awake_while_working`). What
 * counts as work is in `docs/configuration.md`, too long for a row. What is for the phone app alone
 * is among that app's rows (`PhoneSettings.tsx`).
 */
export function AwakeChoice({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    return (
        <Row
            label={AWAKE_LABEL}
            hint={`On battery too. While there is work includes the hour after it ends. ${LID_CLOSED}`}
        >
            <Segmented
                label={AWAKE_LABEL}
                value={awakeOf(settings)}
                onChange={(awake) => void change(api, awakeAs(awake))}
                options={CHOICES}
            />
        </Row>
    );
}
