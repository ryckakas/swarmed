// The sample's agents beyond Codex and OpenCode, so that a list of every agent with each of
// its models is long enough to search ("Also run on…" on the new-task screen): Claude Code with
// its models per account, Antigravity, Grok Build and Cursor, set up as Settings shows them, and
// three set up by hand in `agents.toml`, one of them with hundreds of models from OpenRouter. Some
// model names are offered by two agents, to tell them apart by agent.
//
// Claude Code's models (`MockClaudeModels`), as the core keeps them per account
// (`claude_models.rs`): the main account's as Claude Code 2.1.348 lists them, its aliases and
// then six pinned versions, Haiku 4.5 taking no effort and Opus 4.8 no extra high; `work`'s
// shorter, as an organisation's `availableModels` would cut it; `side`'s, and any account added,
// not read yet, so the four aliases stand in. Reading one again takes a second and a half; an
// account not read before then lists the main account's. Once an update by itself had them read
// again (`mockUpkeep.ts`), the main account's hold one alias more.

import type { AgentInfo, Capabilities, Effort, ModelInfo, ModelList, UsageShown } from "./types";

/** What an agent can do of which nothing is known, as one set up by hand. */
const NOTHING_KNOWN: Capabilities = {
    hears_mid_turn: false,
    sends_to_background: false,
    remote_control: false,
    resumes_at_message: false,
    judges_in_auto: false,
    own_sign_in: false,
    opening_takes_command: false,
    never_given: [],
    plans: false,
    in_auto: "asks_nothing",
    effort: false,
    fast: false,
    compact_window: false,
    reports_servers: false,
    answers_to_own_skills: false,
    plain_server_name: false,
};

/** What each known agent can do, as the core's table has it (`agent_setup.rs`). */
const CAPABILITIES: Record<string, Capabilities> = {
    claude: {
        hears_mid_turn: true,
        sends_to_background: true,
        remote_control: true,
        resumes_at_message: true,
        judges_in_auto: true,
        own_sign_in: true,
        opening_takes_command: true,
        never_given: ["ANTHROPIC_", "CLAUDE"],
        plans: true,
        in_auto: "asks",
        effort: true,
        fast: false,
        compact_window: true,
        reports_servers: true,
        answers_to_own_skills: true,
        plain_server_name: true,
    },
    codex: { ...NOTHING_KNOWN, in_auto: "asks", effort: true, fast: true },
    antigravity: { ...NOTHING_KNOWN, effort: true },
    grok: { ...NOTHING_KNOWN, effort: true },
    cursor: { ...NOTHING_KNOWN, plans: true, in_auto: "asks", effort: true, fast: true },
};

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

export const ANTIGRAVITY_MODELS = ["gemini-3.8-pro", "gemini-3.8-flash"];

export const GROK_MODELS = ["grok-4.7", "grok-4.7-fast"];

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

/** A model of an agent that names its models by their values alone, as `agents.toml` lists them. */
export function plainModel(value: string): ModelInfo {
    return { value, name: value, description: null, resolved: null, pinned: false, efforts: null };
}

/** An agent with no usage reader, which can do what the core says of its id. */
export function plainAgent(
    id: string,
    name: string,
    models: string[],
    default_model: string | null,
): AgentInfo {
    return {
        id,
        name,
        models: models.map(plainModel),
        default_model,
        model_default: null,
        account_models: {},
        capabilities: CAPABILITIES[id] ?? NOTHING_KNOWN,
        usage: null,
    };
}

/** Every effort, for a model that takes them all. */
const EVERY_EFFORT: Effort[] = ["low", "medium", "high", "xhigh", "max"];

/** One of Claude Code's aliases: named as the version it stands for now, `resolved`. */
function alias(value: string, name: string, resolved: string, description: string): ModelInfo {
    return { value, name, description, resolved, pinned: false, efforts: EVERY_EFFORT };
}

/** One of Claude Code's pinned versions, by its full id, which is what it resolves to. */
function pinned(value: string, name: string, description: string, efforts = EVERY_EFFORT) {
    return { value, name, description, resolved: value, pinned: true, efforts } satisfies ModelInfo;
}

const OPUS = alias(
    "opus",
    "Opus 5.5",
    "claude-opus-5-5",
    "Opus 5.5 · Most capable for complex work",
);
const SONNET = alias(
    "sonnet",
    "Sonnet 5.5",
    "claude-sonnet-5-5",
    "Sonnet 5.5 · Best for everyday tasks",
);
const HAIKU = alias(
    "haiku",
    "Haiku 5.5",
    "claude-haiku-5-5",
    "Haiku 5.5 · Fastest for quick answers",
);
const SONNET_5 = pinned("claude-sonnet-5", "Sonnet 5", "Sonnet 5 · The Sonnet before 5.5");
const HAIKU_4_5 = pinned(
    "claude-haiku-4-5-20251001",
    "Haiku 4.5",
    "Haiku 4.5 · Quick and cheap, thinks at one effort",
    [],
);

