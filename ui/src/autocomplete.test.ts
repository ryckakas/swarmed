import { describe, expect, it } from "vitest";
import { ON_GITHUB, reviewerChoices } from "./askReview";
import {
    boundsWithin,
    type Choice,
    choiceRuns,
    foundCount,
    hintPlacement,
    keyAction,
    labelParts,
    matchingChoices,
    movedActive,
    nothingFound,
    placementFor,
    scrollShowing,
    shownChoices,
    shownLabel,
    startingActive,
    startsFolded,
} from "./autocomplete";
import { branchChoiceList } from "./chats";

/** Choices that are no branches: the autocomplete knows nothing of what it chooses. */
const ZONES: Choice[] = [
    { value: "", label: "The system's time zone", always: true },
    { value: "Europe/Berlin", label: "Berlin (Europe)" },
    { value: "Europe/Vilnius", label: "Vilnius (Europe)" },
    { value: "America/New_York", label: "New York (America)" },
    { value: "Asia/Tokyo", label: "Tokyo (Asia)" },
];

const values = (choices: Choice[]) => choices.map((choice) => choice.value);

/** A new task's branches: a new one from the base, then many under prefixes. */
const BRANCHES = branchChoiceList(
    ["feature/vat-export", "ada/Cart-Badge", "bo/cart-badge", "release/2026.1.0", "main"],
    "",
    "New branch from origin/main",
);

describe("matchingChoices", () => {
    it("finds a part of a label anywhere in it, after a prefix or a slash too", () => {
        expect(values(matchingChoices(BRANCHES, "vat"))).toEqual(["", "feature/vat-export"]);
        expect(values(matchingChoices(BRANCHES, "/cart"))).toEqual([
            "",
            "ada/Cart-Badge",
            "bo/cart-badge",
        ]);
        expect(values(matchingChoices(BRANCHES, "2026.1"))).toEqual(["", "release/2026.1.0"]);
    });

    it("ignores case, in what is typed and in the labels", () => {
        expect(values(matchingChoices(BRANCHES, "CART-badge"))).toEqual([
            "",
            "ada/Cart-Badge",
            "bo/cart-badge",
        ]);
    });

    it("offers every choice for nothing typed, or only spaces", () => {
        expect(matchingChoices(BRANCHES, "")).toEqual(BRANCHES);
        expect(matchingChoices(BRANCHES, "   ")).toEqual(BRANCHES);
        expect(matchingChoices(BRANCHES, " vat ")).toHaveLength(2);
    });

    it("keeps what is always offered when nothing else matches", () => {
        expect(values(matchingChoices(BRANCHES, "no-such-branch"))).toEqual([""]);
        expect(values(matchingChoices(ZONES, "Lisbon"))).toEqual([""]);
    });

    it("chooses among choices that are no branches the same way", () => {
        expect(values(matchingChoices(ZONES, "europe"))).toEqual([
            "",
            "Europe/Berlin",
            "Europe/Vilnius",
        ]);
        expect(values(matchingChoices(ZONES, "TOK"))).toEqual(["", "Asia/Tokyo"]);
        // The label is what is searched, as it is what is shown: not the value behind it.
        expect(values(matchingChoices(ZONES, "new_york"))).toEqual([""]);
    });
});

describe("what the list says", () => {
    it("says nothing was found only for something typed that found nothing", () => {
        expect(nothingFound(matchingChoices(ZONES, "Lisbon"), "Lisbon")).toBe(true);
        expect(nothingFound(matchingChoices(ZONES, "Berlin"), "Berlin")).toBe(false);
        expect(nothingFound(matchingChoices(ZONES, ""), "")).toBe(false);
        // A list with nothing in it at all, as before anything is read, found nothing too.
        expect(nothingFound([], "x")).toBe(true);
        expect(nothingFound([], "")).toBe(false);
    });

    it("counts what was found, leaving out what is always offered", () => {
        expect(foundCount(matchingChoices(ZONES, "europe"))).toBe(2);
        expect(foundCount(matchingChoices(ZONES, "Lisbon"))).toBe(0);
    });
});

