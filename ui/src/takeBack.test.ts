import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { withAppContexts } from "./mcpApps";
import { NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { joined, takeBack } from "./takeBack";
import { withFiles } from "./transcript";

const draft = (text: string, files: string[] = []) => ({ ...NO_DRAFT, text, files });

describe("what the message box holds once a message comes back", () => {
    it("is the message, before what was written since", () => {
        expect(joined(draft("first"), NO_DRAFT)).toEqual(draft("first"));
        expect(joined(draft("first"), draft("second")).text).toBe("first\n\nsecond");
        expect(joined(NO_DRAFT, draft("second")).text).toBe("second");
    });

    it("has the files and images of both, a file of both once", () => {
        const image = { key: 1, data: "aa", mediaType: "image/png" } as never;
        const now = { ...draft("", ["/b.md", "/a.md"]), images: [image] };
        const both = joined(draft("", ["/a.md"]), now);
        expect(both.files).toEqual(["/a.md", "/b.md"]);
        expect(both.images).toEqual([image]);
    });
});

describe("taking a waiting message back", () => {
    const api = { sessionQueueHold: vi.fn(), sessionQueueEdit: vi.fn() };
    const waiting = { id: 7, text: withFiles("Fix the test.", ["/a.md"]) };

    beforeEach(() => {
        api.sessionQueueHold.mockResolvedValue(true);
        api.sessionQueueEdit.mockResolvedValue([]);
        useStore.setState({ drafts: {}, appContexts: {}, queues: { 3: [waiting] } });
    });
    afterEach(() => vi.resetAllMocks());

    it("holds it, puts it in the box, and takes it out of the queue", async () => {
        useStore.getState().editDraft(3, { text: "And this." });
        await takeBack(api, 3, waiting);
        expect(api.sessionQueueHold).toHaveBeenCalledExactlyOnceWith(3, 7);
        expect(api.sessionQueueEdit).toHaveBeenCalledExactlyOnceWith(3, 7, "", []);
        expect(useStore.getState().drafts[3]).toMatchObject({
            text: "Fix the test.\n\nAnd this.",
            files: ["/a.md"],
        });
        expect(useStore.getState().queues[3]).toEqual([]);
    });

    it("brings nothing back of one that went to the agent meanwhile", async () => {
        api.sessionQueueHold.mockResolvedValue(false);
        await takeBack(api, 3, waiting);
        expect(api.sessionQueueEdit).not.toHaveBeenCalled();
        expect(useStore.getState().drafts[3]).toBeUndefined();
    });

    it("has it in the box before the queue lets it go, so a lost connection never takes it", async () => {
        api.sessionQueueEdit.mockRejectedValue(new Error("gone"));
        await expect(takeBack(api, 3, waiting)).rejects.toThrow("gone");
        expect(useStore.getState().drafts[3]?.text).toBe("Fix the test.");
    });

    it("keeps what an app left for the agent with it, apart from its words", async () => {
        const text = withAppContexts("Look.", [{ server: "maps", text: "Berlin" }]);
        await takeBack(api, 3, { id: 8, text });
        expect(useStore.getState().drafts[3]?.text).toBe("Look.");
        expect(useStore.getState().appContexts[3]).toMatchObject([
            { server: "maps", text: "Berlin" },
        ]);
    });
});
