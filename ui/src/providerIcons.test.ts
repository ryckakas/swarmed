import { describe, expect, it } from "vitest";
import { agentName, iconForAgent, iconForKey } from "./providerIcons";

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

    it("stand for the provider each API key is for", () => {
        expect(iconForKey("OPENROUTER_API_KEY").name).toBe("OpenRouter");
        expect(iconForKey("ANTHROPIC_API_KEY").name).toBe("Anthropic");
        expect(iconForKey("GEMINI_API_KEY").name).toBe("Google Gemini");
        expect(iconForKey("SOMETHING_ELSE").name).toBe("Agent");
    });
});

describe("agentName", () => {
    it("names each known agent", () => {
        expect(agentName("claude")).toBe("Claude Code");
        expect(agentName("antigravity")).toBe("Antigravity");
        expect(agentName("grok")).toBe("Grok Build");
    });

    it("calls an agent set up by hand by its id, whatever the id", () => {
        expect(agentName("goose")).toBe("goose");
        // An id that is also a name every object has is still only an id.
        expect(agentName("constructor")).toBe("constructor");
    });
});
