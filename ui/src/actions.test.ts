import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
    answerRequest,
    confirmClose,
    confirmPutAway,
    pressAction,
    pressBringBack,
    pressCompact,
    pressPutAway,
    type RequestAnswer,
    sendOrQueue,
} from "./actions";
import { api } from "./api";
import { AnswerGone, AnswerLost, LINK_UP, LinkError, NotSent, type RemoteLink } from "./api/client";
import { sampleProjects } from "./api/mock";
import type { Action, AgentEvent } from "./api/types";
import { scrollKey } from "./scrollSpot";
import { filesWith, NOTHING_ATTACHED } from "./sending";
import { useStore } from "./store";
import { PLAN_TOOL } from "./transcript";

const plan: AgentEvent = {
    type: "permission_request",
    request_id: "p1",
    tool_name: PLAN_TOOL,
    input: { plan: "Read, then change." },
    description: null,
};

beforeEach(() => {
    useStore.setState({ projects: sampleProjects(), events: { 3: [] }, planRevisions: {} });
    useStore.getState().apply({ session_id: 3, event: plan, status: "waiting" });
    vi.spyOn(api, "sessionMessageNow").mockResolvedValue();
    vi.spyOn(api, "sessionEnqueue").mockResolvedValue([]);
    vi.spyOn(api, "sessionSend").mockResolvedValue();
    vi.spyOn(api, "projectGithubRead").mockResolvedValue([]);
});
afterEach(() => vi.restoreAllMocks());

