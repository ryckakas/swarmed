import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { AgentEvent, Session, SessionEvent, SessionStatus } from "./api/types";
import { architectSaid, decidedSaid, standing } from "./deciding";
import { inboxCount } from "./inbox";
import { statusSeen } from "./snooze";
import { PLAN_TOOL, toItems } from "./transcript";
import { applySessionEvent, findSession } from "./tree";
import { wordsFor } from "./wording";

const plain = wordsFor("plain");
const swarm = wordsFor("swarm");

const request: AgentEvent = {
    type: "permission_request",
    request_id: "r1",
    tool_name: "Bash",
    input: { command: "git push" },
    description: null,
};
const put: AgentEvent = { type: "request_put", request_id: "r1", to: 9 };
const back: AgentEvent = { ...put, failed: "stopped without an answer" };
const answered: AgentEvent = { type: "permission_answered", request_id: "r1", allowed: true };

/** Session 2 of the samples once `events` happened, each with the status it leaves. */
function sessionOnce(...events: [AgentEvent, SessionStatus | null][]): Session {
    const projects = events.reduce(
        (tree, [event, status]) =>
            applySessionEvent(tree, { session_id: 2, status, event } satisfies SessionEvent),
        sampleProjects(),
    );
    const found = findSession(projects, 2);
    if (found === undefined) {
        throw new Error("the samples have a session 2");
    }
    return found;
}

describe("a session whose request an architect has", () => {
    it("waits for the user until it is put, and is at work from then on", () => {
        expect(standing(sessionOnce([request, "waiting"]))).toBe("waiting");
        const asked = sessionOnce([request, "waiting"], [put, null]);
        expect(asked).toMatchObject({ status: "waiting", waits_on: 9 });
        expect(standing(asked)).toBe("working");
        expect(statusSeen(asked, 0)).toBe("working");
    });

    it("waits for the user again once the request comes back, or it asks for something else", () => {
        const asked: [AgentEvent, SessionStatus | null][] = [
            [request, "waiting"],
            [put, null],
        ];
        expect(standing(sessionOnce(...asked, [back, null]))).toBe("waiting");
        const other = { ...request, request_id: "r2" };
        expect(standing(sessionOnce(...asked, [other, "waiting"]))).toBe("waiting");
    });

    it("waits on nobody once it goes on", () => {
        const on = sessionOnce([request, "waiting"], [put, null], [answered, "working"]);
        expect(on.waits_on).toBeNull();
    });

    it("does not count as needing the user", () => {
        const count = (...events: AgentEvent[]) => {
            const tree = events.reduce(
                (projects, event) =>
                    applySessionEvent(projects, {
                        session_id: 2,
                        status: event.type === "permission_request" ? "waiting" : null,
                        event,
                    }),
                sampleProjects(),
            );
            return inboxCount(tree, 0, []).needYou;
        };
        expect(count(request)).toBe(count() + 1);
        expect(count(request, put)).toBe(count());
        expect(count(request, put, back)).toBe(count() + 1);
    });
});

describe("a request in the conversation", () => {
    it("says who has it, and who decided it", () => {
        expect(toItems([request])[0]).toMatchObject({ architect: null });
        expect(toItems([request, put])[0]).toMatchObject({ architect: { id: 9, gaveUp: null } });
        expect(toItems([request, put, back])[0]).toMatchObject({
            architect: { id: 9, gaveUp: "stopped without an answer" },
        });
        const decided = toItems([request, put, { ...answered, by_session: 9 }]);
        expect(decided).toMatchObject([{ kind: "decided", allowed: true, by: 9 }]);
        // What the user allows shows as the tool call alone, though the architect had it.
        expect(toItems([request, put, answered])).toEqual([]);
    });

    it("is said in the prompt, by the words the window speaks", () => {
        expect(architectSaid(null, plain)).toBeNull();
        expect(architectSaid({ id: 9, gaveUp: null }, plain)).toBe(
            "Its architect, session 9, was asked and decides for you. You can answer first.",
        );
        expect(architectSaid({ id: 9, gaveUp: "stopped without an answer" }, swarm)).toBe(
            "Its architect, spawn 9, stopped without an answer, so this is yours to answer.",
        );
    });

    it("leaves a line that says what was decided", () => {
        const said = (toolName: string, allowed: boolean, by: number | null) =>
            decidedSaid({ toolName, allowed, by }, plain);
        expect(said("Bash", false, null)).toEqual({ said: "You denied Bash:", withInput: true });
        expect(said("Bash", true, 9)).toEqual({
            said: "Its architect, session 9, allowed Bash:",
            withInput: true,
        });
        expect(said(PLAN_TOOL, false, null).said).toBe("You sent the plan back for changes.");
        expect(said(PLAN_TOOL, true, 9).said).toBe("Its architect, session 9, approved the plan.");
        expect(said("AskUserQuestion", true, 9)).toEqual({
            said: "Its architect, session 9, answered the questions.",
            withInput: false,
        });
    });
});
