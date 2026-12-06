import { describe, expect, it } from "vitest";
import type { Reviewer, ReviewerList } from "./api/types";
import {
    askedSaid,
    ON_GITHUB,
    reviewerChoices,
    reviewerLabel,
    reviewersNote,
    reviewRefused,
} from "./askReview";
import { matchingChoices } from "./autocomplete";

function person(login: string, more: Partial<Reviewer> = {}): Reviewer {
    return { login, name: null, suggested: false, requested: false, ...more };
}

const LIST: ReviewerList = {
    people: [
        person("mira-k", { name: "Mira Kovač", suggested: true }),
        person("jun", { requested: true }),
        person("theo", { name: "Theo Brandt", suggested: true, requested: true }),
    ],
    cut: false,
};

describe("reviewerLabel", () => {
    it("names the login, the name and what GitHub says of them", () => {
        expect(LIST.people.map(reviewerLabel)).toEqual([
            "mira-k (Mira Kovač) · suggested",
            "jun · asked already",
            "theo (Theo Brandt) · suggested, asked already",
        ]);
        expect(reviewerLabel(person("ana"))).toBe("ana");
    });
});

describe("reviewerChoices", () => {
    it("offers each person in GitHub's order, then GitHub itself whatever is typed", () => {
        const choices = reviewerChoices(LIST, "pull request");
        expect(choices.map((choice) => choice.value)).toEqual(["mira-k", "jun", "theo", ON_GITHUB]);
        expect(choices.at(-1)).toEqual({
            value: ON_GITHUB,
            label: "Open the pull request on GitHub ↗",
            always: true,
        });
        // Typing either the login or the name finds them, and GitHub stays.
        const byName = matchingChoices(choices, "kova");
        expect(byName.map((choice) => choice.value)).toEqual(["mira-k", ON_GITHUB]);
        const byLogin = matchingChoices(choices, "THEO");
        expect(byLogin.map((choice) => choice.value)).toEqual(["theo", ON_GITHUB]);
    });

    it("offers only GitHub while the people are read, or could not be", () => {
        const choices = reviewerChoices(null, "merge request");
        expect(choices.map((choice) => choice.label)).toEqual([
            "Open the merge request on GitHub ↗",
        ]);
    });
});

describe("reviewersNote", () => {
    it("says why nobody is listed, or that the list is cut", () => {
        expect(reviewersNote(null, "gh: Not Found (HTTP 404)")).toBe(
            "Who can be asked could not be read: gh: Not Found (HTTP 404)",
        );
        expect(reviewersNote(null, null)).toBe("");
        expect(reviewersNote({ people: [], cut: false }, null)).toBe(
            "Nobody else can be asked here.",
        );
        expect(reviewersNote(LIST, null)).toBe("");
        expect(reviewersNote({ ...LIST, cut: true }, null)).toBe(
            "Only the first hundred people are listed.",
        );
    });
});

describe("reviewRefused", () => {
    it("takes GitHub's own words and whom it would not ask, and leaves the rest alone", () => {
        const said =
            "pat-ext was not asked to review #412: GraphQL: Reviews may only be requested from collaborators. (requestReviews)";
        expect(reviewRefused(said, 412)).toEqual({
            login: "pat-ext",
            said: "GraphQL: Reviews may only be requested from collaborators. (requestReviews)",
        });
        expect(reviewRefused("#412 is merged already", 412)).toBeNull();
        expect(reviewRefused("pat was not asked to review #41: no", 412)).toBeNull();
        expect(reviewRefused("#412 was not merged: no", 412)).toBeNull();
    });
});

describe("askedSaid", () => {
    it("names whoever was asked from the dialog", () => {
        expect(askedSaid([])).toBe("");
        expect(askedSaid(["mira-k"])).toBe("Asked mira-k to review");
        expect(askedSaid(["mira-k", "theo"])).toBe("Asked mira-k and theo to review");
        expect(askedSaid(["mira-k", "jun", "theo"])).toBe("Asked mira-k, jun and theo to review");
    });
});