/** Claude Code's `default` entry, which "Default model" runs on. */
function defaultEntry(runsOn: ModelInfo): ModelInfo {
    return { ...runsOn, value: "default", name: "Default (recommended)", pinned: false };
}

/** The main account's models, as Claude Code 2.1.348 lists them. */
export const CLAUDE_MODELS: ModelList = {
    default: defaultEntry(OPUS),
    models: [
        OPUS,
        alias(
            "fable",
            "Fable 5.2",
            "claude-fable-5-2",
            "Fable 5.2 · Newest, for long agentic work",
        ),
        SONNET,
        HAIKU,
        pinned("claude-fable-5-1", "Fable 5.1", "Fable 5.1 · The Fable before 5.2"),
        pinned("claude-fable-5", "Fable 5", "Fable 5 · The first Fable"),
        pinned("claude-opus-5", "Opus 5", "Opus 5 · The Opus before 5.5"),
        pinned("claude-opus-4-8", "Opus 4.8", "Opus 4.8 · Older, with no extra high effort", [
            "low",
            "medium",
            "high",
            "max",
        ]),
        SONNET_5,
        HAIKU_4_5,
    ],
};

/** The main account's models once they were read by themselves: one is new among the aliases. */
export const NEWER_CLAUDE_MODELS: ModelList = {
    ...CLAUDE_MODELS,
    models: CLAUDE_MODELS.models.toSpliced(
        1,
        0,
        alias(
            "opusplan",
            "Opus Plan",
            "claude-opus-5-5",
            "Opus 5.5 in plan mode, else Sonnet 5.5 · New",
        ),
    ),
};

/** `work`'s models, as an organisation's `availableModels` cuts the list: Sonnet and Haiku. */
export const WORK_MODELS: ModelList = {
    default: defaultEntry(SONNET),
    models: [SONNET, HAIKU, SONNET_5, HAIKU_4_5],
};

/** What an account whose models were never read offers: the four aliases, as the core has them. */
export const FALLBACK_MODELS: ModelList = {
    default: null,
    models: [
        ["opus", "Opus"],
        ["sonnet", "Sonnet"],
        ["haiku", "Haiku"],
        ["fable", "Fable"],
    ].map(([value = "", name = ""]) => ({ ...plainModel(value), name })),
};

/** Claude Code's models per account, as the sample's core keeps them. */
export class MockClaudeModels {
    private readonly read = new Map<string, ModelList>([["work", WORK_MODELS]]);
    private main = CLAUDE_MODELS;

    /** The models of agent `id` were read by themselves: Claude Code's hold a new one then. */
    readByItself(id: string) {
        if (id === "claude") {
            this.main = NEWER_CLAUDE_MODELS;
        }
    }

    /** What `account` offers (`null`: the main account): its list once read, else the aliases. */
    of(account: string | null): ModelList {
        return account === null ? this.main : (this.read.get(account) ?? FALLBACK_MODELS);
    }

    /**
     * Asks Claude Code again for `account`'s models, a second and a half: those read before
     * stay as they were, and an account not read before lists the main account's, as one
     * signed in to the same plan would.
     */
    async refresh(account: string | null): Promise<ModelList> {
        await new Promise((resolve) => setTimeout(resolve, 1500));
        if (account !== null && !this.read.has(account)) {
            this.read.set(account, this.main);
        }
        return this.of(account);
    }

    /** Claude Code as the agents list has it, with the models of each of `accounts`. */
    agent(accounts: string[], usage: UsageShown): AgentInfo {
        return {
            ...plainAgent("claude", "Claude Code", [], null),
            models: this.main.models,
            model_default: this.main.default,
            account_models: Object.fromEntries(accounts.map((name) => [name, this.of(name)])),
            usage,
        };
    }
}

/** The sample's other agents, after Claude Code, Codex and OpenCode. */
export const MORE_AGENTS: AgentInfo[] = [
    plainAgent("antigravity", "Antigravity", ANTIGRAVITY_MODELS, null),
    plainAgent("grok", "Grok Build", GROK_MODELS, null),
    plainAgent("cursor", "Cursor", CURSOR_MODELS, null),
    // Picked from OpenRouter: Swarmed runs it on the first of its models unless told otherwise.
    plainAgent("goose", "Goose", OPENROUTER_MODELS, OPENROUTER_MODELS[0] ?? null),
    plainAgent("qwen", "Qwen Code", ["qwen-4-coder", "qwen-4-coder-flash", "qwen-4-max"], null),
    plainAgent("kimi", "Kimi CLI", ["kimi-k3", "kimi-k3-thinking"], null),
];
