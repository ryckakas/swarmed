// The sample's claude.ai artifacts (#614): what the scripted agent's `artifact` and
// `artifact read` say, and the artifact in the history of bonsai-lint's "Plan the rule engine".
// Each is a call of Claude Code's Artifact tool, its result, and the `artifact` event the core
// adds after it, which the session's header offers to open. The links are made up.

import type { AgentEvent } from "./types";

/** Where the sample's own page opens once published. */
const PUBLISHED = "https://claude.ai/artifact/SampleCheckoutReport";

/** The artifact `artifact read` reads, by a link with a share key, as one is handed on. */
const READ = "https://claude.ai/artifact/SamplePricingTable?sk=made-up";

/** Where the plan in the sample's history opens. */
export const SAMPLE_PLAN = "https://claude.ai/artifact/SampleRuleEnginePlan";

/** What `artifact` or `artifact read` is asked to do. */
export type ArtifactUse = "publish" | "read";

/**
 * A call of the Artifact tool under `call`, its result and the artifact it worked with, then
 * what the agent says. `artifact` publishes the sample page, as a new artifact the first time
 * and as the same one again after, which keeps its link; `artifact read` reads another.
 * `history` is what the session said before, to tell which.
 */
export function mockArtifactTurn(
    use: ArtifactUse,
    history: readonly AgentEvent[],
    call: string,
): AgentEvent[] {
    if (use === "read") {
        return [
            artifactCall(call, { action: "read", url: READ }),
            artifactResult(call, "Read the artifact: three tiers, prices with VAT."),
            { type: "artifact", url: READ, title: "Pricing table" },
            { type: "text", text: "The pricing table has three tiers, each with VAT." },
        ];
    }
    const before = history.filter(
        (event) => event.type === "artifact" && event.url === PUBLISHED,
    ).length;
    const version = before + 1;
    const file = "/tmp/checkout-report.html";
    return [
        artifactCall(call, { file_path: file }),
        artifactResult(call, `Published ${file} at ${PUBLISHED} (Version ${version})`),
        { type: "artifact", url: PUBLISHED, title: "Checkout report" },
        {
            type: "text",
            text:
                version === 1
                    ? `I published the checkout report as an artifact: ${PUBLISHED}`
                    : `I published the checkout report again, at the same link (version ${version}).`,
        },
    ];
}

/** The plan bonsai-lint's "Plan the rule engine" published, before its answer. */
export function samplePlanPublished(): AgentEvent[] {
    const file = "/tmp/rule-engine-plan.html";
    return [
        artifactCall("plan-artifact", { file_path: file }),
        artifactResult("plan-artifact", `Published ${file} at ${SAMPLE_PLAN} (Version 1)`),
        { type: "artifact", url: SAMPLE_PLAN, title: "Rule engine plan" },
    ];
}

function artifactCall(id: string, input: Record<string, unknown>): AgentEvent {
    return { type: "tool_use", id, name: "Artifact", input };
}

function artifactResult(id: string, content: string): AgentEvent {
    return { type: "tool_result", tool_use_id: id, content, is_error: false };
}
