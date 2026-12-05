import { describe, expect, it } from "vitest";
import type { AgentEvent } from "./api/types";
import { artifactName, artifactsOf } from "./artifacts";

// Made up, in the shapes claude.ai gives.
const PRICING = "https://claude.ai/artifact/SamplePricingTable";
const PRICING_SHARED = `${PRICING}?sk=made-up`;
const PLAN = "https://claude.ai/artifact/SampleRuleEnginePlan";

function used(url: string, title: string | null = null): AgentEvent {
    return { type: "artifact", url, title };
}

/** A call of the Artifact tool and its result, which say nothing of the link themselves. */
const CALL: AgentEvent[] = [
    { type: "tool_use", id: "t1", name: "Artifact", input: { file_path: "/tmp/pricing.html" } },
    { type: "tool_result", tool_use_id: "t1", content: `Published at ${PRICING}`, is_error: false },
];

describe("artifactsOf", () => {
    it("offers nothing for a session that used no artifact", () => {
        expect(artifactsOf([])).toEqual([]);
        expect(artifactsOf([...CALL, { type: "text", text: `See ${PRICING}` }])).toEqual([]);
    });

    it("offers one the session published, under its title", () => {
        expect(artifactsOf([...CALL, used(PRICING, "Pricing table")])).toEqual([
            { url: PRICING, title: "Pricing table" },
        ]);
    });

    it("offers an artifact used again once, under its newest title", () => {
        const events = [used(PRICING, "Pricing"), used(PRICING, null), used(PRICING, "Prices")];
        expect(artifactsOf(events)).toEqual([{ url: PRICING, title: "Prices" }]);
    });

    it("keeps the share key a read was given over a publish's link without it", () => {
        const events = [used(PRICING_SHARED, "Pricing table"), used(PRICING, "Pricing table")];
        expect(artifactsOf(events)).toEqual([{ url: PRICING_SHARED, title: "Pricing table" }]);
        expect(artifactsOf([used(PRICING), used(PRICING_SHARED)])).toEqual([
            { url: PRICING_SHARED, title: null },
        ]);
    });

    it("offers two artifacts the latest used first, however often each was used", () => {
        const events = [used(PRICING, "Pricing"), used(PLAN, "Plan")];
        expect(artifactsOf(events).map(artifactName)).toEqual(["Plan", "Pricing"]);
        expect(artifactsOf([...events, used(PRICING)]).map(artifactName)).toEqual([
            "Pricing",
            "Plan",
        ]);
    });

    it("counts a sub-agent's artifact as the session's", () => {
        const sub: AgentEvent = { type: "sub", parent: "t9", event: used(PLAN, "Plan") };
        expect(artifactsOf([used(PRICING), sub])).toEqual([
            { url: PLAN, title: "Plan" },
            { url: PRICING, title: null },
        ]);
    });
});

describe("artifactName", () => {
    it("names an artifact by its title, or where it opens without one", () => {
        expect(artifactName({ url: PLAN, title: "Plan" })).toBe("Plan");
        expect(artifactName({ url: PLAN, title: null })).toBe(PLAN);
    });
});
