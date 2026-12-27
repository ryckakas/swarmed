import { describe, expect, it } from "vitest";
import type { AgentEvent } from "./api/types";
import {
    type AnswersGoing,
    answerHeld,
    answersAfter,
    answersWaiting,
    eventsWaiting,
    goingAfterRead,
    goingStands,
    holdsRequest,
    openRequests,
    revisionPending,
    shortcutRequest,
} from "./pending";
import { SKIPPED, unanswered } from "./questions";
import { type Item, PLAN_TOOL, toItems } from "./transcript";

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

describe("openRequests", () => {
    const proposed: AgentEvent = {
        type: "config_proposed",
        request_id: "c1",
        title: "Add this rule?",
        detail: "Say why.",
    };
    const said: AgentEvent = { type: "text", text: "I will ask." };

    it("are what waits for the user, the oldest first, and nothing else of the transcript", () => {
        const items = toItems([said, push, proposed, question]);
        expect(openRequests(items).map((item) => item.requestId)).toEqual(["r1", "c1", "q1"]);
        expect(openRequests(toItems([said]))).toEqual([]);
    });

    it("lose one once it is answered, in the transcript still or not", () => {
        const allowed: AgentEvent = {
            type: "permission_answered",
            request_id: "r1",
            allowed: true,
        };
        const answered: AgentEvent = { type: "config_answered", request_id: "c1", accepted: false };
        const items = toItems([push, proposed, allowed, answered]);
        expect(items.some((item) => item.kind === "proposal")).toBe(true);
        expect(openRequests(items)).toEqual([]);
    });

    it("hold a command's questions and a site until each has its answer", () => {
        const asked = { kind: "asked", key: 1, requestId: "a1", command: "model", questions: [] };
        const site = {
            kind: "site",
            key: 2,
            requestId: "s1",
            host: "a.test",
            url: "",
            local: false,
        };
        const open = [
            { ...asked, said: null },
            { ...site, answer: null },
        ] as Item[];
        const settled = [
            { ...asked, said: "set" },
            { ...site, answer: "once" },
        ] as Item[];
        expect(openRequests([...open, ...settled])).toEqual(open);
    });
});

