import { describe, expect, it } from "vitest";
import type { AgentEvent } from "./api/types";
import { revisionPending, shortcutRequest } from "./pending";
import { SKIPPED } from "./questions";
import { PLAN_TOOL, toItems } from "./transcript";

const request = (requestId: string, toolName: string, input: unknown): AgentEvent => ({
    type: "permission_request",
    request_id: requestId,
    tool_name: toolName,
    input,
    description: null,
});
const push = request("r1", "Bash", { command: "git push" });
const question = request("q1", "AskUserQuestion", {
    questions: [{ question: "Which one?", header: "", options: [{ label: "This" }] }],
});

describe("plan revision feedback", () => {
    const plan = request("p1", PLAN_TOOL, { plan: "Read, then change." });
    const revision = { requestId: "p1" };

    it("belongs only to the exact latest pending plan, never an ordinary tool or question", () => {
        expect(revisionPending([plan], revision)).toBe(true);
        expect(revisionPending([plan], undefined)).toBe(false);
        expect(revisionPending([plan], { requestId: "p0" })).toBe(false);
        expect(revisionPending([plan, push], revision)).toBe(false);
        expect(revisionPending([plan, question], revision)).toBe(false);
        expect(revisionPending([push], { requestId: "r1" })).toBe(false);
    });

    it("expires when answered, withdrawn, replaced, or its turn ends", () => {
        const closing: AgentEvent[] = [
            { type: "permission_answered", request_id: "p1", allowed: true },
            { type: "permission_answered", request_id: "p1", allowed: false },
            { type: "permission_withdrawn", request_id: "p1" },
            { type: "user_message", text: "another message" },
            { type: "turn_done", is_error: true, result: null, cost_usd: null, duration_ms: null },
            { type: "exited", code: 0, stderr: "" },
            request("p2", PLAN_TOOL, {}),
        ];
        for (const event of closing) {
            expect(revisionPending([plan, event], revision), event.type).toBe(false);
        }
    });
});

describe("shortcutRequest", () => {
    it("is the last request still open, for allowing and for denying", () => {
        const items = toItems([push, request("r2", "Bash", { command: "ls" })]);
        expect(shortcutRequest(items, true)?.requestId).toBe("r2");
        expect(shortcutRequest(items, false)).toEqual({
            requestId: "r2",
            refusal: "The user declined this action.",
        });
    });

    it("is none once the request is answered, or while there is none", () => {
        const answered: AgentEvent = {
            type: "permission_answered",
            request_id: "r1",
            allowed: true,
        };
        expect(shortcutRequest(toItems([push, answered]), true)).toBeNull();
        expect(shortcutRequest(toItems([]), false)).toBeNull();
    });

    it("never allows a question, which would answer it with nothing, and may skip it", () => {
        const items = toItems([question]);
        expect(shortcutRequest(items, true)).toBeNull();
        expect(shortcutRequest(items, false)).toEqual({ requestId: "q1", refusal: SKIPPED });
    });

    it("allows a question that cannot be shown as one, as the plain prompt does", () => {
        const items = toItems([request("q2", "AskUserQuestion", { questions: [] })]);
        expect(shortcutRequest(items, true)?.requestId).toBe("q2");
    });
});