describe("sending plan feedback", () => {
    it("delivers the composer's feedback and references once through send-now", async () => {
        useStore.getState().proposePlanChanges(3, "p1");
        const revision = useStore.getState().planRevisions[3];
        const attached = { files: ["/a.png"], sessions: [4], github: [142], elements: [2] };
        await sendOrQueue(3, "change this", attached, { revision });
        expect(api.sessionMessageNow).toHaveBeenCalledExactlyOnceWith(
            3,
            "change this",
            attached.files,
            attached.sessions,
            attached.github,
            attached.elements,
        );
        expect(api.sessionEnqueue).not.toHaveBeenCalled();
        expect(api.sessionSend).not.toHaveBeenCalled();
        expect(useStore.getState().planRevisions[3]).toBeUndefined();
        // The intent has been claimed, even before the core publishes the turn's end.
        await sendOrQueue(3, "another thought", NOTHING_ATTACHED, { revision });
        expect(api.sessionMessageNow).toHaveBeenCalledTimes(1);
        expect(api.sessionEnqueue).toHaveBeenCalledTimes(1);
    });

    it("keeps ordinary messages queued even while revision intent is set", async () => {
        useStore.getState().proposePlanChanges(3, "p1");
        await sendOrQueue(3, "from an action");
        expect(api.sessionEnqueue).toHaveBeenCalledTimes(1);
        expect(api.sessionMessageNow).not.toHaveBeenCalled();
        expect(useStore.getState().planRevisions[3]?.requestId).toBe("p1");
    });

    it("checks the latest request after async preparation, queuing behind an unrelated tool", async () => {
        useStore.getState().proposePlanChanges(3, "p1");
        const revision = useStore.getState().planRevisions[3];
        let finish = () => {};
        const prepared = new Promise<void>((resolve) => {
            finish = resolve;
        });
        vi.mocked(api.projectGithubRead).mockImplementation(async () => {
            await prepared;
            return [];
        });
        const sending = sendOrQueue(
            3,
            "feedback",
            { ...NOTHING_ATTACHED, github: [142] },
            { revision },
        );
        useStore.getState().apply({
            session_id: 3,
            status: "waiting",
            event: {
                ...plan,
                request_id: "tool1",
                tool_name: "Bash",
                input: { command: "ls" },
            },
        });
        finish();
        await sending;
        expect(api.sessionMessageNow).not.toHaveBeenCalled();
        expect(api.sessionEnqueue).toHaveBeenCalledTimes(1);
    });

    it("respects cancellation and a plan answered while images were being prepared", async () => {
        useStore.getState().proposePlanChanges(3, "p1");
        const revision = useStore.getState().planRevisions[3];
        useStore.getState().setPlanRevision(3, null);
        // Choosing again cannot authorize a submission captured before cancellation.
        useStore.getState().proposePlanChanges(3, "p1");
        await sendOrQueue(3, "old submission", NOTHING_ATTACHED, { revision });
        expect(api.sessionMessageNow).not.toHaveBeenCalled();
        const next = useStore.getState().planRevisions[3];
        let finish = () => {};
        const prepared = new Promise<void>((resolve) => {
            finish = resolve;
        });
        vi.spyOn(api, "sessionImagesKeep").mockImplementation(async () => {
            await prepared;
            return ["/kept.png"];
        });
        const sending = filesWith(api, 3, {
            files: [],
            images: [{ key: 1, format: "png", data: "iVBORw0KGgo=" }],
        }).then((files) =>
            sendOrQueue(3, "too late", { ...NOTHING_ATTACHED, files }, { revision: next }),
        );
        useStore.getState().apply({
            session_id: 3,
            status: "working",
            event: {
                type: "permission_answered",
                request_id: "p1",
                allowed: true,
            },
        });
        finish();
        await sending;
        expect(api.sessionMessageNow).not.toHaveBeenCalled();
        expect(api.sessionEnqueue).toHaveBeenCalledTimes(2);
    });

    it("restores a failed send's revision intent only while that plan still waits", async () => {
        useStore.getState().proposePlanChanges(3, "p1");
        const revision = useStore.getState().planRevisions[3];
        vi.mocked(api.sessionMessageNow).mockRejectedValueOnce(new Error("offline"));
        await expect(sendOrQueue(3, "try this", NOTHING_ATTACHED, { revision })).rejects.toThrow(
            "offline",
        );
        expect(useStore.getState().planRevisions[3]).toBe(revision);
        await sendOrQueue(3, "try this", NOTHING_ATTACHED, { revision });
        expect(useStore.getState().planRevisions[3]).toBeUndefined();
    });

    it("does not restore failed feedback intent after the plan was answered", async () => {
        useStore.getState().proposePlanChanges(3, "p1");
        const revision = useStore.getState().planRevisions[3];
        vi.mocked(api.sessionMessageNow).mockImplementationOnce(async () => {
            useStore.getState().apply({
                session_id: 3,
                status: "working",
                event: {
                    type: "permission_answered",
                    request_id: "p1",
                    allowed: true,
                },
            });
            throw new Error("handover failed");
        });
        await expect(sendOrQueue(3, "feedback", NOTHING_ATTACHED, { revision })).rejects.toThrow(
            "handover failed",
        );
        expect(useStore.getState().planRevisions[3]).toBeUndefined();
    });
});

describe("pressing an action", () => {
    const action = (change: Partial<Action>): Action => ({
        name: "Review",
        icon: "",
        prompt: "",
        command: "",
        background: false,
        of_project: false,
        ...change,
    });
    /** Lets what pressing started go as far as it goes by itself. */
    const settled = () => new Promise((done) => setTimeout(done, 0));

    it("sends a prompt, which waits its turn behind the request open", async () => {
        pressAction(3, action({ prompt: "Review the diff" }));
        await settled();
        expect(vi.mocked(api.sessionEnqueue).mock.calls[0]?.slice(0, 2)).toEqual([
            3,
            "Review the diff",
        ]);
        expect(api.sessionSend).not.toHaveBeenCalled();
    });

    it("says a prompt that could not be handed over", async () => {
        useStore.setState({ problem: null });
        vi.mocked(api.sessionEnqueue).mockRejectedValueOnce(new Error("offline"));
        pressAction(3, action({ prompt: "Review the diff" }));
        await settled();
        expect(useStore.getState().problem).toBe("Error: offline");
    });

    it("types a command into the session's terminal", () => {
        const typed = vi.spyOn(useStore.getState(), "runInTerminal").mockImplementation(() => {});
        pressAction(3, action({ command: "make test" }));
        expect(typed).toHaveBeenCalledExactlyOnceWith(3, "make test");
    });

    it("starts a background command out of sight", () => {
        const started = vi.spyOn(useStore.getState(), "startAction").mockResolvedValue();
        const typed = vi.spyOn(useStore.getState(), "runInTerminal").mockImplementation(() => {});
        const watch = action({ command: "make watch", background: true });
        pressAction(3, watch);
        expect(started).toHaveBeenCalledExactlyOnceWith(api, 3, watch);
        expect(typed).not.toHaveBeenCalled();
    });
});

