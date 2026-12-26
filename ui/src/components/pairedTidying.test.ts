import { createElement, isValidElement, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { AnswerLost, LINK_UP } from "../api/client";
import { sampleProjects } from "../api/mock";
import type { Project, Task } from "../api/types";
import { helpersClosedSaid, runningHeading, runningRows } from "../closing";
import { groupPutAwaySaid, groupTaskOf, memberOfSaid } from "../groups";
import { pullsOf } from "../pulls";
import { ON_THE_MAC_TITLE } from "../remoteAccess";
import { useStore } from "../store";
import { wordsFor } from "../wording";
import { CloseSessionDialog } from "./CloseSessionDialog";
import { RunningSessions } from "./CloseWorkers";
import { HostAway, WHEN_REACHED } from "./NeedsHost";
import { PutAwayAsk, PutAwayButton, usePutAway } from "./PutAway";
import { SetupPanel } from "./SetupPanel";
import { TaskPanel } from "./TaskPanel";
import { Touch } from "./touch";

// The window is one in a browser elsewhere, paired with the Mac.
vi.mock("../api", async () => {
    const { createMockApi } = await import("../api/mock");
    return { api: createMockApi("?remote") };
});

// What was drawn that needs the Mac, so that a test without a page can press it.
const needsHost = vi.hoisted(() => ({ drawn: [] as unknown[] }));
vi.mock("./NeedsHost", async (importOriginal) => {
    const real = await importOriginal<typeof import("./NeedsHost")>();
    return {
        ...real,
        NeedsHost: ({ children }: { children: ReactNode }) => {
            needsHost.drawn.push(children);
            return createElement(real.NeedsHost, null, children);
        },
    };
});

// A store drawn on the server is its initial state.
const initial = useStore.getInitialState();
const before = { ...initial };
const words = wordsFor(undefined);

/** What `html` says, which stands between its tags. */
function textIn(html: string): string {
    return [...html.matchAll(/(?:^|>)([^<]*)/g)].map(([, said]) => said).join("");
}

/** Each button of `html` by its words, with whether it is off and what it says under the pointer. */
function buttonsIn(html: string): Record<string, { off: boolean; title: string | undefined }> {
    const found = html.matchAll(/<button\b([^>]*)>(.*?)<\/button>/g);
    return Object.fromEntries(
        [...found].map(([, attributes = "", inside = ""]) => [
            textIn(inside),
            {
                off: /\bdisabled=""/.test(attributes),
                title: /\btitle="([^"]*)"/.exec(attributes)?.[1],
            },
        ]),
    );
}

const drawn = (node: ReactNode) => renderToStaticMarkup(node);

/** `node` as the phone screens draw it. */
const underFinger = (node: ReactNode) =>
    drawn(createElement(Touch.Provider, { value: true }, node));

/** The sample's task `name`, as a button of it is given it. */
function placeOf(name: string): { project: string; task: Task } {
    for (const { name: project, tasks } of initial.projects) {
        const task = tasks.find((one) => one.name === name);
        if (task) {
            return { project, task };
        }
    }
    throw new Error(`the sample has no task ${name}`);
}

/** The question before `name` is put away, asked for on `name` itself. */
function questionOf(name: string): ReactNode {
    const place = placeOf(name);
    const home = groupTaskOf(initial.projects, place.task);
    return createElement(PutAwayAsk, {
        ...(home ? { project: home.group.name, task: home.task } : place),
        home,
        under: [],
        busy: false,
        onPut: () => Promise.resolve(),
        onClose: () => undefined,
    });
}

/** What `Offer` was told, and its press. */
const offer = { told: [] as string[], press: () => Promise.resolve() };

/** Offers to put `issue-57` away without a button of its own, as a sheet does. */
function Offer() {
    const { press } = usePutAway(placeOf("issue-57"), {
        onDone: () => void offer.told.push("done"),
        onEnd: () => void offer.told.push("end"),
    });
    offer.press = press;
    return null;
}

/** The task panel with session `id` open. */
function panelOf(id: number): string {
    initial.selectedSessionId = id;
    return drawn(createElement(TaskPanel, { width: 320, onResize: () => undefined }));
}

/** The sample with its repositories' task of session 15 made the one member of a group's task. */
function grouped(): Project[] {
    const projects = sampleProjects();
    const [task] = projects.flatMap((one) => one.tasks).filter((one) => one.name === "issue-57");
    const [chats] = projects.filter((one) => one.chats);
    const [asked] = chats?.tasks ?? [];
    if (!(task && chats && asked)) {
        throw new Error("the sample has no such tasks");
    }
    task.group_task = asked.id;
    return projects.map((one) =>
        one === chats
            ? { ...one, name: "shop", chats: false, group: true, members: ["bonsai-lint"] }
            : one,
    );
}