describe("shownLabel", () => {
    it("shows the chosen value's label, or the value where no choice has it yet", () => {
        expect(shownLabel(ZONES, "Asia/Tokyo")).toBe("Tokyo (Asia)");
        expect(shownLabel(ZONES, "")).toBe("The system's time zone");
        expect(shownLabel(ZONES, "Europe/Lisbon")).toBe("Europe/Lisbon");
        expect(shownLabel(BRANCHES, "")).toBe("New branch from origin/main");
    });
});

describe("movedActive", () => {
    it("stays on the choice moved to, wherever it stands by now", () => {
        const moved = { value: "Europe/Vilnius", at: 2 };
        expect(movedActive(ZONES, moved)).toBe(2);
        const more = [{ value: "Europe/Oslo", label: "Oslo (Europe)" }, ...ZONES];
        expect(movedActive(more, moved)).toBe(3);
    });

    it("stays in its place where that choice is gone, within what there is", () => {
        const moved = { value: "gone", at: 3 };
        expect(movedActive(ZONES, moved)).toBe(3);
        expect(movedActive(ZONES.slice(0, 2), moved)).toBe(1);
        expect(movedActive([], moved)).toBe(-1);
    });
});

describe("startingActive", () => {
    it("opens on the choice, with nothing typed", () => {
        expect(startingActive(ZONES, "", "Europe/Vilnius")).toBe(2);
        expect(startingActive(ZONES, "", "")).toBe(0);
    });

    it("opens on nothing where no choice has the value, so Enter takes nothing", () => {
        expect(startingActive(ZONES, "", "gone")).toBe(-1);
        expect(keyAction("Enter", ZONES, startingActive(ZONES, "", "gone"))).toEqual({
            kind: "nothing",
        });
    });

    it("stays on nothing in a list that only adds as its choices arrive, until an arrow", () => {
        // The reviewers' list: opened while the people are read, with only GitHub's row.
        const reading = reviewerChoices(null, "pull request");
        expect(startingActive(reading, "", "")).toBe(-1);
        const read = reviewerChoices(
            {
                people: [
                    { login: "mira-k", name: null, suggested: true, requested: false },
                    { login: "ole", name: null, suggested: false, requested: false },
                ],
                cut: false,
            },
            "pull request",
        );
        const active = startingActive(read, "", "");
        expect(active).toBe(-1);
        expect(keyAction("Enter", read, active)).toEqual({ kind: "nothing" });
        // ↓ reaches the first person, ↑ the last row, opening the pull request on GitHub.
        expect(keyAction("ArrowDown", read, active)).toEqual({ kind: "move", active: 0 });
        expect(keyAction("Enter", read, 0)).toEqual({ kind: "choose", choice: read[0] });
        expect(keyAction("ArrowUp", read, active)).toEqual({ kind: "move", active: 2 });
        expect(read[2]?.value).toBe(ON_GITHUB);
        // Typed, it starts on the first found, as in any list.
        expect(startingActive(matchingChoices(read, "ole"), "ole", "")).toBe(0);
    });

    it("moves to the first match found once something is typed, past what is always offered", () => {
        const typed = "europe";
        expect(startingActive(matchingChoices(ZONES, typed), typed, "Asia/Tokyo")).toBe(1);
    });

    it("moves to what was typed once the choices it finds arrive", () => {
        // Typed while only what is always offered is there, as while the rest are read.
        const reading = ZONES.filter((choice) => choice.always);
        expect(startingActive(matchingChoices(reading, "tok"), "tok", "")).toBe(-1);
        expect(startingActive(matchingChoices(ZONES, "tok"), "tok", "")).toBe(1);
    });

    it("is on nothing where what is typed found nothing, so Enter changes nothing", () => {
        const none = matchingChoices(ZONES, "Lisbon");
        expect(startingActive(none, "Lisbon", "Asia/Tokyo")).toBe(-1);
        expect(keyAction("Enter", none, -1)).toEqual({ kind: "nothing" });
        // An arrow still reaches what is always offered, from either end.
        expect(keyAction("ArrowDown", none, -1)).toEqual({ kind: "move", active: 0 });
        expect(keyAction("ArrowUp", ZONES, -1)).toEqual({ kind: "move", active: 4 });
    });
});

