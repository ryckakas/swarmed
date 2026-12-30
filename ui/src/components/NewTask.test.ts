import { createElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerGone, AnswerLost, NotSent } from "../api/client";
import { sampleProjects } from "../api/mock";
import { plainModel } from "../api/mockAgents";
import type { AgentInfo, ModelInfo, SessionEvent, TaskStarted } from "../api/types";
import type { Choice } from "../autocomplete";
import { NO_DRAFT } from "../sending";
import { connect, useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { losing } from "../testLost";
import { capitalized, wordsFor } from "../wording";
import { NewTask } from "./NewTask";
import type { PickerProps } from "./Picker";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

// Of the box only what stands in it is drawn, and of a list to choose from nothing: what each is
// handed is what a press on it does.
const box = vi.hoisted(() => ({
    send: () => {},
    alsoRunOn: (_key: string) => {},
    runOn: null as ((agent: string) => void) | null,
    models: null as ModelMenu | null,
}));
vi.mock("./ComposerBox", () => ({
    ComposerBox: ({ onSend, children }: { onSend: () => void; children: ReactNode }) => {
        box.send = onSend;
        return children;
    },
}));
interface ModelMenu {
    label: string;
    value: string;
    choices: Choice[];
    onChange(value: string): void;
}
vi.mock("./Autocomplete", () => ({
    Autocomplete: (menu: ModelMenu) => {
        if (menu.label.startsWith("Also run on")) {
            box.alsoRunOn = menu.onChange;
        }
        if (menu.label === MODEL) {
            box.models = menu;
        }
        return null;
    },
}));
vi.mock("./Picker", async (original) => ({
    ...(await original<typeof import("./Picker")>()),
    Picker: ({ options, onChange }: PickerProps) => {
        if (options.some(([value]) => value === "opencode")) {
            box.runOn = onChange;
        }
        return null;
    },
}));

const [shop] = sampleProjects().filter(({ chats, group }) => !(chats || group));
if (!shop) {
    throw new Error("the sample has no repository");
}
const HOME = shop.name;
/** What the menu of models is called in the style the app starts in. */
const MODEL = capitalized(wordsFor(undefined).terms.model);

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const store = () => useStore.getState();
const typed = () => store().newTaskDrafts[HOME]?.text;

/** Types `text` for a new task of the repository, and gives the page it is typed in. */
function typing(text: string) {
    const holds = {
        projects: sampleProjects(),
        draftProject: HOME,
        newTaskDrafts: { [HOME]: { ...NO_DRAFT, text } },
    };
    useStore.setState({ ...holds, creating: {}, problem: null });
    Object.assign(initial, holds);
    const page = createElement(NewTask, { projects: holds.projects });
    drawnAgain(page);
    return page;
}

/** Has `page` run its task on `others` too, and presses Send. */
async function sentFrom(page: ReturnType<typeof typing>, others: string[]) {
    for (const other of others) {
        box.alsoRunOn(other);
        drawnAgain(page);
    }
    box.send();
    await vi.waitFor(() => expect(store().creating[HOME]).toBeUndefined());
}

/** Types `text` for a new task of the repository, to be run on `others` too, and presses Send. */
async function sent(text: string, others: string[] = []) {
    await sentFrom(typing(text), others);
}

describe("New task", () => {
    beforeEach(() => {
        vi.spyOn(api, "taskNameFor").mockResolvedValue({ name: "tax", title: "Tax" });
        vi.spyOn(api, "overview").mockResolvedValue(sampleProjects());
    });
    afterEach(() => {
        forgotten();
        delete api.remote;
        Object.assign(initial, before);
        vi.restoreAllMocks();
    });

    it("is empty once the task is there", async () => {
        const made = { session: { id: 3 } } as TaskStarted;
        const start = vi.spyOn(api, "taskStart").mockResolvedValue(made);
        await sent("Show the tax");
        expect(start).toHaveBeenCalledOnce();
        expect(typed()).toBeUndefined();
    });

    it.each([
        ["did not get it", new NotSent()],
        ["did not say whether it got it", new AnswerLost()],
        ["got it, and may have refused it", new AnswerGone()],
    ])("keeps what was typed where the Mac %s, says so and reads the tree", async (_, error) => {
        const start = vi.spyOn(api, "taskStart").mockRejectedValue(error);
        await sent("Show the tax");
        expect(start).toHaveBeenCalledOnce();
        expect(typed()).toBe("Show the tax");
        expect(store().problem).toBe(String(error));
        expect(api.overview).toHaveBeenCalled();
    });

    it("offers a new model as it is read in the background, and keeps the one chosen", async () => {
        const all = await api.agents();
        // The repository's tasks run on `work`, whose models are listed.
        const withOne = (added: ModelInfo): AgentInfo[] =>
            all.map((agent) => {
                const work = agent.account_models.work ?? { default: null, models: [] };
                const models = [added, ...work.models];
                return { ...agent, account_models: { work: { ...work, models } } };
            });
        const offered = () => box.models?.choices.map(({ value }) => value);
        const read = vi.spyOn(api, "agents").mockResolvedValue(all);
        let hear = (_event: SessionEvent) => {};
        vi.spyOn(api, "onSessionEvent").mockImplementation(async (listener) => {
            hear = listener;
            return () => {};
        });
        const disconnect = connect(api);
        const page = typing("Show the tax");
        await vi.waitFor(() => {
            drawnAgain(page);
            expect(offered()).toContain("sonnet");
        });
        box.models?.onChange("sonnet");
        drawnAgain(page);
        expect(box.models?.value).toBe("sonnet");
        expect(offered()).not.toContain("newest");

        read.mockResolvedValue(withOne(plainModel("newest")));
        hear({ session_id: 0, event: { type: "config_changed", kind: "models" } } as SessionEvent);
        initial.agentsVersion = store().agentsVersion;
        await vi.waitFor(() => {
            drawnAgain(page);
            expect(offered()).toContain("newest");
        });
        expect(box.models?.value).toBe("sonnet");
        disconnect();
    });

    describe("on more than one agent", () => {
        const OTHERS = ["codex\n", "claude\nsonnet"];

        it("starts one for each", async () => {
            const made = { session: { id: 3 } } as TaskStarted;
            const start = vi.spyOn(api, "taskStart").mockResolvedValue(made);
            await sent("Show the tax", OTHERS);
            await vi.waitFor(() => expect(start).toHaveBeenCalledTimes(3));
            expect(store().problem).toBeNull();
        });

        it("starts the first alone where that is found out late, and says so", async () => {
            const { remote, call } = losing();
            api.remote = Object.assign(remote, { offers: () => true });
            const first = call<TaskStarted>();
            const start = vi.spyOn(api, "taskStart").mockReturnValue(first.answer);
            const all = sent("Show the tax", OTHERS);
            await vi.waitFor(() => expect(start).toHaveBeenCalled());
            first.lose();
            first.give({ session: { id: 3 } } as TaskStarted);
            await all;
            await vi.waitFor(() => expect(store().problem).not.toBeNull());
            expect(store().problem).toBe("Only the first was started: the others would be late.");
            expect(start).toHaveBeenCalledOnce();
            expect(typed()).toBeUndefined();
        });
    });

    describe("in Auto, on agents of which some ask nothing in it", () => {
        const OTHERS = ["claude\n", "codex\n", "grok\n"];
        /** The mode the page says it starts in, on the agent chosen. */
        const said = (html: string) => /aria-label="Supervision: ([^"]*)"/.exec(html)?.[1];

        /** The mode said and the one sent for each agent, with the first chosen in the menu. */
        async function started(first: string) {
            const made = { session: { id: 3 } } as TaskStarted;
            const start = vi.spyOn(api, "taskStart").mockResolvedValue(made);
            const page = typing("Show the tax");
            await vi.waitFor(() => {
                drawnAgain(page);
                expect(box.runOn).not.toBeNull();
            });
            box.runOn?.(first);
            const mode = said(drawnAgain(page));
            await sentFrom(page, OTHERS);
            await vi.waitFor(() => expect(start).toHaveBeenCalledTimes(OTHERS.length + 1));
            const setups = start.mock.calls.map(([, , { setup }]) => setup);
            return { mode, sent: setups.map(({ agent, supervision }) => [agent, supervision]) };
        }

        it("has each ask from elsewhere that would not, and no other", async () => {
            api.remote = Object.assign(losing().remote, { offers: () => true });
            expect(await started("opencode")).toEqual({
                mode: "Ask before commands",
                sent: [
                    ["opencode", "ask"],
                    [null, "auto"],
                    ["codex", "auto"],
                    ["grok", "ask"],
                ],
            });
        });

        it("starts each in Auto from the Mac's own window", async () => {
            const { mode, sent: setups } = await started("opencode");
            expect(mode).toBe("Auto mode");
            expect(setups.map(([, supervision]) => supervision)).toEqual(Array(4).fill("auto"));
        });
    });
});
