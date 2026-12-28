import { describe, expect, it } from "vitest";
import type { Api } from "./client";
import { createMockApi } from "./mock";
import { NEVER_ASKS_REFUSED, toDevice } from "./mockDeviceRule";
import { SAMPLE_NEVER_ASKS } from "./mockRoles";
import type { SessionSettings, Supervision, TaskStart } from "./types";

const ASKING = 3;
const setup = (supervision: Supervision) => ({
    agent: null,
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
const start = (supervision: Supervision): TaskStart => ({
    branch: null,
    environment: "default",
    account: "default",
    setup: setup(supervision),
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
    });
});
