import type { Settings } from "./api/types";

/**
 * When this Mac is kept awake, as Settings offers it: never, while something works and for an hour
 * after, or for as long as Swarmed runs.
 */
export type Awake = "off" | "working" | "running";

/** The two settings that hold the choice. */
type Kept = Pick<Settings, "keep_awake" | "keep_awake_while_working">;

/** What is chosen. With both on, as only the file can have it, the one that holds longer counts. */
export function awakeOf({ keep_awake, keep_awake_while_working }: Kept): Awake {
    if (keep_awake) {
        return "running";
    }
    return keep_awake_while_working ? "working" : "off";
}

/** The settings that `awake` is kept as: one of them on at most. */
export function awakeAs(awake: string): Kept {
    return {
        keep_awake: awake === "running",
        keep_awake_while_working: awake === "working",
    };
}
