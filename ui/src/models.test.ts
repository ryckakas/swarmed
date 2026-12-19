import { describe, expect, it } from "vitest";
import {
    CLAUDE_MODELS,
    FALLBACK_MODELS,
    plainAgent,
    plainModel,
    WORK_MODELS,
} from "./api/mockAgents";
import type { AgentInfo } from "./api/types";
import {
    chosenModel,
    EFFORT_CHOICES,
    effortChoicesFor,
    effortTaken,
    everyModelOf,
    LATEST_MODELS,
    mindOn,
    modelChoices,
    modelEntry,
    modelKept,
    modelName,
    modelsFor,
    modelsUnion,
    PINNED_MODELS,
} from "./models";
import { wordsFor } from "./wording";

/** Claude Code as the sample has it: `work`'s list read, `side`'s not yet. */
const claude: AgentInfo = {
    ...plainAgent("claude", "Claude Code", [], null),
    models: CLAUDE_MODELS.models,
    model_default: CLAUDE_MODELS.default,
    account_models: { side: FALLBACK_MODELS, work: WORK_MODELS },
};

const opencode = plainAgent(
    "opencode",
    "OpenCode",
    ["openrouter/openai/gpt-6.2-sol", "openrouter/x-ai/grok-4.7"],
    "openrouter/openai/gpt-6.2-sol",
);

const values = (choices: { value: string }[]) => choices.map((choice) => choice.value);
const efforts = (choices: [string, string][]) => choices.map(([effort]) => effort);
const entry = (value: string) => modelEntry(CLAUDE_MODELS, value);

describe("modelsFor", () => {
    it("is the account's own list, else the main account's", () => {
        expect(modelsFor(claude, null)).toEqual(CLAUDE_MODELS);
        expect(modelsFor(claude, "work")).toBe(WORK_MODELS);
        expect(modelsFor(claude, "side")).toBe(FALLBACK_MODELS);
        // An account not listed, or any other agent's, offers the main account's.
        expect(modelsFor(claude, "gone")).toEqual(CLAUDE_MODELS);
        expect(modelsFor(opencode, "work").models).toEqual(opencode.models);
    });

    it("is none while the agents are not read", () => {
        expect(modelsFor(undefined, null)).toEqual({ default: null, models: [] });
    });

    it("takes no list from anything but the accounts themselves", () => {
        // A name an account may have that every object answers to.
        expect(modelsFor(claude, "constructor")).toEqual(CLAUDE_MODELS);
    });
});

describe("modelName and modelEntry", () => {
    it("name a model by its value, as Claude Code names it", () => {
        expect(modelName(CLAUDE_MODELS, "fable")).toBe("Fable 5.2");
        expect(modelName(CLAUDE_MODELS, "claude-fable-5-1")).toBe("Fable 5.1");
        expect(modelName(CLAUDE_MODELS, "claude-opus-4-8")).toBe("Opus 4.8");
    });

    it("name a full id an agent reports through the alias that stands for it", () => {
        expect(modelName(CLAUDE_MODELS, "claude-opus-5-5")).toBe("Opus 5.5");
        expect(entry("claude-fable-5-2")?.value).toBe("fable");
    });

    it("show a value the list does not hold as it is", () => {
        expect(modelName(CLAUDE_MODELS, "opusplan")).toBe("opusplan");
        expect(modelName(FALLBACK_MODELS, "claude-fable-5-1")).toBe("claude-fable-5-1");
        expect(entry("opus[1m]")).toBeNull();
    });
});

describe("chosenModel", () => {
    it("is Claude Code's default entry for the default model, else the model's own", () => {
        expect(chosenModel(CLAUDE_MODELS, null)).toBe(CLAUDE_MODELS.default);
        expect(chosenModel(CLAUDE_MODELS, "")).toBe(CLAUDE_MODELS.default);
        expect(chosenModel(CLAUDE_MODELS, "haiku")?.name).toBe("Haiku 5.5");
        expect(chosenModel(modelsFor(opencode, null), null)).toBeNull();
    });
});

describe("modelsUnion and everyModelOf", () => {
    it("hold each model once, named as the first list to have it names it", () => {
        const every = everyModelOf(claude);
        expect(every.default).toBe(CLAUDE_MODELS.default);
        // The main account's eleven; `side`'s aliases and `work`'s are among them by value.
        expect(values(every.models)).toEqual(values(CLAUDE_MODELS.models));
        expect(modelName(every, "opus")).toBe("Opus 5.5");
    });

    it("add what only another list has, after the first's", () => {
        const union = modelsUnion([WORK_MODELS, { default: null, models: [plainModel("gpt")] }]);
        expect(values(union.models)).toEqual([...values(WORK_MODELS.models), "gpt"]);
        expect(union.default).toBe(WORK_MODELS.default);
    });
});

