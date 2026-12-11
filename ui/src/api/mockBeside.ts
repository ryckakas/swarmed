// A session shown beside its starter in the sample (`beside` on `spawn_session`): `beside`,
// sent to a sample session, has its agent start a reviewer of its work with `beside` set
// (`MockAgent.startBeside`). As the core does, the window hears that the tree changed and then
// a `beside` event on the caller's id, never stored, and puts the new session in a pane after
// the caller's: only if the caller is on screen and there is room, and without taking the focus.

import type { AgentEvent } from "./types";

/** What a session started beside its starter is asked to do. */
export const BESIDE_ASKED =
    "Review the change in this worktree and tell me what you would do differently.";

/** What a session started beside its starter is called. */
export const BESIDE_TITLE = "Review the change";

/** What it answers, once it has read the change. */
export const BESIDE_REVIEW =
    "I read the change. It does what it says; I would add a test for the case it fixes before it goes in.";

/**
 * What a session started beside session `parent` holds as it starts: its first message, with
 * what the core adds to the prompt.
 */
export function besideAsked(parent: number): AgentEvent[] {
    const prompt = `${BESIDE_ASKED}

(You were started by session ${parent}, another agent session of the same user, working in this same worktree. When you are done, report what you did and found to it with the \`send_message\` tool, to session ${parent}.)`;
    return [{ type: "user_message", text: prompt, from_session: parent }];
}