describe("tidying in a paired window", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
        initial.pulls = pullsOf(initial.projects);
        initial.panelOpen = true;
        needsHost.drawn = [];
    });
    afterEach(() => {
        Object.assign(initial, before);
        vi.restoreAllMocks();
    });

    it("closes a session, and leaves deleting one to the Mac", () => {
        initial.closing = 2;
        const buttons = buttonsIn(drawn(createElement(CloseSessionDialog)));
        expect(buttons[words.archiveSession]).toEqual({ off: false, title: undefined });
        expect(buttons[words.deleteSession]).toEqual({ off: true, title: ON_THE_MAC_TITLE });
    });

    it("deletes no closed session either", () => {
        initial.deleting = { id: 2, title: "Tidy the docs" };
        const buttons = buttonsIn(drawn(createElement(CloseSessionDialog)));
        expect(buttons[words.deleteSession]).toEqual({ off: true, title: ON_THE_MAC_TITLE });
    });

    it("says of a pinned one too that it is deleted on the Mac, not that it is pinned", () => {
        const [pinned] = sampleProjects()
            .flatMap((project) => project.tasks)
            .flatMap((task) => task.sessions)
            .filter((session) => session.pinned);
        initial.closing = pinned?.id ?? null;
        const buttons = buttonsIn(drawn(createElement(CloseSessionDialog)));
        expect(buttons[words.archiveSession]?.title).toContain("Pinned");
        expect(buttons[words.deleteSession]).toEqual({ off: true, title: ON_THE_MAC_TITLE });
    });

    it("puts a task away from its panel, whose other parts stay on the Mac", () => {
        const html = panelOf(3);
        expect(buttonsIn(html)["Put away"]?.off).toBe(false);
        expect(html.indexOf("Put away")).toBeLessThan(html.indexOf("are in Swarmed on the Mac."));
    });

    it("offers it with a pull request open too, whose own row of buttons is not drawn here", () => {
        expect(initial.pulls[9]?.state).toBe("open");
        expect(buttonsIn(panelOf(15))["Put away"]?.off).toBe(false);
    });

    it("brings a task put away back from its panel", () => {
        const buttons = buttonsIn(panelOf(7));
        expect(buttons["Bring back"]?.off).toBe(false);
        expect(buttons["Put away"]).toBeUndefined();
    });

    it("offers it for a group's task and never for a chat", () => {
        expect(panelOf(6)).not.toContain("Put away");
        initial.projects = grouped();
        expect(buttonsIn(panelOf(6))["Put away"]?.off).toBe(false);
    });

    it("says of a member of a group's task that the whole goes: in a card, and as it asks", () => {
        initial.projects = grouped();
        const home = groupTaskOf(initial.projects, placeOf("issue-57").task);
        if (!home) {
            throw new Error("issue-57 is not a member in the grouped sample");
        }
        const whole = memberOfSaid(home, words);
        const panel = textIn(panelOf(15));
        expect(panel).toContain(whole);
        expect(panel.indexOf(whole)).toBeLessThan(panel.indexOf("Put away"));
        expect(textIn(drawn(questionOf("issue-57")))).toContain(groupPutAwaySaid(home, words));
        expect(textIn(drawn(questionOf("what-is-a-monad")))).not.toContain("with every member");
    });

    it("sends to the Mac for a task's own pin, which it cannot take off", () => {
        const { off, title } = buttonsIn(panelOf(1))["Put away"] ?? {};
        expect(off).toBe(true);
        expect(title).toBe("Pinned: unpin it in Swarmed on the Mac");
    });

    it("sends to the Mac to remove a task whose setup failed", () => {
        const { project, task } = placeOf("issue-57");
        const failed: Task = { ...task, setup: "failed", setting_up: null };
        const panel = drawn(createElement(SetupPanel, { project, task: failed }));
        expect(buttonsIn(panel)["Remove task"]).toEqual({ off: true, title: ON_THE_MAC_TITLE });
    });
});

