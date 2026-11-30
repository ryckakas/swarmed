import { describe, expect, it } from "vitest";
import type { AgentEvent, Session } from "./api/types";
import { GONE_WITH_SWARMED, helperEnded, helperNote, helperOpened } from "./interactive";

const helper = { id: 14, parent: 3, interactive: true } as Session;
const started: AgentEvent[] = [
    { type: "user_message", text: "Read the artifact", from_session: 3 },
    { type: "helper_state", waiting: true },
];

describe("helperEnded", () => {
    it("is only once its Claude Code was heard to end", () => {
        expect(helperEnded(started)).toBe(false);
        expect(helperEnded([...started, { type: "exited", code: 0, stderr: "" }])).toBe(true);
    });
});

describe("helperOpened", () => {
    it("is as it stands, unless it ended with nothing kept, which it says", () => {
        const running = { replay: "> ", end: 2, run: 1, ended: false };
        expect(helperOpened(running)).toBe(running);
        const last = { replay: "done", end: 4, run: 1, ended: true };
        expect(helperOpened(last)).toBe(last);
        const gone = { replay: "", end: 0, run: 0, ended: true };
        expect(helperOpened(gone)).toEqual({ ...gone, replay: GONE_WITH_SWARMED });
    });
});

describe("helperNote", () => {
    it("says what it is, that its screen is the user's, and whom it reports to", () => {
        const note = helperNote(helper, started, "session");
        expect(note).toContain("nothing it shows is given to an agent");
        expect(note).toContain("It reports to session 3");
        expect(helperNote({ ...helper, parent: null }, started, "spawn")).not.toContain("reports");
    });

    it("says it has ended, in the style's words", () => {
        const ended: AgentEvent[] = [...started, { type: "exited", code: 3, stderr: "" }];
        expect(helperNote(helper, ended, "spawn")).toBe(
            "Its Claude Code has ended. What it showed stays here until you close this spawn.",
        );
    });
});