describe("keyAction", () => {
    it("moves with the arrows, round from either end", () => {
        expect(keyAction("ArrowDown", ZONES, 0)).toEqual({ kind: "move", active: 1 });
        expect(keyAction("ArrowDown", ZONES, 4)).toEqual({ kind: "move", active: 0 });
        expect(keyAction("ArrowUp", ZONES, 0)).toEqual({ kind: "move", active: 4 });
    });

    it("chooses the match the arrows are on with Enter, and takes Enter with none", () => {
        expect(keyAction("Enter", ZONES, 3)).toEqual({ kind: "choose", choice: ZONES[3] });
        expect(keyAction("Enter", [], 0)).toEqual({ kind: "nothing" });
    });

    it("closes with Esc, and leaves every other key to the box", () => {
        expect(keyAction("Escape", ZONES, 2)).toEqual({ kind: "close" });
        for (const key of ["a", "Tab", "Backspace", "ArrowLeft", "Home"]) {
            expect(keyAction(key, ZONES, 2)).toBeNull();
        }
    });
});

describe("labelParts", () => {
    it("marks where what is typed is found, in the label's own case", () => {
        expect(labelParts("ada/Cart-Badge", "cart")).toEqual({
            before: "ada/",
            found: "Cart",
            after: "-Badge",
        });
    });

    it("marks nothing for nothing typed, or for a label it is not in", () => {
        const whole = { before: "Tokyo (Asia)", found: "", after: "" };
        expect(labelParts("Tokyo (Asia)", "")).toEqual(whole);
        expect(labelParts("Tokyo (Asia)", "Berlin")).toEqual(whole);
    });
});

describe("placementFor", () => {
    const viewport = { top: 0, left: 0, right: 1200, bottom: 800 };
    const chip = (top: number, left = 100) => ({
        top,
        bottom: top + 24,
        left,
        right: left + 120,
    });

    it("opens below the chip where it fits, with the room down to the window's edge", () => {
        expect(placementFor(chip(300), viewport, 320)).toEqual({
            above: false,
            alignEnd: false,
            room: 800 - 324 - 12,
        });
    });

    it("opens above where there is too little room below and more above", () => {
        expect(placementFor(chip(700), viewport, 320)).toEqual({
            above: true,
            alignEnd: false,
            room: 700 - 12,
        });
    });

    it("stays below with too little room either way, where there is more of it", () => {
        const short = { ...viewport, bottom: 300 };
        expect(placementFor(chip(100), short, 320).above).toBe(false);
    });

    it("lines up with the chip's right edge where its left would run off the window", () => {
        expect(placementFor(chip(300, 1000), viewport, 320).alignEnd).toBe(true);
        // Not where lining it up on the right would run off the other side instead.
        expect(placementFor(chip(300, 50), { ...viewport, right: 1100 }, 1090).alignEnd).toBe(
            false,
        );
    });

    it("keeps inside a box that clips it, as a dialog's body, as it keeps inside the window", () => {
        const body = { top: 150, left: 40, right: 640, bottom: 600 };
        // Its left edge would run off the body's right, though not the window's.
        const placed = placementFor(chip(300, 450), body, 320);
        expect(placed).toEqual({ above: false, alignEnd: true, room: 600 - 324 - 12 });
        expect(placementFor(chip(500, 450), body, 320)).toMatchObject({
            above: true,
            room: 500 - 150 - 12,
        });
    });
});

describe("boundsWithin", () => {
    it("is the window cut down to every box that clips", () => {
        const window = { width: 1200, height: 800 };
        expect(boundsWithin(window, [])).toEqual({ top: 0, left: 0, right: 1200, bottom: 800 });
        const dialog = { top: 100, left: 300, right: 900, bottom: 900 };
        const body = { top: 150, left: 280, right: 880, bottom: 700 };
        expect(boundsWithin(window, [body, dialog])).toEqual({
            top: 150,
            left: 300,
            right: 880,
            bottom: 700,
        });
    });
});

describe("scrollShowing", () => {
    const view = { scroll: 100, height: 200 };

    it("leaves the list where it is for an entry it shows", () => {
        expect(scrollShowing(view, 150, 24)).toBe(100);
        expect(scrollShowing(view, 276, 24)).toBe(100);
    });

    it("scrolls just far enough to show one above or below", () => {
        expect(scrollShowing(view, 40, 24)).toBe(40);
        expect(scrollShowing(view, 300, 24)).toBe(124);
    });
});

