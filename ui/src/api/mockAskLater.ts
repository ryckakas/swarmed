import type { Streamed } from "./mockStream";
import type { AgentEvent } from "./types";

// An agent that asks by itself, some seconds after its turn ended (`ask later`), as one does
// whose command in the background ended: for watching a request come in where one looks, and a
// second one beside it before the first is answered, as two sub-agents at work together ask.

/** What it asks for, one after the other. */
const COMMANDS = ["pnpm test src/auth --run", "git push --force-with-lease origin HEAD"];

/** How many steps after its turn ended it asks, and how many later again: five and three seconds. */
const ASKS_AFTER = 14;
const ASKS_AGAIN_AFTER = 9;

const SAID = "In about five seconds I ask by myself, and a moment later once more.";

/** The calls it asks permission for, named after `turn`. */
export function askLaterCalls(turn: string): string[] {
    return COMMANDS.map((_, at) => `${turn}-${at}`);
}

/** The turn that ends with `done`, and the requests that come after it. */
export function mockAskLater(turn: string, done: AgentEvent): Streamed[] {
    const asked = askLaterCalls(turn).flatMap((call, index): Streamed[] => {
        const at = 2 + ASKS_AFTER + index * ASKS_AGAIN_AFTER;
        const input = { command: COMMANDS[index] };
        const request: AgentEvent = {
            type: "permission_request",
            request_id: `request-${call}`,
            tool_name: "Bash",
            input,
            description: null,
        };
        return [
            {
                at,
                event: { type: "tool_use", id: call, name: "Bash", input },
                kept: true,
                status: null,
            },
            { at: at + 1, event: request, kept: true, status: "waiting" },
        ];
    });
    return [
        { at: 1, event: { type: "text", text: SAID }, kept: true },
        { at: 2, event: done, kept: true, status: "idle" },
        ...asked,
    ];
}