describe("modelChoices", () => {
    it("lists the default with Claude Code's word on it, the aliases, then the pinned versions", () => {
        const choices = modelChoices(claude);
        expect(choices[0]).toEqual({
            value: "",
            label: "Default model",
            hint: "Opus 5.5 · Most capable for complex work",
        });
        expect(values(choices)).toEqual(["", ...values(CLAUDE_MODELS.models)]);
        expect(choices.slice(1, 5).every((choice) => choice.group === LATEST_MODELS)).toBe(true);
        expect(choices.slice(5).every((choice) => choice.group === PINNED_MODELS)).toBe(true);
        expect(choices[5]).toEqual({
            value: "claude-fable-5-1",
            label: "Fable 5.1",
            hint: "Fable 5.1 · The Fable before 5.2",
            group: PINNED_MODELS,
        });
    });

    it("lists what the session's account offers", () => {
        expect(values(modelChoices(claude, "work"))).toEqual([
            "",
            "sonnet",
            "haiku",
            "claude-sonnet-5",
            "claude-haiku-4-5-20251001",
        ]);
        expect(modelChoices(claude, "work")[0]?.hint).toBe("Sonnet 5.5 · Best for everyday tasks");
    });

    it("puts no headings over a list of one kind", () => {
        const side = modelChoices(claude, "side");
        expect(side.map((choice) => choice.label)).toEqual([
            "Default model",
            "Opus",
            "Sonnet",
            "Haiku",
            "Fable",
        ]);
        expect(side.some((choice) => choice.group !== undefined || choice.hint !== undefined)).toBe(
            false,
        );
    });

    it("keeps a stored value no entry has, as it is, right after the default", () => {
        const choices = modelChoices(claude, "work", "claude-fable-5-1");
        expect(choices[1]).toEqual({ value: "claude-fable-5-1", label: "claude-fable-5-1" });
        // One the list holds is not added twice.
        expect(values(modelChoices(claude, null, "fable")).filter((v) => v === "fable")).toEqual([
            "fable",
        ]);
    });

    it("names the model a session left on the default runs on, where Swarmed chooses it", () => {
        expect(modelChoices(opencode)[0]).toEqual({
            value: "",
            label: "Default model (openrouter/openai/gpt-6.2-sol)",
        });
        const swarm = wordsFor("swarm");
        expect(modelChoices(undefined, null, null, swarm)).toEqual([
            { value: "", label: `Default ${swarm.terms.model}` },
        ]);
    });
});

describe("effortChoicesFor and effortTaken", () => {
    it("offer every effort where what the model takes is not known", () => {
        expect(effortChoicesFor(null, null)).toBe(EFFORT_CHOICES);
        expect(effortChoicesFor(FALLBACK_MODELS.models[0] ?? null, "high")).toBe(EFFORT_CHOICES);
        expect(effortTaken(null, "xhigh")).toBe("xhigh");
    });

    it("offer only the efforts the model takes, keeping the one chosen", () => {
        const opus48 = entry("claude-opus-4-8");
        expect(efforts(effortChoicesFor(opus48, null))).toEqual([
            "",
            "low",
            "medium",
            "high",
            "max",
        ]);
        expect(efforts(effortChoicesFor(opus48, "xhigh"))).toEqual(efforts(EFFORT_CHOICES));
        expect(effortTaken(opus48, "xhigh")).toBeNull();
        expect(effortTaken(opus48, "max")).toBe("max");
    });

    it("offer none for a model that takes no effort", () => {
        const haiku45 = entry("claude-haiku-4-5-20251001");
        expect(effortChoicesFor(haiku45, "high")).toEqual([]);
        expect(effortTaken(haiku45, "high")).toBeNull();
        expect(effortTaken(haiku45, null)).toBeNull();
    });
});

describe("modelKept and mindOn", () => {
    it("keep a model the account offers, by its value or the id its alias stands for", () => {
        expect(modelKept(CLAUDE_MODELS, "claude-fable-5-1")).toBe("claude-fable-5-1");
        expect(modelKept(WORK_MODELS, "sonnet")).toBe("sonnet");
        expect(modelKept(CLAUDE_MODELS, "claude-opus-5-5")).toBe("claude-opus-5-5");
        expect(modelKept(WORK_MODELS, "")).toBe("");
    });

    it("drop one the account does not offer for its default", () => {
        // Picked on the main account, then the task is put on work, which has no Fable.
        expect(modelKept(WORK_MODELS, "claude-fable-5-1")).toBe("");
        expect(modelKept(WORK_MODELS, "opus")).toBe("");
    });

    it("keep any model where what the account offers is not known", () => {
        expect(modelKept({ default: null, models: [] }, "claude-fable-5-1")).toBe(
            "claude-fable-5-1",
        );
    });

    it("run a session on the account's default, with its efforts, where the model is dropped", () => {
        expect(mindOn(claude, null, "claude-haiku-4-5-20251001")).toEqual({
            model: "claude-haiku-4-5-20251001",
            takes: entry("claude-haiku-4-5-20251001"),
        });
        expect(mindOn(claude, "work", "claude-fable-5-1")).toEqual({
            model: "",
            takes: WORK_MODELS.default,
        });
        expect(mindOn(claude, "work", "haiku").takes?.name).toBe("Haiku 5.5");
    });
});