describe("compacting now", () => {
    const kept = () => useStore.getState().compactKeeps[8];
    const soon = () => new Promise((done) => setTimeout(done, 0));

    beforeEach(() => useStore.setState({ compactKeeps: { 8: "the plan" }, problem: null }));

    it("sends what to keep, which leaves its field", async () => {
        pressCompact(8, "the plan");
        expect(kept()).toBeUndefined();
        await soon();
        const sent = [
            ...vi.mocked(api.sessionSend).mock.calls,
            ...vi.mocked(api.sessionEnqueue).mock.calls,
        ];
        expect(sent.map(([id, text]) => [id, text])).toEqual([[8, "/compact the plan"]]);
        expect(kept()).toBeUndefined();
    });

    it.each([
        ["did not get it", new NotSent()],
        ["did not say whether it got it", new AnswerLost()],
        ["got it and does not know what came of it", new AnswerGone()],
    ])("has what was typed back where the Mac %s, which is said", async (_, error) => {
        vi.mocked(api.sessionSend).mockRejectedValue(error);
        vi.mocked(api.sessionEnqueue).mockRejectedValue(error);
        pressCompact(8, "the plan");
        await soon();
        expect(kept()).toBe("the plan");
        expect(useStore.getState().problem).toBe(String(error));
        // Not over what was typed since, nor for a session that is gone.
        pressCompact(8, "the plan");
        useStore.getState().editCompactKeep(8, "the names");
        await soon();
        expect(kept()).toBe("the names");
        useStore.setState({ projects: [], compactKeeps: {} });
        pressCompact(8, "the plan");
        await soon();
        expect(kept()).toBeUndefined();
    });
});

