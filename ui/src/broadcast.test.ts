import { describe, expect, it } from "vitest";
import type { AgentInfo, FileChange } from "./api/types";
import {
    compared,
    taskNames,
    totals,
    variantChoices,
    variantFrom,
    variantKey,
    variantLabel,
} from "./broadcast";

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
    });

    it("uses each agent's title and asks once per agent, across conversation models", async () => {
        const asked: string[] = [];
        const variants = [
            { agent: "codex", model: "conversation-only" },
            { agent: "codex", model: "" },
            { agent: "custom", model: "" },
            { agent: "claude", model: "sonnet" },
        ];
        const names = await taskNames(
            "claude",
            variants,
            "fix-login",
            ["repair-codex"],
            async (id) => {
                asked.push(id);
                if (id === "custom") {
                    throw new Error("unavailable");
                }
                return id === "claude"
                    ? { name: "login-loop", title: "Login loop" }
                    : { name: "repair", title: "Repair redirect" };
            },
        );
        expect(asked).toEqual(["claude", "codex", "custom"]);
        expect(names.name).toBe("login-loop");
        expect(names.title).toBe("Login loop");
        expect(names.others.map(({ name, title }) => [name, title])).toEqual([
            ["repair-codex-2", "Repair redirect"],
            ["repair-codex-3", "Repair redirect"],
            ["fix-login-custom", null],
            ["login-loop-claude", "Login loop"],
        ]);
    });
    it("keeps the numbered prompt fallback for the first task and its variants", async () => {
        const names = await taskNames(
            "codex",
            [{ agent: "claude", model: "" }],
            "fix-login",
            ["fix-login", "fix-login-2-claude"],
            async () => null,
        );
        expect(names.name).toBe("fix-login-2");
        expect(names.title).toBeNull();
        expect(names.others[0]).toMatchObject({ name: "fix-login-2-claude-2", title: null });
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
