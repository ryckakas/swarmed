import { describe, expect, it } from "vitest";
import type { AgentInfo, FileChange } from "./api/types";
import { matchingChoices } from "./autocomplete";
import {
    compared,
    totals,
    type Variant,
    variantChoiceLabel,
    variantChoiceList,
    variantChoices,
    variantFrom,
    variantKey,
    variantLabel,
    variantNames,
} from "./broadcast";
import { wordsFor } from "./wording";

const agents: AgentInfo[] = [
    {
        id: "claude",
        name: "Claude Code",
        models: ["opus", "sonnet"],
        default_model: null,
        hears_mid_turn: true,
        sends_to_background: true,
        usage: null,
    },
    {
        id: "codex",
        name: "Codex",
        models: ["gpt-6.2-sol"],
        default_model: null,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: null,
    },
];
/** An agent with no models, no default of Swarmed's and no usage reader. */
function agent(id: string, name: string): AgentInfo {
    return {
        id,
        name,
        models: [],
        default_model: null,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: null,
    };
}
const change = (
    path: string,
    added: number | null = 1,
    removed: number | null = 0,
): FileChange => ({
    path,
    kind: "modified",
    added,
    removed,
});

describe("variants", () => {
    it("offers every agent with its default and each model, without what is taken", () => {
        const taken = [
            { agent: "claude", model: "" },
            { agent: "codex", model: "gpt-6.2-sol" },
        ];
        expect(variantChoices(agents, taken)).toEqual([
            { agent: "claude", model: "opus" },
            { agent: "claude", model: "sonnet" },
            { agent: "codex", model: "" },
        ]);
    });

    it("survives being a menu value", () => {
        const variant = { agent: "codex", model: "gpt-6.2-sol" };
        expect(variantFrom(variantKey(variant))).toEqual(variant);
        expect(variantFrom(variantKey({ agent: "codex", model: "" }))).toEqual({
            agent: "codex",
            model: "",
        });
    });

    it("is shown by the agent's name and the model", () => {
        expect(variantLabel({ agent: "codex", model: "gpt-6.2-sol" }, agents)).toBe(
            "Codex, gpt-6.2-sol",
        );
        expect(variantLabel({ agent: "codex", model: "" }, agents)).toBe("Codex");
        expect(variantLabel({ agent: "other", model: "" }, agents)).toBe("other");
        // Claude Code's short names by their labels, as the model menu shows them.
        expect(variantLabel({ agent: "claude", model: "opus" }, agents)).toBe("Claude Code, Opus");
    });

    it("names the variants' tasks after the first one, without clashes", () => {
        const variants = [
            { agent: "codex", model: "" },
            { agent: "codex", model: "gpt-6.2-sol" },
            { agent: "claude", model: "sonnet" },
        ];
        expect(variantNames("fix-login", variants, ["fix-login-claude"])).toEqual([
            "fix-login-codex",
            "fix-login-codex-2",
            "fix-login-claude-2",
        ]);
    });
});

describe("adding variants", () => {
    const plain = wordsFor("plain");
    // Cursor offers a model by Claude Code's name for it, and Swarmed picks OpenCode's default.
    const many: AgentInfo[] = [
        ...agents,
        { ...agent("cursor", "Cursor"), models: ["opus", "gpt-6.2-sol"] },
        {
            ...agent("opencode", "OpenCode"),
            models: ["openrouter/openai/gpt-5.6", "openrouter/google/gemini-3-pro"],
            default_model: "openrouter/openai/gpt-5.6",
        },
    ];
    const first: Variant = { agent: "claude", model: "" };
    const labels = (taken: Variant[], query = "") =>
        matchingChoices(variantChoiceList(many, taken, plain), query).map((choice) => choice.label);

    it("names every choice by its agent and its model, and each default as one", () => {
        expect(labels([first])).toEqual([
            "Claude Code, Opus",
            "Claude Code, Sonnet",
            "Codex, default model",
            "Codex, gpt-6.2-sol",
            "Cursor, default model",
            "Cursor, Opus",
            "Cursor, gpt-6.2-sol",
            "OpenCode, default model (openrouter/openai/gpt-5.6)",
            "OpenCode, openrouter/openai/gpt-5.6",
            "OpenCode, openrouter/google/gemini-3-pro",
        ]);
    });

    it("says the default in the style's words", () => {
        const swarm = wordsFor("swarm");
        expect(variantChoiceLabel({ agent: "codex", model: "" }, many, swarm)).toBe(
            `Codex, default ${swarm.terms.model}`,
        );
        expect(variantChoiceLabel({ agent: "gone", model: "" }, many, plain)).toBe(
            "gone, default model",
        );
    });

    it("keeps each choice's value the variant it adds", () => {
        const choices = variantChoiceList(many, [first], plain);
        const cursor = choices.find((choice) => choice.label === "Cursor, Opus");
        expect(variantFrom(cursor?.value ?? "")).toEqual({ agent: "cursor", model: "opus" });
        // None is the empty value the picker keeps, which adds nothing.
        expect(choices.every((choice) => choice.value !== "")).toBe(true);
    });

    it("is found by the agent's name or the model's, in any case", () => {
        expect(labels([first], "CURSOR")).toEqual([
            "Cursor, default model",
            "Cursor, Opus",
            "Cursor, gpt-6.2-sol",
        ]);
        // A model two agents offer is told apart by the agent.
        expect(labels([first], "opus")).toEqual(["Claude Code, Opus", "Cursor, Opus"]);
        expect(labels([first], " Gemini ")).toEqual(["OpenCode, openrouter/google/gemini-3-pro"]);
        expect(labels([first], "default").length).toBe(3);
        expect(labels([first], "mistral")).toEqual([]);
    });

    it("leaves out the first task's and those added, and offers one again once taken off", () => {
        const added: Variant[] = [
            { agent: "cursor", model: "opus" },
            { agent: "codex", model: "" },
        ];
        const offered = labels([first, ...added]);
        expect(offered).not.toContain("Claude Code, default model");
        expect(offered).not.toContain("Cursor, Opus");
        expect(offered).not.toContain("Codex, default model");
        // Cursor's Opus taken off, it is offered again, where it was.
        expect(labels([first, { agent: "codex", model: "" }], "cursor")).toEqual([
            "Cursor, default model",
            "Cursor, Opus",
            "Cursor, gpt-6.2-sol",
        ]);
    });
});

describe("compared", () => {
    it("lists every file either task changed, with what each did", () => {
        const rows = compared(
            [change("b.ts"), change("a.ts")],
            [change("b.ts", 5, 2), change("c.ts")],
        );
        expect(rows.map((row) => row.path)).toEqual(["a.ts", "b.ts", "c.ts"]);
        expect(rows[0]).toMatchObject({ right: null });
        expect(rows[1]?.left?.added).toBe(1);
        expect(rows[1]?.right?.added).toBe(5);
        expect(rows[2]).toMatchObject({ left: null });
    });

    it("sums a task's changes, counting a binary file as a file only", () => {
        expect(totals([change("a", 3, 1), change("b", null, null), change("c", 2, 2)])).toEqual({
            files: 3,
            added: 5,
            removed: 3,
        });
    });
});
