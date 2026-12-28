import { describe, expect, it } from "vitest";
import type { Api } from "./client";
import { createMockApi } from "./mock";
import { toDevice, unaskedRefused } from "./mockDeviceRule";
import { SAMPLE_NEVER_ASKS, SAMPLE_UNASKED_AUTO } from "./mockRoles";
import type { SessionSettings, Supervision, TaskStart } from "./types";

const ASKING = 3;
const NEVER_ASKS_REFUSED = unaskedRefused("claude", "bypass");
const setup = (supervision: Supervision, agent: string | null = null) => ({
    agent,
    model: null,
    supervision,
    effort: null,
});
const how = (supervision: Supervision, model: string | null = null): SessionSettings => ({
    model,
    supervision,
    effort: null,
    fast: false,
    compact_window: null,
});
const start = (supervision: Supervision, agent: string | null = null): TaskStart => ({
    branch: null,
    environment: "default",
    account: "default",
    setup: setup(supervision, agent),
    title: null,
    prompt: "hello",
    files: [],
    sessions: [],
    github: [],
    images: [],
    issue: null,
    tracker_issue: null,
    pull: null,
});
const inIt = async (api: Api, id: number) =>
    (await api.overview())
        .flatMap((project) => project.tasks)
        .flatMap((task) => task.sessions)
        .find((session) => session.id === id)?.supervision;

describe("what the sample's Mac refuses a paired device", () => {
    it("starts no session that never asks, and makes nothing", async () => {
        const api = createMockApi("?remote");
        const before = await api.overview();
        const task = "invoice-export";
        await expect(api.sessionNew("storefront", task, setup("bypass"))).rejects.toBe(
            NEVER_ASKS_REFUSED,
        );
        await expect(api.taskStart("storefront", "two", start("bypass"))).rejects.toBe(
            NEVER_ASKS_REFUSED,
        );
        expect(await api.overview()).toEqual(before);
        const made = await api.sessionNew("storefront", task, setup("auto"));
        expect(made.supervision).toBe("auto");
    });

    it("keeps a session in it that is, until it is taken out", async () => {
        const api = createMockApi("?remote");
        await expect(api.sessionConfigure(ASKING, how("bypass", "opus"))).rejects.toBe(
            NEVER_ASKS_REFUSED,
        );
        expect(await inIt(api, ASKING)).toBe("ask");

        const id = SAMPLE_NEVER_ASKS;
        const changed = await api.sessionConfigure(id, how("bypass", "opus"));
        expect([changed.supervision, changed.model]).toEqual(["bypass", "opus"]);
        await api.sessionConfigure(id, how("ask", "opus"));
        await expect(api.sessionConfigure(id, how("bypass", "opus"))).rejects.toBe(
            NEVER_ASKS_REFUSED,
        );
        expect(await inIt(api, id)).toBe("ask");
    });

    it("starts none in Auto on an agent that asks nothing in it, and puts none back", async () => {
        const api = createMockApi("?remote");
        const task = "invoice-export";
        for (const agent of ["opencode", "goose"]) {
            const said = unaskedRefused(agent, "auto");
            await expect(api.sessionNew("storefront", task, setup("auto", agent))).rejects.toBe(
                said,
            );
            await expect(api.taskStart("storefront", "two", start("auto", agent))).rejects.toBe(
                said,
            );
        }
        const made = await api.sessionNew("storefront", task, setup("auto", "codex"));
        expect(made.supervision).toBe("auto");

        const id = SAMPLE_UNASKED_AUTO;
        expect((await api.sessionConfigure(id, how("auto", "x"))).supervision).toBe("auto");
        // Not from one such mode to the other either.
        await expect(api.sessionConfigure(id, how("bypass"))).rejects.toBe(
            unaskedRefused("opencode", "bypass"),
        );
        await api.sessionConfigure(id, how("ask"));
        await expect(api.sessionConfigure(id, how("auto"))).rejects.toBe(
            unaskedRefused("opencode", "auto"),
        );
        expect(await inIt(api, id)).toBe("ask");
    });

    it("says which agent and which mode, as the core does", () => {
        expect(unaskedRefused("grok", "auto")).toBe(
            '"Auto mode" (`auto`), in which Grok Build asks nothing, can be chosen only on the Mac itself: nothing was changed',
        );
    });

    it("tells it that new sessions start asking where they never ask on the Mac", async () => {
        const mac = createMockApi();
        const settings = await mac.settings();
        for (const [usual, told] of [
            ["bypass", "ask"],
            ["ask", "ask"],
            ["auto", "auto"],
            ["plan", "plan"],
        ] as const) {
            await mac.setSettings({ ...settings, default_supervision: usual });
            expect((await toDevice(mac).settings()).default_supervision).toBe(told);
            expect((await mac.settings()).default_supervision).toBe(usual);
        }
    });

    it("refuses none of it in the Mac's own window", async () => {
        const mac = createMockApi();
        const made = await mac.sessionNew("storefront", "invoice-export", setup("bypass"));
        expect(made.supervision).toBe("bypass");
        expect((await mac.sessionConfigure(ASKING, how("bypass"))).supervision).toBe("bypass");
        const auto = await mac.sessionNew(
            "storefront",
            "invoice-export",
            setup("auto", "opencode"),
        );
        expect(auto.supervision).toBe("auto");
    });
});
