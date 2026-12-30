import { describe, expect, it } from "vitest";
import type { AgentSetup } from "../api/types";
import { wordsFor } from "../wording";
import {
    accountModelsLine,
    foldedAtFirst,
    modelsSummary,
    ownModelsLine,
    pickedModelsLine,
    readAgainSaid,
} from "./AgentsSettings";

const cursor: AgentSetup = {
    id: "cursor",
    name: "Cursor",
    about: "",
    installed: "/bin/cursor-agent",
    configured: true,
    models: ["grok-4.7", "auto"],
    default_model: "grok-4.7",
    install_command: "",
    sign_in: "",
    built_in: false,
    model_source: "agent",
    upkeep: { method: "itself", held: null, update: null, models: null },
};

describe("ownModelsLine", () => {
    it("says the marked one is the default where Swarmed decides it", () => {
        const line = ownModelsLine(cursor, false);
        expect(line).toContain("Models Cursor offers on your account.");
        expect(line).toContain("marked default");
        expect(line).not.toContain("Its own default");
    });

    it("says the agent's own default is used where Swarmed decides none", () => {
        const codex = { ...cursor, id: "codex", name: "Codex", default_model: null };
        expect(ownModelsLine(codex, false)).toContain("Its own default is used");
    });

    it("says what is known while nothing is listed", () => {
        const none = { ...cursor, models: [], default_model: null };
        expect(ownModelsLine(none, true)).toBe("Asking Cursor which models it offers…");
        expect(ownModelsLine(none, false)).toContain("has not said");
    });
});

describe("pickedModelsLine", () => {
    it("says how the default is chosen unless the agent's own configuration names one", () => {
        const opencode = { ...cursor, id: "opencode", model_source: "openrouter" as const };
        expect(pickedModelsLine(opencode)).toContain("marked default");
        const own = { ...opencode, default_model: null };
        expect(pickedModelsLine(own)).toContain("Its own default is used");
    });
});

describe("modelsSummary", () => {
    const { terms } = wordsFor("plain");

    it("says how many models there are and which is the default", () => {
        const fifty = Array.from({ length: 50 }, (_, at) => `model-${at}`);
        expect(modelsSummary(fifty, "grok-4.7", terms)).toBe("50 models · default grok-4.7");
        expect(modelsSummary(["auto"], "auto", terms)).toBe("1 model · default auto");
    });

    it("names no default where the agent's own is used", () => {
        expect(modelsSummary(["a", "b"], null, terms)).toBe("2 models");
    });
});

describe("foldedAtFirst", () => {
    it("folds a long list and leaves a short one open", () => {
        expect(foldedAtFirst(50)).toBe(true);
        expect(foldedAtFirst(9)).toBe(true);
        expect(foldedAtFirst(8)).toBe(false);
        expect(foldedAtFirst(3)).toBe(false);
    });
});

describe("readAgainSaid", () => {
    const words = wordsFor("plain");

    it("says when Claude Code's models are read again by themselves", () => {
        expect(readAgainSaid("Claude Code", true, words)).toBe(
            "Read again by itself once a day, and when Claude Code changes.",
        );
    });

    it("says that they are read by hand alone with the updates off", () => {
        expect(readAgainSaid("Claude Code", false, words)).toBe(
            "Read again only when you ask for it here, as Automatic agent updates is off.",
        );
    });
});

describe("accountModelsLine", () => {
    const { terms } = wordsFor("plain");

    it("says whose models they are, the main account by its name, and how many", () => {
        expect(accountModelsLine(null, 10, terms)).toBe("Main account: 10 models");
        expect(accountModelsLine("work", 4, terms)).toBe("work: 4 models");
        expect(accountModelsLine("side", 1, terms)).toBe("side: 1 model");
    });
});
