import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerGone, AnswerLost, NotSent, type RemoteLink } from "../api/client";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { Covered, Touch } from "./touch";
import { useAnswer } from "./useAnswer";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

/** What the request drawn last answers with. */
let answers: ReturnType<typeof useAnswer<"allow" | "deny">>;

function Asked() {
    answers = useAnswer<"allow" | "deny">(3, "r1");
    return null;
}

/** Draws the request once more, for a finger or not, and with something over it or not. */
function drawn(touch: boolean, covered = false) {
    const under = createElement(Covered, { value: covered }, createElement(Asked));
    drawnAgain(createElement(Touch, { value: touch }, under));
}

const report = vi.fn();
// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
let sought = () => undefined as undefined;

/** Allows the request, whose answer is lost and then fails with `error` once `meanwhile` ran. */
async function allowed(error: unknown, meanwhile: () => void = () => undefined) {
    let fail: (error: unknown) => void = () => undefined;
    const call = new Promise<void>((_, failed) => {
        fail = failed;
    });
    vi.spyOn(api, "sessionAllow").mockReturnValueOnce(call);
    answers.answer("allow", { kind: "allow" });
    sought();
    meanwhile();
    fail(error);
    // Whatever comes of it is done by the next turn, told or not.
    await new Promise((turn) => setTimeout(turn));
}

describe("what came of an answer that was lost", () => {
    beforeEach(() => {
        report.mockClear();
        Object.assign(initial, { report });
        useStore.setState({
            answersGoing: {},
            lostAnswers: {},
            events: { 3: [] },
            askLatest: async () => undefined,
        } as unknown as Partial<ReturnType<typeof useStore.getState>>);
        const whenSought: RemoteLink["whenSought"] = (_call, told) => {
            sought = () => void told();
        };
        api.remote = { whenSought } as RemoteLink;
    });
    afterEach(() => {
        forgotten();
        Object.assign(initial, before);
        delete api.remote;
        vi.restoreAllMocks();
    });

    it.each([new NotSent(), new AnswerLost(), new AnswerGone()])(
        "is said by the request alone where a finger has it in sight, %#",
        async (error) => {
            drawn(true);
            await allowed(error);
            expect(report).not.toHaveBeenCalled();
        },
    );

    it.each([new NotSent(), new AnswerLost(), new AnswerGone()])(
        "is said over the screens once the request is out of sight, %#",
        async (error) => {
            drawn(true);
            await allowed(error, () => drawn(true, true));
            expect(report).toHaveBeenLastCalledWith(error);
            useStore.setState({ answersGoing: {} });
            drawn(true);
            await allowed(error, forgotten);
            expect(report).toHaveBeenCalledTimes(2);
        },
    );

    it("is said over the screens where it is a refusal, which the request does not say", async () => {
        drawn(true);
        await allowed("no such request");
        expect(report).toHaveBeenLastCalledWith("no such request");
    });

    it("is said as ever in a full window", async () => {
        drawn(false);
        const error = new NotSent();
        await allowed(error);
        expect(report).toHaveBeenLastCalledWith(error);
    });

    it("takes the first of two presses before it is drawn again, and none once that is refused", async () => {
        drawn(true);
        let refuse: (error: unknown) => void = () => undefined;
        const allow = vi.spyOn(api, "sessionAllow").mockImplementation(
            () =>
                new Promise((_, failed) => {
                    refuse = failed;
                }),
        );
        const deny = vi.spyOn(api, "sessionDeny").mockResolvedValue();
        const { answer } = answers;
        answer("allow", { kind: "allow" });
        answer("deny", { kind: "deny", refusal: "No." });
        drawn(true);
        expect(answers.sent).toBe("allow");
        refuse("no such request");
        await new Promise((turn) => setTimeout(turn));
        drawn(true);
        expect(answers.sent).toBeNull();
        expect(report).toHaveBeenCalledExactlyOnceWith("no such request");
        expect(allow).toHaveBeenCalledOnce();
        expect(deny).not.toHaveBeenCalled();
    });

    it("comes back too where the first press was made where else the request is drawn", () => {
        drawn(true);
        const allow = vi.spyOn(api, "sessionAllow").mockResolvedValue();
        const { answer } = answers;
        useStore.setState({ answersGoing: { 3: { r1: { pressed: "allow", is: "sent" } } } });
        answer("allow", { kind: "allow" });
        expect(allow).not.toHaveBeenCalled();
        // That one was refused.
        useStore.setState({ answersGoing: {} });
        drawn(true);
        expect(answers.sent).toBeNull();
    });

    it("lets the request be answered again once it is known not to be done", async () => {
        drawn(true);
        await allowed(new NotSent());
        drawn(true);
        expect([answers.sent, answers.sought]).toEqual([null, false]);
        await allowed(new NotSent());
        expect(api.sessionAllow).toHaveBeenCalledTimes(2);
    });
});