describe("putting a task away under a finger", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
        needsHost.drawn = [];
        useStore.setState({ projects: initial.projects, link: LINK_UP });
        vi.spyOn(api, "taskDescendantsElsewhere").mockResolvedValue([]);
        vi.spyOn(api, "taskDone").mockResolvedValue([]);
    });
    afterEach(() => {
        Object.assign(initial, before);
        vi.restoreAllMocks();
    });

    /** Presses the one button drawn that needs the Mac, and waits for what it does. */
    async function press() {
        const [button, ...others] = needsHost.drawn;
        expect(others).toEqual([]);
        if (!isValidElement<{ onClick(): void }>(button)) {
            throw new Error("no button alone in NeedsHost");
        }
        button.props.onClick();
        await vi.waitFor(() => expect(api.taskDescendantsElsewhere).toHaveBeenCalled());
        await new Promise((done) => setTimeout(done, 0));
    }

    it("asks first even for an idle task, which goes at once under a pointer", async () => {
        const button = createElement(PutAwayButton, placeOf("issue-57"));
        underFinger(button);
        await press();
        expect(api.taskDone).not.toHaveBeenCalled();
        needsHost.drawn = [];
        drawn(button);
        await press();
        expect(api.taskDone).toHaveBeenCalledExactlyOnceWith("bonsai-lint", "issue-57", false);
    });

    /** Presses it for `issue-57` as a sheet's row does, and answers what the sheet was told. */
    async function pressed(): Promise<string[]> {
        offer.told = [];
        underFinger(createElement(Offer));
        await offer.press();
        return offer.told;
    }

    it("tells whoever offers it once nothing is left to ask: not while the question is open", async () => {
        expect(await pressed()).toEqual([]);
        expect(api.taskDescendantsElsewhere).toHaveBeenCalledOnce();
        expect(api.taskDone).not.toHaveBeenCalled();
    });

    it("tells it of a refusal and of a lost answer before the question too, said at the top", async () => {
        const problem = () => useStore.getState().problem;
        const asked = vi.mocked(api.taskDescendantsElsewhere);
        asked.mockRejectedValueOnce(new Error("no such task"));
        expect(await pressed()).toEqual(["end"]);
        expect(problem()).toBe("Not put away: no such task");
        asked.mockRejectedValueOnce(new AnswerLost());
        expect(await pressed()).toEqual(["end"]);
        expect(problem()).toBe(String(new AnswerLost()));
        useStore.setState({ link: { up: false, kind: "silent", since: 1, trying: false } });
        asked.mockClear();
        expect(await pressed()).toEqual(["end"]);
        expect(asked).not.toHaveBeenCalled();
        expect(problem()).toMatch(/^Not put away: /);
        useStore.setState({ problem: null });
    });

    it("says in a line why it is off, which under a pointer the button says itself", () => {
        const button = createElement(PutAwayButton, placeOf("fix-login-redirect"));
        const line = '<p class="put-away-said">Pinned: unpin it in Swarmed on the Mac.</p>';
        expect(underFinger(button)).toContain(line);
        expect(drawn(button)).not.toContain("<p");
        const free = createElement(PutAwayButton, placeOf("issue-57"));
        expect(underFinger(free)).not.toContain("<p");
    });

    it("turns off what needs the Mac while the link is down, and never the way out", () => {
        initial.link = { up: false, kind: "silent", since: 1, trying: false };
        const off = /<fieldset class="needs-host" disabled="">(.*?)<\/fieldset>/g;
        const question = underFinger(questionOf("issue-57"));
        const inside = [...question.matchAll(off)].map(([, held = ""]) => textIn(held));
        expect(inside).toEqual(["Put away"]);
        expect(buttonsIn(question)["Keep it"]?.off).toBe(false);
        const button = underFinger(createElement(PutAwayButton, placeOf("issue-57")));
        expect([...button.matchAll(off)]).toHaveLength(1);
    });

    it("says in the question that the Mac is away, as it lies over the line that does", () => {
        const away = createElement(HostAway, { value: true }, questionOf("issue-57"));
        expect(underFinger(away)).toContain(`role="alert">${WHEN_REACHED}<`);
        expect(underFinger(questionOf("issue-57"))).not.toContain("alert");
        expect(drawn(away)).not.toContain("alert");
    });
});

