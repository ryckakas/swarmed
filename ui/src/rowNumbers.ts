import type { AgentEvent } from "./api/types";

// What tells a row of a conversation once the conversation is read again, as after a link to the
// Mac that was lost (`reloaded` in the store).
//
// An item's `key` (`toItems`) is the place of its event in the list the window holds, which is
// what forks, rewinds and everything else that looks into that list go by. The list also holds
// events the core publishes and never stores, and the history read again holds none of them, so
// the same event can have another place there. A row drawn by that place would be drawn anew: a
// view in it would load again and lose what was typed in it, and the reader would come back to
// another row than the one they were at. So a row has a number beside the key, counted by the
// stored events alone. Only what is to outlive a new reading goes by it, and nothing that looks
// into the list does.

/**
 * The events the core publishes and never stores (`shown_only` in its `sessions.rs`). Reading the
 * history again finds none of them, so they are no reason to.
 */
export const NEVER_STORED = new Set<AgentEvent["type"]>([
    "text_delta",
    "context_now",
    "compacting",
    "queue",
    "config_changed",
    "deleted",
    "reordered",
    "tree_changed",
    "account_usage",
    "setup",
    "publish_hook",
    "cleanup",
    "pull_read",
    "task_removed",
    "schedule_paused",
    "watch_paused",
    "action_run",
    "beside",
]);

/**
 * The number of the row each event draws, by the event's place in `events`: how many stored events
 * come before it, which is the same however the list was come by.
 *
 * The reply being written stands last (`withEvent`) and is not stored. It has the number the next
 * stored event gets, which is the whole reply: that takes over its row. Any other event that is
 * never stored draws no row, and has a number that no stored one has.
 */
export function rowNumbers(events: AgentEvent[]): number[] {
    let stored = 0;
    return events.map((event, place) => {
        if (!NEVER_STORED.has(event.type)) {
            stored += 1;
            return stored - 1;
        }
        return place === events.length - 1 ? stored : -1 - place;
    });
}
