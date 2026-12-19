import { describe, expect, it } from "vitest";
import { plainAgent, plainModel } from "./api/mockAgents";
import type { AgentInfo, FileChange, ModelInfo } from "./api/types";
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
    variantOn,
} from "./broadcast";
import { wordsFor } from "./wording";

/** A model as Claude Code lists it: by its value, named as Claude Code names it. */
const named = (value: string, name: string): ModelInfo => ({ ...plainModel(value), name });

const agents: AgentInfo[] = [
    {
        ...plainAgent("claude", "Claude Code", [], null),
        models: [named("opus", "Opus 5.5"), named("sonnet", "Sonnet 5.5")],
        // An account whose list is shorter: its variants are offered only what it has.
        account_models: { work: { default: null, models: [named("sonnet", "Sonnet 5.5")] } },
    },
    plainAgent("codex", "Codex", ["gpt-6.2-sol"], null),
];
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

    it("offers Claude Code's models of the account the task runs on", () => {
        const taken = [{ agent: "claude", model: "" }];
        expect(variantChoices(agents, taken, "work")).toEqual([
            { agent: "claude", model: "sonnet" },
            { agent: "codex", model: "" },
            { agent: "codex", model: "gpt-6.2-sol" },
        ]);
        // An account not listed offers the main account's.
        expect(variantChoices(agents, taken, "gone")).toEqual(variantChoices(agents, taken));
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
        // Claude Code's models by the names it gives them, as the model menu shows them.
        expect(variantLabel({ agent: "claude", model: "opus" }, agents)).toBe(
            "Claude Code, Opus 5.5",
        );
        // One its list does not hold, as it is.
        expect(variantLabel({ agent: "claude", model: "opusplan" }, agents)).toBe(
            "Claude Code, opusplan",
        );
        // As it runs on an account that does not offer it: on the agent's default.
        const onWork = variantOn({ agent: "claude", model: "opus" }, agents, "work");
        expect(variantLabel(onWork, agents, "work")).toBe("Claude Code");
    });

    it("runs one chosen before the task was put on another account as that account offers it", () => {
        const opus = { agent: "claude", model: "opus" };
        expect(variantOn(opus, agents)).toEqual(opus);
        expect(variantOn(opus, agents, "work")).toEqual({ agent: "claude", model: "" });
        expect(variantOn({ agent: "claude", model: "sonnet" }, agents, "work").model).toBe(
            "sonnet",
        );
        // So the default it falls back to is not offered again beside it.
        expect(variantChoices(agents, [opus], "work")).toEqual([
            { agent: "claude", model: "sonnet" },
            { agent: "codex", model: "" },
            { agent: "codex", model: "gpt-6.2-sol" },
        ]);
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
    // Cursor offers a model by Claude Code's value for it, and Swarmed picks OpenCode's default.
    const many: AgentInfo[] = [
        ...agents,
        plainAgent("cursor", "Cursor", ["opus", "gpt-6.2-sol"], null),
        plainAgent(
            "opencode",
            "OpenCode",
            ["openrouter/openai/gpt-5.6", "openrouter/google/gemini-3-pro"],
            "openrouter/openai/gpt-5.6",
        ),
    ];
    const first: Variant = { agent: "claude", model: "" };
    const labels = (taken: Variant[], query = "") =>
        matchingChoices(variantChoiceList(many, taken, plain), query).map((choice) => choice.label);

    it("names every choice by its agent and its model, and each default as one", () => {
        expect(labels([first])).toEqual([
            "Claude Code, Opus 5.5",
            "Claude Code, Sonnet 5.5",
            "Codex, default model",
            "Codex, gpt-6.2-sol",
            "Cursor, default model",
            "Cursor, opus",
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
        const cursor = choices.find((choice) => choice.label === "Cursor, opus");
        expect(variantFrom(cursor?.value ?? "")).toEqual({ agent: "cursor", model: "opus" });
        // None is the empty value the picker keeps, which adds nothing.
        expect(choices.every((choice) => choice.value !== "")).toBe(true);
    });

    it("is found by the agent's name or the model's, in any case", () => {
        expect(labels([first], "CURSOR")).toEqual([
            "Cursor, default model",
            "Cursor, opus",
            "Cursor, gpt-6.2-sol",
        ]);
        // A model two agents offer is told apart by the agent, and named as each names it.
        expect(labels([first], "opus")).toEqual(["Claude Code, Opus 5.5", "Cursor, opus"]);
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
        expect(offered).not.toContain("Cursor, opus");
        expect(offered).not.toContain("Codex, default model");
        // Cursor's Opus taken off, it is offered again, where it was.
        expect(labels([first, { agent: "codex", model: "" }], "cursor")).toEqual([
            "Cursor, default model",
            "Cursor, opus",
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
