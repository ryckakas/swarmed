import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { pressAction, sendOrQueue } from "./actions";
import { api } from "./api";
import { sampleProjects } from "./api/mock";
import type { Action, AgentEvent } from "./api/types";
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
        await sendOrQueue(3, "change this", attached, false, false, revision);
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
        await sendOrQueue(3, "another thought", NOTHING_ATTACHED, false, false, revision);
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
            false,
            false,
            revision,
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
        await sendOrQueue(3, "old submission", NOTHING_ATTACHED, false, false, revision);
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
            sendOrQueue(3, "too late", { ...NOTHING_ATTACHED, files }, false, false, next),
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
        await expect(
            sendOrQueue(3, "try this", NOTHING_ATTACHED, false, false, revision),
        ).rejects.toThrow("offline");
        expect(useStore.getState().planRevisions[3]).toBe(revision);
        await sendOrQueue(3, "try this", NOTHING_ATTACHED, false, false, revision);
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
        await expect(
            sendOrQueue(3, "feedback", NOTHING_ATTACHED, false, false, revision),
        ).rejects.toThrow("handover failed");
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
