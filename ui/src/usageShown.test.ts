import { describe, expect, it } from "vitest";
import type { AgentInfo, UsageShown } from "./api/types";
import { coinsAbout, remainingNote, sideShown, usageShownOf } from "./usageShown";

const used: UsageShown = {
    shows: "used",
    extra: true,
    unheard: "no usage heard yet",
    no_answer: "Claude Code gave no usage figures",
};
const remaining: UsageShown = { ...used, shows: "remaining", extra: false };

function agent(id: string, usage: UsageShown | null): AgentInfo {
    return {
        id,
        name: id,
        models: [],
        default_model: null,
        model_default: null,
        account_models: {},
        hears_mid_turn: false,
        sends_to_background: false,
        usage,
    };
}

describe("usageShownOf", () => {
    const agents = [agent("claude", used), agent("codex", remaining), agent("opencode", null)];

    it("is the agent's own word, with no figure heard", () => {
        expect(usageShownOf(agents, "claude")).toBe(used);
        expect(usageShownOf(agents, "codex")).toBe(remaining);
    });

    it("is nothing for an agent without a reader, for none, and before the agents are read", () => {
        expect(usageShownOf(agents, "opencode")).toBeNull();
        expect(usageShownOf(agents, "unknown")).toBeNull();
        expect(usageShownOf(agents, undefined)).toBeNull();
        expect(usageShownOf([], "claude")).toBeNull();
    });
});

describe("sideShown", () => {
    it("is what the reader says, and what is used without one", () => {
        expect(sideShown(used)).toBe("used");
        expect(sideShown(remaining)).toBe("remaining");
        expect(sideShown(null)).toBe("used");
    });
});

describe("coinsAbout", () => {
    const words = { usage: "Usage", extraUsage: "Extra usage" };

    it("names the extra usage only for a reader that reports it", () => {
        expect(coinsAbout(used, words, "Claude Code")).toBe(
            "Usage: your plan's limits and extra usage, asked of Claude Code as it opens.",
        );
        expect(coinsAbout(remaining, words, "Codex")).toBe(
            "Usage: your plan's limits, asked of Codex as it opens.",
        );
    });
});

describe("remainingNote", () => {
    it("says what is left, and nothing less than none", () => {
        expect(remainingNote(63)).toBe("37% remaining");
        expect(remainingNote(100)).toBe("0% remaining");
        expect(remainingNote(104)).toBe("0% remaining");
    });
});
