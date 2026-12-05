import { describe, expect, it } from "vitest";
import { toolIcon } from "./toolIcons";

describe("toolIcon", () => {
    it("knows Claude Code's tools", () => {
        expect(toolIcon("Bash")).toBe("terminal");
        expect(toolIcon("Read")).toBe("read");
        expect(toolIcon("Edit")).toBe("edit");
        expect(toolIcon("MultiEdit")).toBe("edit");
        expect(toolIcon("Write")).toBe("edit");
        expect(toolIcon("Grep")).toBe("search");
        expect(toolIcon("Glob")).toBe("search");
        expect(toolIcon("WebFetch")).toBe("web");
        expect(toolIcon("WebSearch")).toBe("web");
        expect(toolIcon("Task")).toBe("agent");
        expect(toolIcon("Agent")).toBe("agent");
        expect(toolIcon("TodoWrite")).toBe("list");
    });

    it("reads other agents' names by what they say", () => {
        expect(toolIcon("shell")).toBe("terminal");
        expect(toolIcon("exec_command")).toBe("terminal");
        expect(toolIcon("apply_patch")).toBe("edit");
        expect(toolIcon("read_file")).toBe("read");
    });

    it("draws an MCP server's tool as a server's, and anything else as a tool", () => {
        expect(toolIcon("mcp__swarmed__spawn_session")).toBe("server");
        expect(toolIcon("mcp__invoices__chart")).toBe("server");
        expect(toolIcon("Frobnicate")).toBe("tool");
    });
});
