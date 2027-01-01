import { describe, expect, it } from "vitest";
import { plainAgent } from "./api/mockAgents";
import type { AgentInfo, Supervision } from "./api/types";
import { asksNothing, supervisionTaken } from "./unasked";

const ALL: Supervision[] = ["ask", "auto", "plan", "bypass"];
const agents = (...ids: string[]) => ids.map((id) => plainAgent(id, id, [], null));
const ASKING = agents("claude", "codex", "cursor");
/**
 * Those that ask nothing in Auto, one set up by hand, of which nothing is known, and one that is
 * not there: the strict side, so that nothing is offered elsewhere that the Mac refuses.
 */
const UNASKED = [...agents("opencode", "antigravity", "grok", "goose"), undefined];

describe("in which supervision an agent asks nothing", () => {
    it("is never asking alone for one that asks in Auto", () => {
        for (const agent of ASKING) {
            expect(ALL.filter((one) => asksNothing(agent, one))).toEqual(["bypass"]);
        }
    });

    it("is Auto too for any other", () => {
        for (const agent of UNASKED) {
            expect(ALL.filter((one) => asksNothing(agent, one))).toEqual(["auto", "bypass"]);
        }
    });
});

describe("what a session really gets", () => {
    it("is asking elsewhere where its agent would ask nothing, and else what was wanted", () => {
        const taken = (agent: AgentInfo | undefined) =>
            ALL.map((one) => supervisionTaken(one, agent, true));
        for (const agent of ASKING) {
            expect(taken(agent)).toEqual(["ask", "auto", "plan", "ask"]);
        }
        for (const agent of UNASKED) {
            expect(taken(agent)).toEqual(["ask", "ask", "plan", "ask"]);
        }
    });

    it("is always what was wanted in the Mac's own window", () => {
        for (const agent of [...ASKING, ...UNASKED]) {
            expect(ALL.map((one) => supervisionTaken(one, agent, false))).toEqual(ALL);
        }
    });
});