describe("closing a session in the dialog", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    /** What the dialog says of session `id`, after `change` to it. */
    const closing = (id: number, change: Partial<Task["sessions"][number]> = {}) => {
        initial.closing = id;
        initial.projects = sampleProjects().map((project) => ({
            ...project,
            tasks: project.tasks.map((task) => ({
                ...task,
                sessions: task.sessions.map((one) => (one.id === id ? { ...one, ...change } : one)),
            })),
        }));
        return textIn(drawn(createElement(CloseSessionDialog)));
    };

    it("says that what it left running in the background is stopped with it", () => {
        const stopped = "What the agent left running in the background is stopped with it.";
        expect(closing(8)).toContain(stopped);
        expect(closing(3)).not.toContain("stopped");
        expect(closing(2)).toContain("The agent is still working and will be stopped.");
    });

    it("says that an interactive helper cannot be reopened, and of any other that it can", () => {
        const back = "it can be brought back from under its task";
        expect(closing(3)).toContain(back);
        const helper = closing(3, { interactive: true });
        expect(helper).not.toContain(back);
        expect(helper).toContain("an interactive helper cannot be reopened.");
    });
});

describe("closing a session under a finger", () => {
    beforeEach(() => {
        initial.projects = sampleProjects();
    });
    afterEach(() => {
        Object.assign(initial, before);
    });

    /** The dialog for session `id`, with `change` made to it, under a finger. */
    const asked = (id: number, change: Partial<Task["sessions"][number]> = {}) => {
        initial.closing = id;
        const sessions = initial.projects.flatMap((one) => one.tasks).flatMap((t) => t.sessions);
        Object.assign(sessions.find((one) => one.id === id) ?? {}, change);
        return underFinger(createElement(CloseSessionDialog));
    };

    it("always asks, and says what is stopped: a turn, what is left running, a helper for good", () => {
        expect(textIn(asked(2))).toContain("The agent is still working and will be stopped.");
        expect(textIn(asked(8))).toContain("left running in the background is stopped with it.");
        const idle = textIn(asked(3));
        expect(idle).toContain(words.closeAsk);
        expect(idle).not.toContain("stopped");
        expect(textIn(asked(3, { interactive: true }))).toContain("cannot be reopened.");
    });

    it("never speaks of deleting, which with a pointer it does as before", () => {
        const html = asked(3);
        expect(Object.keys(buttonsIn(html))).toEqual(["", "Keep it", words.archiveSession]);
        expect(textIn(html)).not.toContain(words.deleteSession);
        expect(textIn(html)).toContain("takes the session out of the list and keeps");
        const pointed = textIn(drawn(createElement(CloseSessionDialog)));
        expect(pointed).toContain(`${words.deleteSession} removes the conversation for good`);
        expect(pointed).toContain("takes the session out of the sidebar and keeps");
        initial.closing = null;
        initial.deleting = { id: 3, title: "Tidy the docs" };
        expect(underFinger(createElement(CloseSessionDialog))).toBe("");
        expect(drawn(createElement(CloseSessionDialog))).toContain(words.deleteSession);
    });

    it("turns off what needs the Mac while the link is down, and never the way out", () => {
        initial.link = { up: false, kind: "silent", since: 1, trying: false };
        const off = /<fieldset class="needs-host" disabled="">(.*?)<\/fieldset>/g;
        const html = asked(3);
        const inside = [...html.matchAll(off)].map(([, held = ""]) => textIn(held));
        expect(inside).toEqual([words.archiveSession]);
        expect(buttonsIn(html)["Keep it"]?.off).toBe(false);
    });
});

describe("the sessions work goes on in", () => {
    it("are named with how they are doing, and nothing is said where there are none", () => {
        const list = (taskId: number) =>
            drawn(createElement(RunningSessions, { rows: runningRows(sampleProjects(), taskId) }));
        const html = list(2);
        expect(html).toContain("Review the export while the dev server runs");
        const running = words.inBackground({ agents: 1, commands: 1 });
        expect(html).toContain(`<span class="close-workers-status">${running}</span>`);
        expect(html).not.toContain("Why does the CSV export drop the VAT column?");
        expect(list(8)).toBe("");
    });

    it("name an interactive helper that looks idle, and say that it is gone for good", () => {
        const projects = sampleProjects();
        const [helper] = projects
            .flatMap((project) => project.tasks)
            .flatMap((task) => task.sessions)
            .filter((session) => session.id === 15);
        if (!helper) {
            throw new Error("the sample has no session 15");
        }
        helper.interactive = true;
        const rows = runningRows(projects, helper.task_id);
        const said = textIn(drawn(createElement(RunningSessions, { rows })));
        expect(said).toContain(runningHeading(rows, words));
        expect(said).toContain(helpersClosedSaid(rows, words));
        expect(helpersClosedSaid(rows, words)).toContain("cannot be reopened");
    });
});
