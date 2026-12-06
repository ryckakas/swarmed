// The sample's agents beyond Claude Code, Codex and OpenCode, so that a list of every agent
// with each of its models is long enough to search ("Also run on…" on the new-task screen):
// Cursor, set up as Settings shows it, and three set up by hand in `agents.toml`, one of them
// with hundreds of models from OpenRouter. Some model names are offered by two agents, to tell
// them apart by agent.

import type { AgentInfo } from "./types";

/** Cursor's models: dozens, enough for its list in the settings to start folded. */
export const CURSOR_MODELS = [
    "auto",
    "opus",
    "sonnet",
    "grok-4.7",
    "grok-4.7-fast",
    "gpt-6.2-sol",
    "gpt-6.2-astra",
    "gpt-6.1-sol",
    "gemini-3.8-pro",
    "gemini-3.8-flash",
    "composer-2",
    "deepseek-v4.1",
    "kimi-k3",
    "qwen-4-coder",
];

/** Makers on OpenRouter and the name their models go by. */
const MAKERS: [maker: string, family: string][] = [
    ["openai", "gpt"],
    ["anthropic", "claude"],
    ["google", "gemini"],
    ["x-ai", "grok"],
    ["deepseek", "deepseek"],
    ["moonshotai", "kimi"],
    ["qwen", "qwen"],
    ["mistralai", "mistral"],
    ["meta-llama", "llama"],
    ["z-ai", "glm"],
    ["minimax", "minimax"],
    ["cohere", "command"],
];

/** Each maker's versions, newest first, and the sizes of each. */
const VERSIONS = ["5", "4.5", "4.1", "4", "3.5", "3"];
const SIZES = ["", "-mini", "-pro", "-flash"];

/** Every model the sample's OpenRouter offers: 288 of them, the newest first. */
const OPENROUTER_MODELS = MAKERS.flatMap(([maker, family]) =>
    VERSIONS.flatMap((version) =>
        SIZES.map((size) => `openrouter/${maker}/${family}-${version}${size}`),
    ),
);

/** An agent with no usage reader, which neither hears mid-turn nor sends to the background. */
function plainAgent(id: string, name: string, models: string[], default_model: string | null) {
    return {
        id,
        name,
        models,
        default_model,
        hears_mid_turn: false,
        sends_to_background: false,
        usage: null,
    } satisfies AgentInfo;
}

/** The sample's other agents, after Claude Code, Codex and OpenCode. */
export const MORE_AGENTS: AgentInfo[] = [
    plainAgent("cursor", "Cursor", CURSOR_MODELS, null),
    // Picked from OpenRouter: Swarmed runs it on the first of its models unless told otherwise.
    plainAgent("goose", "Goose", OPENROUTER_MODELS, OPENROUTER_MODELS[0] ?? null),
    plainAgent("qwen", "Qwen Code", ["qwen-4-coder", "qwen-4-coder-flash", "qwen-4-max"], null),
    plainAgent("kimi", "Kimi CLI", ["kimi-k3", "kimi-k3-thinking"], null),
];
