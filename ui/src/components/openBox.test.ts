import {
    createElement,
    type DependencyList,
    type EffectCallback,
    type ReactElement,
    type SetStateAction,
} from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { sampleProjects } from "../api/mock";
import type { FileDiff, LineAuthors, Task, TaskFile } from "../api/types";
import { useStore } from "../store";
import { Changes } from "./Changes";
import { FileView } from "./FileView";

// A box opened on a line, over time. No page is there to draw into, and what is drawn to text
// keeps nothing: so the states and effects are kept here from one drawing to the next, as React
// keeps them, each by its turn in the drawing. What comes and goes, the box, has the last of them.
const kept = vi.hoisted(() => ({
    states: [] as unknown[],
    effects: [] as { on?: DependencyList | undefined; over?: ReturnType<EffectCallback> }[],
    due: [] as { effect: EffectCallback; on: DependencyList | undefined }[],
    at: 0,
    changed: false,
}));
const PATH = "src/auth/login.ts";
vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    useState: (first: unknown) => {
        const at = kept.at++;
        if (at === kept.states.length) {
            // The one file listed is unfolded from the start.
            const begun = typeof first === "function" ? first() : first;
            kept.states.push(begun instanceof Set ? new Set([PATH]) : begun);
        }
        const set = (next: SetStateAction<unknown>) => {
            const now = typeof next === "function" ? next(kept.states[at]) : next;
            kept.changed ||= !Object.is(now, kept.states[at]);
            kept.states[at] = now;
        };
        return [kept.states[at], set];
    },
    useEffect: (effect: EffectCallback, on?: DependencyList) => void kept.due.push({ effect, on }),
}));

// What the parts hand to React is noted as they are drawn: what stands in for pressing and typing.
type Does = Record<string, unknown>;
const parts = vi.hoisted(() => ({ drawn: [] as { tag: unknown; does: Does }[] }));
vi.mock("react/jsx-dev-runtime", async (original) => {
    const runtime = await original<{ jsxDEV: (...given: unknown[]) => unknown }>();
    return {
        ...runtime,
        jsxDEV: (tag: unknown, does: Does, ...more: unknown[]) => {
            parts.drawn.push({ tag, does });
            return runtime.jsxDEV(tag, does, ...more);
        },
    };
});

const initial = useStore.getInitialState();
const before = { ...initial };

/** Draws `view` as it is now, then does what it does once drawn, until nothing changes by it. */
function draw(view: ReactElement): string {
    let html = "";
    do {
        Object.assign(kept, { at: 0, due: [], changed: false });
        parts.drawn = [];
        // A store drawn on the server is its initial state.
        Object.assign(initial, useStore.getState());
        html = renderToStaticMarkup(view);
        kept.states.length = kept.at;
        kept.due.forEach(({ effect, on }, at) => {
            const was = kept.effects[at];
            if (on && was?.on?.every((one, index) => Object.is(one, on[index]))) {
                return;
            }
            was?.over?.();
            kept.effects[at] = { on, over: effect() };
        });
        for (const gone of kept.effects.splice(kept.due.length)) {
            gone.over?.();
        }
    } while (kept.changed);
    return html;
}

/** `view` once all it asks for has come: a list of files first, then the diff of one in it. */
async function settled(view: ReactElement): Promise<string> {
    let html = draw(view);
    for (let asked = 0; asked < 2; asked++) {
        await new Promise((done) => setTimeout(done, 0));
        html = draw(view);
    }
    return html;
}

/** What `html` says, whichever way its code is coloured. */
const words = (html: string) => html.replace(/<[^>]*>/g, "");

/** Does what the part drawn that `is` the one meant does `on` something. */
function act(is: (part: { tag: unknown; does: Does }) => boolean, on: string, event: unknown) {
    const does = parts.drawn.find(is)?.does[on];
    if (typeof does !== "function") {
        throw new Error(`nothing drawn does anything ${on}`);
    }
    does(event);
}
const press = (said: string) =>
    act(
        ({ tag, does }) => tag === "button" && [does.children, does["aria-label"]].includes(said),
        "onClick",
        {},
    );
const type = (value: string) =>
    act(({ tag }) => tag === "textarea", "onChange", { target: { value } });
const done = () =>
    act(({ tag }) => tag === "form", "onSubmit", { preventDefault: () => undefined });

const NEWER = "Changed since? Read again after Done.";
const BOX = "diff-comment-box";
const DOT = "skeleton-dot";

const diffOf = (added: string): FileDiff => ({
    text: `@@ -1,1 +1,2 @@\n const a = 1;\n+${added}\n`,
    truncated: false,
    ignored: false,
});
const fileOf = (added: string): TaskFile => ({
    version: {
        kind: "text",
        text: `const a = 1;\n${added}\n`,
        truncated: false,
        bytes: 26,
        opens: false,
    },
    ignored: false,
});

