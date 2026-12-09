import { describe, expect, it } from "vitest";
import {
    ACTION_ICONS,
    actionLabel,
    actionOf,
    actionTooltip,
    draftOf,
    isStarting,
    NEW_ACTION,
    pickedIcon,
    pressed,
    runSaid,
    splitActions,
    startingWith,
    startingWithout,
} from "./actionbar";
import type { Action, ActionRun } from "./api/types";
import { wordsFor } from "./wording";

const action = (name: string, over: Partial<Action> = {}): Action => ({
    name,
    icon: "",
    prompt: "Do it.",
    command: "",
    background: false,
    of_project: false,
    ...over,
});

describe("splitActions", () => {
    const many = (count: number) => Array.from({ length: count }, (_, at) => action(`a${at}`));

    it("gives every action a button while they fit", () => {
        expect(splitActions(many(3))).toEqual([many(3), []]);
        expect(splitActions([])).toEqual([[], []]);
    });

    it("keeps the rest in a menu, and never a menu of one", () => {
        const [shown, rest] = splitActions(many(12), 6);
        expect(shown).toHaveLength(6);
        expect(rest.map((one) => one.name)).toEqual(["a6", "a7", "a8", "a9", "a10", "a11"]);
        expect(splitActions(many(7), 6)).toEqual([many(7), []]);
    });
});

describe("what an action says", () => {
    it("shows its sign before its name, if it has one", () => {
        expect(actionLabel(action("Tests"))).toBe("Tests");
        expect(actionLabel(action("Tests", { icon: "🧪" }))).toBe("🧪 Tests");
    });

    it("tells in its tooltip what pressing it does", () => {
        expect(actionTooltip(action("Review"))).toBe("Sends the agent: Do it.");
        const runs = action("Env", { prompt: "", command: "nix develop\nmake up" });
        expect(actionTooltip(runs)).toBe("Runs in the terminal: nix develop…");
        const behind = action("Dashboard", { prompt: "", command: "open http://127.0.0.1:9192" });
        expect(actionTooltip({ ...behind, background: true })).toBe(
            "Runs in the background: open http://127.0.0.1:9192",
        );
    });
});

describe("pressing an action", () => {
    it("sends its prompt, types its command, or starts it out of sight", () => {
        expect(pressed(action("Review"))).toBe("prompt");
        const command = action("Tests", { prompt: "", command: "pnpm test" });
        expect(pressed(command)).toBe("terminal");
        expect(pressed({ ...command, background: true })).toBe("background");
    });
});

describe("what is said of a background action's run", () => {
    const dashboard = action("Dashboard", { prompt: "", command: "open x", background: true });
    const run = (state: ActionRun["state"], code: number | null): ActionRun => ({
        id: 7,
        state,
        code,
    });

    it("names a quick failure and its code, and where to read what it printed", () => {
        expect(runSaid(dashboard, run("failed", 1))).toBe(
            "`Dashboard` ended with code 1: what it printed is in the task's Background list.",
        );
        expect(runSaid(dashboard, run("failed", null))).toBe(
            "`Dashboard` failed: what it printed is in the task's Background list.",
        );
    });

    it("says where in each style's words", () => {
        expect(runSaid(dashboard, run("failed", 2), wordsFor("colony"))).toBe(
            "`Dashboard` ended with code 2: what it printed is in the brood's Drones list.",
        );
    });

    it("says nothing of a run that goes on, ended well or was stopped", () => {
        expect(runSaid(dashboard, run("running", null))).toBeNull();
        expect(runSaid(dashboard, run("completed", 0))).toBeNull();
        expect(runSaid(dashboard, run("stopped", null))).toBeNull();
    });
});

describe("an action as Settings writes it", () => {
    it("comes back as it was, through the form", () => {
        const behind = action("Dashboard", {
            icon: "📊",
            prompt: "",
            command: "open x",
            background: true,
            of_project: true,
        });
        expect(actionOf(draftOf(behind), true)).toEqual(behind);
        expect(actionOf(draftOf(action("Review")), false)).toEqual(action("Review"));
    });

    it("runs in the background only as a command", () => {
        const draft = { ...NEW_ACTION, name: " Ask ", text: "Why?", background: true };
        expect(actionOf(draft, false)).toEqual(action("Ask", { prompt: "Why?" }));
        const command = { ...draft, kind: "command" as const, text: "make" };
        expect(actionOf(command, false)).toMatchObject({ command: "make", background: true });
    });
});

describe("the icons offered for an action", () => {
    it("are all different and short enough to be kept", () => {
        const icons = ACTION_ICONS.map(([icon]) => icon);
        expect(new Set(icons).size).toBe(icons.length);
        // The core keeps an icon of at most 8 characters.
        expect(icons.every((icon) => [...icon].length <= 8)).toBe(true);
    });

    it("are chosen by pressing one, and put back by pressing it again", () => {
        expect(pickedIcon("", "🧪")).toBe("🧪");
        expect(pickedIcon("🔍", "🧪")).toBe("🧪");
        expect(pickedIcon(" 🧪 ", "🧪")).toBe("");
    });
});

describe("the background actions being started", () => {
    it("are held by session and name, and a session goes with its last", () => {
        const one = startingWith({}, 4, "Dashboard");
        const two = startingWith(one, 4, "Migrate");
        expect(two).toEqual({ 4: ["Dashboard", "Migrate"] });
        expect(startingWith(two, 4, "Migrate")).toBe(two);
        expect(isStarting(two, 4, "Migrate")).toBe(true);
        expect(isStarting(two, 5, "Migrate")).toBe(false);
        expect(isStarting(two, null, "Migrate")).toBe(false);
        expect(startingWithout(two, 4, "Dashboard")).toEqual({ 4: ["Migrate"] });
        expect(startingWithout(one, 4, "Dashboard")).toEqual({});
    });

    it("never put back a session forgotten while one of its runs was being started", () => {
        const left = { 5: ["Tests"] };
        expect(startingWithout(left, 4, "Dashboard")).toBe(left);
    });
});