describe("putting a task away, bringing it back and closing a session", () => {
    /** The sample's task `name`, as its button hands it over. */
    const place = (name: string) => {
        for (const { name: project, tasks } of useStore.getState().projects) {
            const task = tasks.find((one) => one.name === name);
            if (task) {
                return { project, task };
            }
        }
        throw new Error(`the sample has no task ${name}`);
    };
    const IDLE = "issue-57";
    const AT_WORK = "fix-login-redirect";
    const LOST = "The Mac did not say whether it got this.";

    beforeEach(() => {
        useStore.setState({ problem: null, link: LINK_UP });
        vi.spyOn(api, "taskDescendantsElsewhere").mockResolvedValue([]);
        vi.spyOn(api, "taskDone").mockResolvedValue([]);
        vi.spyOn(api, "taskUndone").mockResolvedValue();
        vi.spyOn(api, "sessionClose").mockResolvedValue([3]);
        vi.spyOn(api, "overview").mockResolvedValue(sampleProjects());
    });
    afterEach(() => useStore.setState({ problem: null, link: LINK_UP }));

    it("puts an idle task away at once, and reads the tree again", async () => {
        expect(await pressPutAway(place(IDLE), false)).toBe("done");
        expect(api.taskDone).toHaveBeenCalledExactlyOnceWith("bonsai-lint", IDLE, false);
        expect(api.overview).toHaveBeenCalledTimes(1);
        expect(useStore.getState().problem).toBeNull();
    });

    it("asks first while an agent is at work, and puts nothing away", async () => {
        expect(await pressPutAway(place(AT_WORK), false)).toEqual({ asks: [] });
        expect(api.taskDone).not.toHaveBeenCalled();
    });

    it("asks by the tree as it is once the Mac has answered", async () => {
        const { project, task } = place(IDLE);
        vi.mocked(api.taskDescendantsElsewhere).mockImplementationOnce(async () => {
            const [session] = task.sessions;
            useStore.setState(({ projects }) => ({
                projects: projects.map((one) => ({
                    ...one,
                    tasks: one.tasks.map((other) =>
                        other.id === task.id && session
                            ? { ...other, sessions: [{ ...session, status: "working" as const }] }
                            : other,
                    ),
                })),
            }));
            return [];
        });
        expect(await pressPutAway({ project, task }, false)).toEqual({ asks: [] });
        expect(api.taskDone).not.toHaveBeenCalled();
    });

    it("always asks where it is told to, as under a finger", async () => {
        expect(await pressPutAway(place(IDLE), true)).toEqual({ asks: [] });
        expect(api.taskDone).not.toHaveBeenCalled();
        expect(await confirmPutAway(place(IDLE), true)).toBe("done");
        expect(api.taskDone).toHaveBeenCalledExactlyOnceWith("bonsai-lint", IDLE, true);
    });

    const presses = [
        {
            what: "Put away",
            press: () => pressPutAway(place(IDLE), false),
            asks: "taskDone",
            refused: "Not put away",
        },
        {
            what: "Put away in the question",
            press: () => confirmPutAway(place(AT_WORK), false),
            asks: "taskDone",
            refused: "Not put away",
        },
        {
            what: "Bring back",
            press: () => pressBringBack(place(IDLE)),
            asks: "taskUndone",
            refused: "Not brought back",
        },
        {
            what: "Close in the question",
            press: () => confirmClose(3, false),
            asks: "sessionClose",
            refused: "Not closed",
        },
    ] as const;

    it.each(presses)("$what sends nothing while the link is down", async ({ press, refused }) => {
        useStore.setState({ link: { up: false, kind: "silent", since: 1, trying: false } });
        expect(await press()).toBe("refused");
        expect(api.taskDescendantsElsewhere).not.toHaveBeenCalled();
        expect(api.taskDone).not.toHaveBeenCalled();
        expect(api.taskUndone).not.toHaveBeenCalled();
        expect(api.sessionClose).not.toHaveBeenCalled();
        expect(useStore.getState().problem).toBe(`${refused}: ${new NotSent()}`);
    });

    it.each(presses)("$what says a lost answer as it is, and reads the tree", async (pressed) => {
        vi.mocked(api[pressed.asks]).mockRejectedValueOnce(new AnswerLost());
        const { report } = useStore.getState();
        const reported = vi.fn(report);
        useStore.setState({ report: reported });
        expect(await pressed.press()).toBe("lost");
        useStore.setState({ report });
        // The error itself, by whose kind the store knows what to say of it.
        expect(reported).toHaveBeenCalledExactlyOnceWith(expect.any(AnswerLost));
        expect(useStore.getState().problem).toBe(LOST);
        expect(api.overview).toHaveBeenCalledTimes(1);
    });

    it.each(presses)(
        "$what is not known to be done where the Mac only knows that it got it, and the tree shows it",
        async (pressed) => {
            vi.mocked(api[pressed.asks]).mockRejectedValueOnce(new AnswerGone());
            expect(await pressed.press()).toBe("lost");
            expect(useStore.getState().problem).toBe(String(new AnswerGone()));
            expect(api.overview).toHaveBeenCalledTimes(1);
        },
    );

    it("leaves the tree to be read once the link is back where that was lost too", async () => {
        vi.mocked(api.taskDone).mockImplementationOnce(async () => {
            useStore.setState({ link: { up: false, kind: "silent", since: 1, trying: false } });
            throw new AnswerLost();
        });
        vi.mocked(api.overview).mockRejectedValue(new LinkError());
        expect(await confirmPutAway(place(AT_WORK), false)).toBe("lost");
        expect(api.overview).not.toHaveBeenCalled();
        expect(useStore.getState().problem).toBe(LOST);
    });

    it.each(presses)("$what says why the Mac refused", async (pressed) => {
        vi.mocked(api[pressed.asks]).mockRejectedValueOnce("the task is pinned");
        expect(await pressed.press()).toBe("refused");
        expect(useStore.getState().problem).toBe(`${pressed.refused}: the task is pinned`);
    });

    /** What is asked about closing once the answer to closing session 3 is there, `asking` till then. */
    const askedAfter = async (asking: number | null) => {
        useStore.setState({ closing: 3 });
        const came = confirmClose(3, true);
        useStore.setState({ closing: asking });
        return { came: await came, closing: useStore.getState().closing };
    };

    it("asks no more whether to close a session that was closed, or may have been", async () => {
        expect(await askedAfter(3)).toEqual({ came: "done", closing: null });
        expect(api.sessionClose).toHaveBeenCalledExactlyOnceWith(3, true);
        useStore.setState({ projects: sampleProjects() });
        vi.mocked(api.sessionClose).mockRejectedValueOnce(new AnswerLost());
        expect(await askedAfter(3)).toEqual({ came: "lost", closing: null });
        vi.mocked(api.sessionClose).mockRejectedValueOnce(new AnswerGone());
        expect(await askedAfter(3)).toEqual({ came: "lost", closing: null });
    });

    it("goes on asking where the Mac refused, or was never asked", async () => {
        vi.mocked(api.sessionClose).mockRejectedValueOnce("it is pinned");
        expect(await askedAfter(3)).toEqual({ came: "refused", closing: 3 });
        useStore.setState({ link: { up: false, kind: "silent", since: 1, trying: false } });
        expect(await askedAfter(3)).toEqual({ came: "refused", closing: 3 });
    });

    it("leaves the question about another session, asked while the answer was out", async () => {
        vi.mocked(api.sessionClose).mockRejectedValueOnce(new AnswerLost());
        expect(await askedAfter(8)).toEqual({ came: "lost", closing: 8 });
        vi.mocked(api.sessionClose).mockRejectedValueOnce(new AnswerLost());
        expect(await askedAfter(null)).toEqual({ came: "lost", closing: null });
        useStore.setState({ closing: null });
    });
});

