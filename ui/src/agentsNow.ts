import type { Api } from "./api/client";
import type { AgentInfo } from "./api/types";

// The agents as they were read last, for the whole window: what a hook draws with (`useAgents`),
// and what is asked outside of one (`agentNow`). It imports nothing but types, so that the store
// can have them read too.

let agentsRead: AgentInfo[] = [];

/** How many times the agents were asked for, and which of those times gave `agentsRead`. */
let agentsAsked = 0;
let agentsAnswered = 0;

/** The agents as they were read last, for what is drawn anew to start with. */
export function agentsNow(): AgentInfo[] {
    return agentsRead;
}

/**
 * Reads the agents, and returns the newest there are: one asked for before a change can answer
 * after one asked for since, with what was before. What is read is kept for the next one drawn
 * (`agentsNow`), whether or not what asked is still there.
 */
export async function newestAgents(api: Pick<Api, "agents">): Promise<AgentInfo[]> {
    agentsAsked += 1;
    const asked = agentsAsked;
    const read = await api.agents();
    if (asked > agentsAnswered) {
        agentsAnswered = asked;
        agentsRead = read;
    }
    return agentsRead;
}

/**
 * Agent `id` as it was read last, for what runs as something is pressed. A component asks
 * `useAgent`: nothing draws it again as this changes. `undefined` for an agent that is not set up,
 * and for any until the agents are read.
 */
export function agentNow(id: string): AgentInfo | undefined {
    return agentsRead.find((agent) => agent.id === id);
}
