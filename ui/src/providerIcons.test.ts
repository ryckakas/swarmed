import { describe, expect, it } from "vitest";
import agentSetup from "../../crates/core/src/agent_setup.rs?raw";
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

describe("knownAgent", () => {
    it("knows Cursor takes an effort, a fast mode and plan mode, and no compact window", () => {
        expect(knownAgent("cursor")).toEqual({
            name: "Cursor",
            icon: "other",
            effort: true,
            fast: true,
            plan: true,
            asksInAuto: true,
            compactWindow: false,
        });
    });

    it("has every agent the core can install, each marked as there", () => {
        // Each entry of the core's table: its id, and the two marks this one mirrors.
        const entry =
            /^ {4}Known \{\n {8}id: (CLAUDE|"[a-z]+"),$[\s\S]*?^ {8}plans: (true|false),$[\s\S]*?^ {8}in_auto: InAuto::(Asks|AsksNothing),$/gm;
        const [, table = ""] = agentSetup.split("const KNOWN: &[Known] = &[\n");
        const [entries = ""] = table.split("\n];");
        const core = [...entries.matchAll(entry)].map(([, id = "", plans, asks]) => ({
            id: id === "CLAUDE" ? "claude" : id.replaceAll('"', ""),
            plan: plans === "true",
            asksInAuto: asks === "Asks",
        }));
        expect(core).toHaveLength(entries.split("    Known {\n").length - 1);
        expect(core.length).toBeGreaterThan(5);
        for (const { id, ...marks } of core) {
            expect({ id, ...knownAgent(id) }).toMatchObject({ id, ...marks });
        }
        const ids = core.map(({ id }) => id);
        expect(knownAgents().toSorted()).toEqual(ids.toSorted());
    });

    it("gives a compact window to Claude Code alone", () => {
        const ids = ["claude", "codex", "opencode", "antigravity", "grok", "cursor"];
        expect(ids.filter((id) => knownAgent(id)?.compactWindow)).toEqual(["claude"]);
        expect(knownAgent("goose")).toBeUndefined();
    });

    it("gives plan mode only to the agents that ask for their plan to be approved", () => {
        const planning = ["claude", "codex", "opencode", "antigravity", "grok", "cursor"].filter(
            (id) => knownAgent(id)?.plan,
        );
        expect(planning).toEqual(["claude", "cursor"]);
    });
});
