import { beforeEach, describe, expect, it, vi } from "vitest";
import { AnswerGone, LinkError, type RemoteLink } from "../api/client";
import type { Session, SessionSetup } from "../api/types";
import { githubToken } from "../githubMentions";
import { NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { losing } from "../testLost";
import { modelNames, named, startBranch, startOf, startTask, taskBase } from "./startTask";

const api = vi.hoisted(() => ({
    taskNameFor: vi.fn(),
    taskStart: vi.fn(),
    remote: undefined as RemoteLink | undefined,
}));
vi.mock("../api", () => ({ api }));

const PULL = { number: 12, title: "Tax", head: "ada/tax", fork: false, prompt: "" };
const SETUP = { agent: null, model: "opus" } as SessionSetup;
const HOW = {
    name: "tax",
    title: null,
    branch: null,
    environment: null as never,
    account: "default" as const,
    setup: SETUP,
};
const typed = { home: "shop", repository: "shop", issue: null, pull: null };

describe("what a new task is called and starts from", () => {
    it("is its pull request's branch, then the branch chosen, then its words", () => {
        expect(taskBase(PULL, "main", "Show the tax")).toBe("ada-tax");
        expect(taskBase({ ...PULL, fork: true }, null, "Show the tax")).toBe("pr-12");
        expect(taskBase(null, "feature/vat", "Show the tax")).toBe("feature-vat");
        expect(taskBase(null, null, "Show the tax")).toBe("show-the-tax");
    });

    it("is thought of by the agent for a new branch alone", () => {
        expect(modelNames(null, null)).toBe(true);
        expect(modelNames("feature/vat", null)).toBe(false);
        expect(modelNames(startBranch(PULL, "feature/vat"), PULL)).toBe(false);
    });

    it("never fails the window's start, a lost link included", async () => {
        api.taskNameFor.mockRejectedValueOnce(new LinkError());
        expect(await named("shop", "Show the tax", null, "default")).toBeNull();
    });
});

describe("starting a task", () => {
    const refresh = vi.fn(async () => undefined);
    const open = vi.fn(async () => undefined);
    beforeEach(() => {
        vi.clearAllMocks();
        api.taskStart.mockResolvedValue({ session: { id: 7 } as Session });
        useStore.setState({ refresh, open });
    });

    it("takes along what was typed and what that is for", async () => {
        const text = `  Show the tax, see ${githubToken(41, "Cart")}`;
        const draft = { ...NO_DRAFT, text, files: ["/a.md"] };
        await startTask(startOf({ ...typed, draft, pull: PULL }, HOW), true);
        expect(api.taskStart).toHaveBeenCalledExactlyOnceWith(
            "shop",
            "tax",
            expect.objectContaining({
                prompt: expect.stringMatching(/^Show the tax/),
                files: ["/a.md"],
                github: [41],
                pull: 12,
                setup: SETUP,
            }),
        );
        expect(open).toHaveBeenCalledExactlyOnceWith(api, 7);
    });

    it("opens nothing unless asked to", async () => {
        await startTask(startOf({ ...typed, draft: NO_DRAFT }, HOW), false);
        expect(refresh).toHaveBeenCalledOnce();
        expect(open).not.toHaveBeenCalled();
    });

    it("says whether it was found out late, after which nothing more is to be started", async () => {
        const { remote, call } = losing();
        api.remote = remote;
        const start = startOf({ ...typed, draft: NO_DRAFT }, HOW);
        expect(await startTask(start, true)).toBe(false);
        const going = call();
        api.taskStart.mockReturnValueOnce(going.answer);
        const started = startTask(start, true);
        going.lose();
        going.give({ session: { id: 8 } });
        expect(await started).toBe(true);
        expect(open).toHaveBeenLastCalledWith(api, 8);
        api.remote = undefined;
    });

    it("counts as started where the Mac got it and knows no more, and that is said", async () => {
        api.taskStart.mockRejectedValueOnce(new AnswerGone());
        expect(await startTask(startOf({ ...typed, draft: NO_DRAFT }, HOW), true)).toBe(true);
        expect(refresh).toHaveBeenCalledOnce();
        expect(open).not.toHaveBeenCalled();
        expect(useStore.getState().problem).toBe(String(new AnswerGone()));
    });
});
