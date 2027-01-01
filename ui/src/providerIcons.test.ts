import { describe, expect, it } from "vitest";
import claude from "../../crates/core/src/agent/claude.rs?raw";
import agentSetup from "../../crates/core/src/agent_setup.rs?raw";
import agents from "../../crates/core/src/agents.rs?raw";
import { createMockApi } from "./api/mock";
import { CLAUDE } from "./claude";
import { agentName, iconForAgent, iconForKey, knownAgent, knownAgents } from "./providerIcons";

describe("provider marks", () => {
    it("stand for the provider behind each agent", () => {
        expect(iconForAgent("claude").name).toBe("Claude");
        expect(iconForAgent("codex").name).toBe("OpenAI");
        expect(iconForAgent("opencode").name).toBe("OpenCode");
        expect(iconForAgent("antigravity").name).toBe("Google Gemini");
        // An agent the user set up by hand still gets a mark, a plain one.
        expect(iconForAgent("goose").name).toBe("Agent");
        expect(iconForAgent("goose").path).not.toBe("");
    });

    it("give Grok Build the plain ring, as Simple Icons has no xAI mark yet", () => {
        expect(iconForAgent("grok")).toEqual(iconForAgent("goose"));
    });

    it("give Cursor the plain ring", () => {
        expect(iconForAgent("cursor")).toEqual(iconForAgent("goose"));
    });

    it("stand for the provider each API key is for", () => {
        expect(iconForKey("OPENROUTER_API_KEY").name).toBe("OpenRouter");
        expect(iconForKey("ANTHROPIC_API_KEY").name).toBe("Anthropic");
        expect(iconForKey("GEMINI_API_KEY").name).toBe("Google Gemini");
        expect(iconForKey("CURSOR_API_KEY")).toEqual(iconForAgent("cursor"));
        expect(iconForKey("SOMETHING_ELSE").name).toBe("Agent");
    });
});

describe("agentName", () => {
    it("names each known agent", () => {
        expect(agentName("claude")).toBe("Claude Code");
        expect(agentName("antigravity")).toBe("Antigravity");
        expect(agentName("grok")).toBe("Grok Build");
        expect(agentName("cursor")).toBe("Cursor");
    });

    it("calls an agent set up by hand by its id, whatever the id", () => {
        expect(agentName("goose")).toBe("goose");
        // An id that is also a name every object has is still only an id.
        expect(agentName("constructor")).toBe("constructor");
    });
});

/** The one match of `pattern` in `source`, by its groups; fails where there is none. */
function read(source: string, pattern: RegExp, what: string): string[] {
    const found = pattern.exec(source);
    if (found === null) {
        throw new Error(`the core's ${what} is not written as this test reads it`);
    }
    return found.slice(1);
}

const [kept = ""] = read(
    claude,
    /^pub\(crate\) const KEPT_FROM_CLAUDE: &\[&str\] = &(\[.*\]);$/m,
    "KEPT_FROM_CLAUDE",
);

/** What a value of the core's table is as a front end is told it. */
const TOLD: Record<string, unknown> = {
    true: true,
    false: false,
    "&[]": [],
    KEPT_FROM_CLAUDE: JSON.parse(kept),
    "InAuto::Asks": "asks",
    "InAuto::AsksNothing": "asks_nothing",
};

/** The fields written in a `Capabilities { … }` of the core, over `rest` where it names that. */
function capabilities(written: string, rest: object): object {
    const told: Record<string, unknown> = {};
    const lines = written.split("\n").map((line) => line.trim());
    for (const line of lines.filter((one) => one !== "" && !one.startsWith("//"))) {
        if (line === "..Capabilities::NONE") {
            Object.assign(told, { ...rest, ...told });
            continue;
        }
        const [field = "", value = ""] = read(line, /^(\w+): (.+),$/, `line "${line}"`);
        if (!Object.hasOwn(TOLD, value)) {
            throw new Error(`this test does not know the core's ${value}, of ${field}`);
        }
        told[field] = TOLD[value];
    }
    return told;
}

const [none = ""] = read(
    agents,
    /^ {4}pub\(crate\) const NONE: Self = Self \{\n([\s\S]*?)^ {4}\};$/m,
    "Capabilities::NONE",
);
/** What an agent can do that the user set up by hand. */
const NONE = capabilities(none, {});

/** Each entry of the core's table of known agents: its id, its name and what it can do. */
function coreAgents() {
    const [table = ""] = read(
        agentSetup,
        /^pub\(crate\) const KNOWN: &\[Known\] = &\[\n([\s\S]*?)^\];$/m,
        "table of known agents",
    );
    return table
        .split(/^ {4}Known \{\n/m)
        .slice(1)
        .map((entry) => {
            const [id = ""] = read(entry, /^ {8}id: (CLAUDE|"[a-z]+"),$/m, "id of an agent");
            const [name = ""] = read(entry, /^ {8}name: "(.+)",$/m, `name of ${id}`);
            const [can = ""] = read(
                entry,
                /^ {8}capabilities: Capabilities \{\n([\s\S]*?)^ {8}\},$/m,
                `capabilities of ${id}`,
            );
            return {
                id: id === "CLAUDE" ? CLAUDE : id.replaceAll('"', ""),
                name,
                capabilities: capabilities(can, NONE),
            };
        });
}

describe("the agents the core can install", () => {
    const core = coreAgents();
    const ids = core.map(({ id }) => id);

    it("are all known here, each by the core's name for it and with a mark, and no other is", () => {
        expect(core.length).toBeGreaterThan(5);
        expect(knownAgents().toSorted()).toEqual(ids.toSorted());
        for (const { id, name } of core) {
            expect({ id, ...knownAgent(id) }).toEqual({ id, name, icon: expect.any(String) });
        }
        expect(knownAgent("goose")).toBeUndefined();
    });

    it("can do in the sample what the core's table says, and any other agent nothing", async () => {
        const sample = (await createMockApi().agents()).map((agent) => ({
            id: agent.id,
            capabilities: agent.capabilities,
        }));
        const known = sample.filter(({ id }) => ids.includes(id));
        expect(known.toSorted(byId)).toStrictEqual(
            core
                .map((agent) => ({ id: agent.id, capabilities: agent.capabilities }))
                .toSorted(byId),
        );
        const others = sample.filter(({ id }) => !ids.includes(id));
        expect(others.map(({ id }) => id)).toEqual(["goose", "qwen", "kimi"]);
        for (const agent of others) {
            expect(agent).toStrictEqual({ id: agent.id, capabilities: NONE });
        }
    });
});

const byId = (one: { id: string }, other: { id: string }) => one.id.localeCompare(other.id);