describe("answering a request", () => {
    const ANSWERING = [
        "sessionAllow",
        "sessionDeny",
        "sessionAnswer",
        "sessionCommandAnswer",
        "browserSiteAnswer",
        "configAnswer",
        "configAnswerSecret",
    ] as const;
    type Answering = (typeof ANSWERING)[number];
    const place = scrollKey(3);
    // How many times the transcript had been asked for its latest when each call went out.
    let askedAtCall: number[];

    beforeEach(() => {
        useStore.setState({ latestAsked: {} });
        askedAtCall = [];
        for (const method of ANSWERING) {
            vi.spyOn(api, method).mockImplementation(async () => {
                askedAtCall.push(useStore.getState().latestAsked[place] ?? 0);
            });
        }
    });

    interface Kind {
        answer: RequestAnswer;
        method: Answering;
        args: unknown[];
    }
    const kinds: Kind[] = [
        { answer: { kind: "allow" }, method: "sessionAllow", args: [3, "r1"] },
        {
            answer: { kind: "deny", refusal: "Not this way." },
            method: "sessionDeny",
            args: [3, "r1", "Not this way."],
        },
        {
            answer: { kind: "answers", answers: { "Which file?": "main.rs" } },
            method: "sessionAnswer",
            args: [3, "r1", { "Which file?": "main.rs" }],
        },
        {
            answer: { kind: "command", answers: { Model: "Opus" } },
            method: "sessionCommandAnswer",
            args: [3, "r1", { Model: "Opus" }],
        },
        {
            answer: { kind: "command", answers: null },
            method: "sessionCommandAnswer",
            args: [3, "r1", null],
        },
    ];
    /** Those that start no work to follow. */
    const others: Kind[] = [
        {
            answer: { kind: "site", choice: "once" },
            method: "browserSiteAnswer",
            args: [3, "r1", "once"],
        },
        {
            answer: { kind: "proposal", accepted: false },
            method: "configAnswer",
            args: ["r1", false],
        },
        {
            answer: { kind: "secret", value: "s3cret" },
            method: "configAnswerSecret",
            args: ["r1", "s3cret"],
        },
    ];

    it.each(kinds)("$answer.kind asks for the latest, then calls $method", async (kind) => {
        await answerRequest(3, "r1", kind.answer, "pressed");
        expect(useStore.getState().latestAsked).toEqual({ [place]: 1 });
        // Asked at the press, before the answer goes out.
        expect(askedAtCall).toEqual([1]);
        expect(api[kind.method]).toHaveBeenCalledExactlyOnceWith(...kind.args);
        for (const other of ANSWERING.filter((method) => method !== kind.method)) {
            expect(api[other]).not.toHaveBeenCalled();
        }
    });

    it.each(others)(
        "$answer.kind calls $method, and leaves the transcript where it is",
        async (kind) => {
            await answerRequest(3, "r1", kind.answer, "pressed");
            expect(useStore.getState().latestAsked).toEqual({});
            expect(api[kind.method]).toHaveBeenCalledExactlyOnceWith(...kind.args);
        },
    );

    const lost = [new AnswerLost(), new AnswerGone()];
    it.each([...kinds, ...others].flatMap((kind) => lost.map((error) => ({ ...kind, error }))))(
        "$answer.kind is noted where it is not known to be done: $error.message",
        async ({ answer, method, error }) => {
            useStore.setState({ lostAnswers: {}, events: { 3: [], 4: [] } });
            vi.mocked(api[method]).mockRejectedValueOnce(error);
            await expect(answerRequest(3, "r1", answer, "pressed")).rejects.toBe(error);
            expect(useStore.getState().lostAnswers).toEqual({ 3: ["r1"] });
            // What was read before says nothing of it any more, and nothing is wrong with the others.
            expect(useStore.getState().events).toEqual({ 4: [] });
        },
    );

    it("notes nothing of one that was refused, or not sent at all", async () => {
        useStore.setState({ lostAnswers: {} });
        for (const error of [new NotSent(), "the request no longer waits"]) {
            vi.mocked(api.sessionAllow).mockRejectedValueOnce(error);
            await expect(answerRequest(3, "r1", { kind: "allow" }, "allow")).rejects.toBe(error);
        }
        expect(useStore.getState().lostAnswers).toEqual({});
    });

    it("asks for the latest even when the answer is refused, and passes the refusal on", async () => {
        vi.mocked(api.sessionAllow).mockRejectedValueOnce(new Error("runs elsewhere"));
        await expect(answerRequest(3, "r1", { kind: "allow" }, "allow")).rejects.toThrow(
            "runs elsewhere",
        );
        expect(useStore.getState().latestAsked[place]).toBe(1);
    });

    describe("in a browser elsewhere", () => {
        /** Has the Mac asked after the answer under way. */
        let lose: () => void;
        const going = () => useStore.getState().answersGoing;

        beforeEach(() => {
            useStore.setState({ answersGoing: {}, lostAnswers: {}, events: { 3: [], 4: [] } });
            const whenSought: RemoteLink["whenSought"] = (_call, told) => {
                lose = told;
            };
            api.remote = { whenSought } as RemoteLink;
        });
        afterEach(() => {
            delete api.remote;
        });

        /** Has the next answer wait until the test says what comes of it. */
        function held() {
            let settle = { done: () => undefined as undefined, failed: (_: unknown) => undefined };
            const call = new Promise<void>((done, failed) => {
                settle = { done: () => void done(), failed: (error) => void failed(error) };
            });
            vi.mocked(api.sessionAllow).mockReturnValueOnce(call);
            return { call, settle: () => settle };
        }

        it("is noted from the press on, and while it is asked after, until it is done", async () => {
            const { settle } = held();
            const allowed = answerRequest(3, "r1", { kind: "allow" }, "allow");
            expect(going()).toEqual({ 3: { r1: { pressed: "allow", is: "sent" } } });
            lose();
            expect(going()).toEqual({ 3: { r1: { pressed: "allow", is: "sought" } } });
            settle().done();
            await allowed;
            // Until the conversation says that its request went.
            expect(going()).toEqual({ 3: { r1: { pressed: "allow", is: "done" } } });
        });

        it("is told of by the very promise the call returned", () => {
            const { call } = held();
            const whenSought = vi.fn();
            api.remote = { whenSought } as unknown as RemoteLink;
            void answerRequest(3, "r1", { kind: "allow" }, "allow");
            expect(whenSought.mock.calls[0]?.[0]).toBe(call);
        });

        it("takes no second press meanwhile, wherever that comes from", async () => {
            const { settle } = held();
            const allowed = answerRequest(3, "r1", { kind: "allow" }, "allow");
            await answerRequest(3, "r1", { kind: "deny", refusal: "no" }, "deny");
            lose();
            await answerRequest(3, "r1", { kind: "allow" }, "allow");
            expect(api.sessionAllow).toHaveBeenCalledTimes(1);
            expect(api.sessionDeny).not.toHaveBeenCalled();
            // The session's others are free.
            await answerRequest(3, "r2", { kind: "deny", refusal: "no" }, "deny");
            expect(api.sessionDeny).toHaveBeenCalledTimes(1);
            settle().done();
            await allowed;
        });

        it("can be pressed again once it is known not to be done", async () => {
            for (const [error, is] of [
                [new NotSent(), "not_done"],
                ["no such request", null],
                [new AnswerLost(), null],
                [new AnswerGone(), null],
            ] as const) {
                const { settle } = held();
                const allowed = answerRequest(3, "r1", { kind: "allow" }, "allow");
                expect(going()).toEqual({ 3: { r1: { pressed: "allow", is: "sent" } } });
                lose();
                settle().failed(error);
                await expect(allowed).rejects.toBe(error);
                expect(going()).toEqual(is === null ? {} : { 3: { r1: { pressed: "allow", is } } });
            }
            // Only of the last two it is not known, and what the session asks is read again for each.
            expect(useStore.getState().lostAnswers).toEqual({ 3: ["r1", "r1"] });
        });

        it("notes nothing of one that never left, which was not asked after", async () => {
            const { settle } = held();
            const allowed = answerRequest(3, "r1", { kind: "allow" }, "allow");
            settle().failed(new NotSent());
            await expect(allowed).rejects.toBeInstanceOf(NotSent);
            expect(going()).toEqual({});
        });

        it("never has what was typed put into the store with it", async () => {
            const { value, refusal } = { value: "sk_test_1", refusal: "Not like that." };
            await answerRequest(3, "r1", { kind: "secret", value }, true);
            await answerRequest(3, "r2", { kind: "deny", refusal }, "deny");
            const answers = { Which: "Neither" };
            await answerRequest(3, "r3", { kind: "answers", answers }, "send");
            expect(Object.keys(going()[3] ?? {})).toEqual(["r1", "r2", "r3"]);
            expect(JSON.stringify(going())).not.toMatch(/sk_test|Not like|Neither/);
        });
    });

    it("is noted nowhere in the app's own window, which loses no answer", async () => {
        useStore.setState({ answersGoing: {} });
        await answerRequest(3, "r1", { kind: "allow" }, "allow");
        expect(useStore.getState().answersGoing).toEqual({});
    });

    it("is the only way the UI answers, so every way to answer asks for the latest and is noted if lost", () => {
        // The UI's source, as text: every module but the tests.
        const sources = import.meta.glob<string>(["./**/*.{ts,tsx}", "!./**/*.test.ts"], {
            query: "?raw",
            import: "default",
            eager: true,
        });
        // By name, not only as a call: a method handed on uncalled would answer just the same.
        const answers = new RegExp(`\\b(${ANSWERING.join("|")})\\b`);
        expect(answers.test(sources["./actions.ts"] ?? "")).toBe(true);
        const elsewhere = Object.entries(sources)
            .filter(([path]) => path !== "./actions.ts" && !path.startsWith("./api/"))
            .filter(([, text]) => answers.test(text))
            .map(([path]) => path);
        expect(elsewhere).toEqual([]);
    });
});