/** Choices in two groups, as a menu of models has them: none first, in no group. */
const GROUPED: Choice[] = [
    { value: "", label: "Default model", hint: "Opus 5.5 · Most capable" },
    { value: "opus", label: "Opus 5.5", group: "Latest versions" },
    { value: "fable", label: "Fable 5.2", group: "Latest versions" },
    { value: "claude-fable-5-1", label: "Fable 5.1", group: "Pinned versions", hint: "Older" },
    { value: "claude-opus-4-8", label: "Opus 4.8", group: "Pinned versions" },
];

const PINNED = new Set(["Pinned versions"]);

describe("startsFolded", () => {
    it("folds the groups asked for, but the one that holds the choice", () => {
        expect(startsFolded(GROUPED, ["Pinned versions"], "opus")).toEqual(PINNED);
        expect(startsFolded(GROUPED, ["Pinned versions"], "claude-opus-4-8")).toEqual(new Set());
        expect(startsFolded(GROUPED, [], "opus")).toEqual(new Set());
    });
});

describe("shownChoices", () => {
    it("shows a folded group as one row in its place, saying how many it holds", () => {
        const shown = shownChoices(GROUPED, "", PINNED);
        expect(values(shown).slice(0, 3)).toEqual(["", "opus", "fable"]);
        expect(shown).toHaveLength(4);
        expect(shown[3]).toMatchObject({
            label: "Pinned versions (2)",
            group: "Pinned versions",
            opens: "Pinned versions",
        });
        // Its value is no choice's, so Enter on it never chooses one.
        expect(GROUPED.some((choice) => choice.value === shown[3]?.value)).toBe(false);
    });

    it("shows every choice of a group once it is open", () => {
        expect(shownChoices(GROUPED, "", new Set())).toEqual(GROUPED);
    });

    it("searches every group, folded or not, by what is typed", () => {
        expect(values(shownChoices(GROUPED, "fable", PINNED))).toEqual([
            "fable",
            "claude-fable-5-1",
        ]);
        expect(values(shownChoices(GROUPED, "4.8", PINNED))).toEqual(["claude-opus-4-8"]);
    });
});

describe("choiceRuns", () => {
    it("puts each group under its heading, and what is in none under no heading", () => {
        const runs = choiceRuns(GROUPED);
        expect(runs.map((run) => [run.heading, run.from, values(run.choices)])).toEqual([
            [null, 0, [""]],
            ["Latest versions", 1, ["opus", "fable"]],
            ["Pinned versions", 3, ["claude-fable-5-1", "claude-opus-4-8"]],
        ]);
    });

    it("gives a folded group's row no heading: it names its group itself", () => {
        const runs = choiceRuns(shownChoices(GROUPED, "", PINNED));
        expect(runs.map((run) => run.heading)).toEqual([null, "Latest versions", null]);
        expect(runs[2]?.from).toBe(3);
    });

    it("heads what a search found in a group too", () => {
        const runs = choiceRuns(shownChoices(GROUPED, "fable", PINNED));
        expect(runs.map((run) => run.heading)).toEqual(["Latest versions", "Pinned versions"]);
    });

    it("has no headings for choices in no group", () => {
        expect(choiceRuns(ZONES).map((run) => run.heading)).toEqual([null]);
    });
});

describe("hintPlacement", () => {
    const box = { top: 100, bottom: 400 };
    const seen = { top: 130, bottom: 390 };

    it("lays the hint under a row in the upper half of the list, from the list's top", () => {
        expect(hintPlacement({ top: 150, bottom: 174 }, box, seen)).toEqual({
            edge: "top",
            at: 74,
        });
    });

    it("lays it over a row in the lower half, from the list's bottom, never on the row", () => {
        expect(hintPlacement({ top: 320, bottom: 344 }, box, seen)).toEqual({
            edge: "bottom",
            at: 80,
        });
    });

    it("lays none for a row scrolled out of sight", () => {
        expect(hintPlacement({ top: 100, bottom: 124 }, box, seen)).toBeNull();
        expect(hintPlacement({ top: 395, bottom: 419 }, box, seen)).toBeNull();
    });
});
