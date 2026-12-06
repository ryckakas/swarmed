import type { AgentEvent } from "./types";

// Task notifications in the sample's messages, drawn as cards (`taskNotices.ts`). Every id,
// path, title, result and figure is made up, never copied from a real conversation. One comes
// pasted, in a numbered paste wrapper, in a message typed on claude.ai; the other is typed bare
// with words around it, reports the same task again, has a tag not known to the card and usage
// in lines; and a third, never closed, stays the text it was.

const PASTED = `This came in on my phone while I was away:
<pasted_text_1>
<task-notification>
<task-id>sample-spec-check</task-id>
<tool-use-id>toolu_sample_01</tool-use-id>
<output-file>/tmp/swarmed-sample/tasks/sample-spec-check.output</output-file>
<status>completed</status>
<summary>Agent "Check the export against the spec" finished</summary>
<note>A task resumed later can report again under the same task id.</note>
<result>The report was delivered in a separate message. This notification holds its status only.</result>
<usage>
<subagent_tokens>18400</subagent_tokens>
<tool_uses>12</tool_uses>
<duration_ms>95000</duration_ms>
</usage>
</task-notification>
</pasted_text_1>
Is there anything left to do for it?`;

const BARE = `And then this one, for the same check:
<task-notification>
<task-id>sample-spec-check</task-id>
<status>failed</status>
<summary>Agent "Check the export against the spec" stopped with an error</summary>
<worktree>invoice-export</worktree>
<usage>total_tokens: 2100
tool_uses: 1
duration_ms: 4000</usage>
</task-notification>
Run it again? This last one got cut off when I copied it:
<task-notification>
<status>completed`;

const turnDone: AgentEvent = {
    type: "turn_done",
    is_error: false,
    result: null,
    cost_usd: 0.01,
    duration_ms: 2400,
};

/** A conversation's next messages, with a task notification pasted, then two typed bare. */
export function sampleNotices(): AgentEvent[] {
    return [
        { type: "user_message", text: PASTED, remote: true },
        {
            type: "text",
            text: "Nothing is left for it: it finished, and its report came in a message of its own, which I read when it arrived.",
        },
        turnDone,
        { type: "user_message", text: BARE },
        {
            type: "text",
            text: "That one stopped with an error after one call, so I'll run the check again once the fix is in.",
        },
        turnDone,
    ];
}
