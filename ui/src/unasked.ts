import type { AgentInfo, Supervision } from "./api/types";

// In which supervision an agent asks nothing, and what becomes of one in a window elsewhere,
// paired with the Mac: only the Mac itself starts a session in it or puts one in it, and refuses
// that from every other device. The rule and its reasons are in the core's `from_device.rs`.

/**
 * Whether an agent asks nothing in `supervision`, as `asks_nothing` in the core has it: never
 * asking on every agent, and Auto on one that asks nothing there (`Capabilities.in_auto`), an agent
 * set up by hand among them. One that is not known counts as one of those, so that no window
 * elsewhere offers what the Mac may refuse.
 */
export function asksNothing(agent: AgentInfo | undefined, supervision: Supervision): boolean {
    const asksInAuto = agent?.capabilities.in_auto === "asks";
    return supervision === "bypass" || (supervision === "auto" && !asksInAuto);
}

/**
 * The supervision a session on an agent really gets where `wanted` was chosen or is the default: in
 * a window `elsewhere` it asks where the agent would ask nothing, and in the Mac's own it is
 * `wanted`. What is shown and what is sent both come from here, so that no start is refused for a
 * mode the window did not say. What was chosen is kept as it was, for another agent.
 */
export function supervisionTaken(
    wanted: Supervision,
    agent: AgentInfo | undefined,
    elsewhere: boolean,
): Supervision {
    return elsewhere && asksNothing(agent, wanted) ? "ask" : wanted;
}