describe("eventsWaiting", () => {
    const said: AgentEvent = { type: "text", text: "I will ask." };
    const message: AgentEvent = { type: "user_message", text: "Go on" };
    const exited: AgentEvent = { type: "exited", code: 1, stderr: "boom" };
    const site: AgentEvent = {
        type: "site_asked",
        request_id: "s1",
        host: "docs.example.com",
        url: "https://docs.example.com",
        tab: "T1",
        local: false,
    };

    it("are those that opened a request which is still open, in their order", () => {
        const allowed: AgentEvent = {
            type: "permission_answered",
            request_id: "r1",
            allowed: true,
        };
        expect(eventsWaiting([said, push, site, said, question])).toEqual([push, site, question]);
        expect(eventsWaiting([said, push, site, allowed, question])).toEqual([site, question]);
        expect(eventsWaiting([said])).toEqual([]);
    });

    it("have the agent's end while no message was sent since, and no request it closed", () => {
        expect(eventsWaiting([push, site, exited])).toEqual([site, exited]);
        expect(eventsWaiting([exited, message, push])).toEqual([push]);
    });

    it("say which architect an open request was put to, and no longer once it is decided", () => {
        const put: AgentEvent = { type: "request_put", request_id: "r1", to: 9 };
        const back: AgentEvent = { ...put, failed: "stopped without an answer" };
        const allowed: AgentEvent = {
            type: "permission_answered",
            request_id: "r1",
            allowed: true,
        };
        expect(eventsWaiting([push, put, said, back])).toEqual([push, put, back]);
        expect(eventsWaiting([push, put, question, allowed])).toEqual([question]);
    });

    it("come to the same picked again with what follows, as a card keeps them", () => {
        const put: AgentEvent = { type: "request_put", request_id: "r1", to: 9 };
        const events = [said, push, put, site, exited, message, question, said];
        for (let at = 0; at <= events.length; at += 1) {
            const kept = eventsWaiting(events.slice(0, at));
            expect(eventsWaiting([...kept, ...events.slice(at)])).toEqual(eventsWaiting(events));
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

describe("answers half given", () => {
    const asking = unanswered([{ question: "Which?", header: "", options: [], multi: false }]);
    const held = answerHeld({}, 4, "q1", asking);

    it("stay while their question waits, whatever else is said", () => {
        expect(answersWaiting(held, 4, [question])).toBe(held);
        const said = { session_id: 4, status: null, event: push };
        expect(answersAfter(held, [question], said)).toBe(held);
    });

    it("go once their question is answered, withdrawn, or its turn is over", () => {
        const closing: AgentEvent[] = [
            { type: "permission_answered", request_id: "q1", allowed: true },
            { type: "permission_withdrawn", request_id: "q1" },
            { type: "exited", code: 0, stderr: "" },
        ];
        for (const event of closing) {
            expect(answersWaiting(held, 4, [question, event])).toEqual({});
            const said = { session_id: 4, status: null, event };
            expect(answersAfter(held, [question], said)).toEqual({});
        }
    });

    it("leave those of the session's other questions, and other sessions'", () => {
        const both = answerHeld(answerHeld(held, 4, "q0", asking), 5, "q9", asking);
        expect(answersWaiting(both, 4, [question])).toEqual({
            4: { q1: asking },
            5: { q9: asking },
        });
    });

    it("stay while the transcript is not read, as after a new link to the events", () => {
        expect(answersWaiting(held, 4, undefined)).toBe(held);
        const answered: AgentEvent = {
            type: "permission_answered",
            request_id: "q1",
            allowed: true,
        };
        expect(
            answersAfter(held, undefined, { session_id: 4, status: null, event: answered }),
        ).toBe(held);
    });
});

describe("answers on their way", () => {
    const site: AgentEvent = {
        type: "site_asked",
        request_id: "s1",
        host: "docs.example",
        url: "https://docs.example/",
        tab: "t",
        local: false,
    };
    const rule: AgentEvent = {
        type: "config_proposed",
        request_id: "c1",
        title: "Keep a rule?",
        detail: "",
    };
    const going: AnswersGoing = {
        4: {
            r1: { pressed: "allow", is: "sought" },
            s1: { pressed: "once", is: "sent" },
            c1: { pressed: true, is: "sent" },
        },
        5: { r9: { pressed: "deny", is: "sent" } },
    };

    it("stay while their request waits, whichever kind it is", () => {
        expect(goingAfterRead(going, 4, [push, site, rule])).toBe(going);
        expect(answersAfter(going, [push, site, rule], said(question))).toBe(going);
    });

    it("go with their request, read anew or heard of", () => {
        const answered: AgentEvent = { type: "site_answered", request_id: "s1", answer: "once" };
        const left = { ...going, 4: { r1: going[4]?.r1, c1: going[4]?.c1 } };
        expect(goingAfterRead(going, 4, [push, rule])).toEqual(left);
        expect(answersAfter(going, [push, site, rule], said(answered))).toEqual(left);
    });

    it("go once done where the request waits all the same, so that it can be answered", () => {
        const done = goingStands(going, 4, "r1", "done");
        expect(done[4]?.r1).toEqual({ pressed: "allow", is: "done" });
        expect(goingAfterRead(done, 4, [push, site, rule])[4]).not.toHaveProperty("r1");
        // What was read before knows no better.
        expect(answersAfter(done, [push, site, rule], said(question))).toBe(done);
        // That one was not done is said until it is answered again, or gone.
        const undone = goingStands(going, 4, "r1", "not_done");
        expect(goingAfterRead(undone, 4, [push, site, rule])).toBe(undone);
        expect([undone, done, going].map((all) => holdsRequest(all[4]?.r1))).toEqual([
            false,
            true,
            true,
        ]);
    });

    it("stay gone once they went, whatever comes of them", () => {
        expect(goingStands(going, 4, "gone", "sought")).toBe(going);
        expect(goingStands(going, 7, "r1", "done")).toBe(going);
        expect(goingStands(going, 5, "r9", null)).toEqual({ 4: going[4] });
    });

    function said(event: AgentEvent) {
        return { session_id: 4, status: null, event };
    }
});
