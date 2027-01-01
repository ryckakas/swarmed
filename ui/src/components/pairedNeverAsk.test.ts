import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { newSession } from "../actions";
import { agentNow, newestAgents } from "../agentsNow";
import { api } from "../api";
import { createMockApi, sampleProjects } from "../api/mock";
import { toDevice } from "../api/mockDeviceRule";
import { SAMPLE_UNASKED_AUTO } from "../api/mockRoles";
import type { Settings, Supervision } from "../api/types";
import { CLAUDE } from "../claude";
import { useStore } from "../store";
import { PLAN_TOOL } from "../transcript";
import { ModePicker } from "./ModePicker";
import { NewTask } from "./NewTask";
import { planToggled } from "./options";
import { PermissionPrompt } from "./PermissionPrompt";

// A mode in which the agent asks nothing, in a window elsewhere: it names it as what only the Mac
// sets, and goes on asking where new sessions never ask on the Mac, as the Mac tells it. The window
// is such a one.
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote") };
});

// Read before anything is drawn, as a window does as it opens.
beforeAll(() => newestAgents(api));

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };

/** The names in the picker of a session on `agentId` that is in `value`, its own first. */
function picker(value: Supervision, agentId = "claude"): string[] {
    const html = renderToStaticMarkup(
        createElement(ModePicker, { value, agent: agentNow(agentId), onChange: () => undefined }),
    );
    return namesIn(html);
}

/** What the first icon picker of `html` says it is on, then each choice in it. */
function namesIn(html: string): string[] {
    const from = html.indexOf('aria-label="Supervision: ');
    const [, own = ""] = /aria-label="Supervision: ([^"]*)"/.exec(html) ?? [];
    const list = html.slice(from, html.indexOf("</select>", from));
    return [own, ...[...list.matchAll(/<option[^>]*>([^<]*)</g)].map(([, name = ""]) => name)];
}

const THERE = "Never ask (set only on the Mac)";

describe("the picker of a session whose agent asks nothing", () => {
    const { remote } = api;
    afterEach(() => void Object.assign(api, { remote }));

    it("says in a window elsewhere that it is set only on the Mac", () => {
        const others = ["Ask before commands", "Auto mode", "Plan mode"];
        expect(picker("bypass")).toEqual([THERE, ...others, THERE]);
        expect(picker("ask")).toEqual(["Ask before commands", ...others]);
        const [ask, auto] = ["Ask before commands", "Auto mode (set only on the Mac)"];
        expect(picker("auto", "grok")).toEqual([auto, ask, auto]);
        expect(picker("ask", "grok")).toEqual([ask, ask]);
        expect(picker("auto", "codex")).toEqual(["Auto mode", ask, "Auto mode"]);
    });

    it("names it as ever in the Mac's own", () => {
        Object.assign(api, { remote: undefined });
        const others = ["Ask before commands", "Auto mode", "Plan mode"];
        expect(picker("bypass")).toEqual(["Never ask", ...others, "Never ask"]);
        const [ask, auto] = ["Ask before commands", "Auto mode"];
        expect(picker("auto", "grok")).toEqual([auto, ask, auto]);
    });
});

describe("where new sessions never ask on the Mac", () => {
    let told: Settings;

    beforeEach(async () => {
        const mac = createMockApi();
        await mac.setSettings({ ...(await mac.settings()), default_supervision: "bypass" });
        told = await toDevice(mac).settings();
        Object.assign(initial, { settings: told, projects: sampleProjects() });
    });
    afterEach(() => void Object.assign(initial, before));

    it("New starts asking, and says so before the press", () => {
        const html = renderToStaticMarkup(createElement(NewTask, { projects: initial.projects }));
        const [own, ...choices] = namesIn(html);
        expect(own).toBe("Ask before commands");
        expect(choices).toEqual(["Ask before commands", "Auto mode", "Plan mode"]);
    });

    it("a plan's note says that it goes on asking, as it does once approved from here", () => {
        const plan = { toolName: PLAN_TOOL, input: { plan: "1. Look" }, description: null };
        const prompt = { ...plan, sessionId: 3, requestId: "plan", architect: null };
        const html = renderToStaticMarkup(createElement(PermissionPrompt, prompt));
        expect(html).toContain("plan mode ends: ask before commands.");
        expect(html).not.toContain("never ask");
    });

    it("a plan's note says so too where the agent asks nothing in Auto, the default", () => {
        const usual = { ...told, default_supervision: "auto" as const };
        Object.assign(initial, { settings: usual });
        const note = (sessionId: number) => {
            const plan = { toolName: PLAN_TOOL, input: { plan: "1. Look" }, description: null };
            const prompt = { ...plan, sessionId, requestId: "plan", architect: null };
            const html = renderToStaticMarkup(createElement(PermissionPrompt, prompt));
            return /plan mode ends: ([^.]*)\./.exec(html)?.[1];
        };
        // The sample's on Claude Code, and its on OpenCode.
        expect(note(3)).toBe("auto mode");
        expect(note(SAMPLE_UNASKED_AUTO)).toBe("ask before commands");
    });

    it("a session started without choosing asks for what the Mac takes", async () => {
        const refused = new Error("not started in this test");
        const started = vi.spyOn(api, "sessionNew").mockRejectedValue(refused);
        for (const usual of ["bypass", "auto"] as const) {
            useStore.setState({ settings: { ...told, default_supervision: usual } });
            await newSession("bonsai-lint", "rust-support");
        }
        useStore.setState({ settings: null, problem: null });
        const asked = started.mock.calls.map(([, , setup]) => setup.supervision);
        started.mockRestore();
        expect(asked).toEqual(["ask", "auto"]);
    });

    it("the shortcut out of plan mode asks for what the Mac takes", () => {
        const planning = {
            model: null,
            supervision: "plan" as const,
            effort: null,
            fast: false,
            compact_window: null,
        };
        expect(
            planToggled(planning, agentNow(CLAUDE), told.default_supervision, true).supervision,
        ).toBe("ask");
    });
});