const store = () => useStore.getState();
let task: Task;
/** Both places a file's lines are read and commented on, with what each reads them by. */
const PLACES = ["a diff in the Changes tab", "a file in the Files tab"] as const;
function placeOf(place: (typeof PLACES)[number]) {
    const project = store().projects.find(({ tasks }) => tasks.includes(task));
    if (!project) {
        throw new Error("the sample has no such project");
    }
    return place === PLACES[0]
        ? { view: createElement(Changes, { project, task }), read: vi.mocked(api.taskDiff) }
        : {
              view: createElement(FileView, {
                  project,
                  task,
                  path: PATH,
                  onBack: () => undefined,
                  onOpenFile: () => undefined,
              }),
              read: vi.mocked(api.taskFile),
          };
}
/** An agent of the task finished a tool call, after which its files read otherwise. */
function edited(line: string) {
    vi.mocked(api.taskDiff).mockResolvedValue(diffOf(line));
    vi.mocked(api.taskFile).mockResolvedValue(fileOf(line));
    useStore.setState((state) => ({
        edits: { ...state.edits, [task.id]: (state.edits[task.id] ?? 0) + 1 },
    }));
}

beforeEach(() => {
    Object.assign(kept, { states: [], effects: [], due: [], at: 0, changed: false });
    const projects = sampleProjects();
    const found = projects
        .flatMap(({ tasks }) => tasks)
        .find(({ sessions }) => sessions.length > 0);
    if (!found) {
        throw new Error("the sample has no task with a session");
    }
    task = found;
    useStore.setState({ projects, reviews: {}, edits: {}, selectedSessionId: null });
    vi.spyOn(api, "taskChanges").mockResolvedValue([
        { path: PATH, kind: "modified", added: 1, removed: 0 },
    ]);
    vi.spyOn(api, "taskDiff").mockResolvedValue(diffOf("const b = 2;"));
    vi.spyOn(api, "taskFile").mockResolvedValue(fileOf("const b = 2;"));
});
afterEach(() => {
    Object.assign(initial, before);
    vi.restoreAllMocks();
});

describe.each(PLACES)("a box open on a line of %s", (place) => {
    it("holds the lines, says when they may have changed since, and lets go with Done", async () => {
        const { view, read } = placeOf(place);
        await settled(view);
        press("Comment on line 2");
        const open = await settled(view);
        expect(open).toContain(BOX);
        // The line's room is there before there is anything to say.
        expect(open).toContain('<p class="diff-comment-newer" role="status"></p>');
        expect(open).not.toContain(NEWER);
        type("Why 2?");
        edited("const b = 3;");
        const later = await settled(view);
        expect(words(later)).toContain("const b = 2;");
        expect(later).toContain(NEWER);
        expect(read).toHaveBeenCalledTimes(1);
        done();
        const after = await settled(view);
        expect(after).not.toContain(BOX);
        expect(words(after)).toContain("const b = 3;");
        expect(read).toHaveBeenCalledTimes(2);
    });

    it.each([
        ["sent", () => store().takeReview(task.id)],
        ["discarded", () => store().clearReview(task.id)],
    ])("closes once what it holds was %s, and the lines are read again", async (_, goes) => {
        const { view, read } = placeOf(place);
        await settled(view);
        press("Comment on line 2");
        await settled(view);
        type("Why 2?");
        edited("const b = 3;");
        expect(await settled(view)).toContain(">Why 2?</textarea>");
        goes();
        const after = await settled(view);
        expect(after).not.toContain(BOX);
        expect(words(after)).toContain("const b = 3;");
        expect(read).toHaveBeenCalledTimes(2);
    });

    it("says so too of a read that was under way as it opened", async () => {
        const { view } = placeOf(place);
        await settled(view);
        edited("const b = 3;");
        draw(view);
        press("Comment on line 2");
        const open = await settled(view);
        expect(words(open)).toContain("const b = 2;");
        expect(open).toContain(NEWER);
    });
});

describe("who wrote each line, asked for while a box is open", () => {
    it("leaves the gutter empty, with nothing said of a change, and comes once it closes", async () => {
        const authors: LineAuthors = { turns: [], runs: [] };
        vi.spyOn(api, "taskLineAuthors").mockResolvedValue(authors);
        const { view } = placeOf(PLACES[0]);
        await settled(view);
        press("Comment on line 2");
        await settled(view);
        const settings = await api.settings();
        useStore.setState({ settings: { ...settings, line_authors: true } });
        const held = await settled(view);
        expect(held).toContain("data-authors");
        expect(held).not.toContain(DOT);
        expect(held).not.toContain(NEWER);
        expect(api.taskLineAuthors).not.toHaveBeenCalled();
        done();
        expect(draw(view)).toContain(DOT);
        const after = await settled(view);
        expect(api.taskLineAuthors).toHaveBeenCalledTimes(1);
        expect(after).toContain("data-authors");
        expect(after).not.toContain(DOT);
    });
});
