// Asking for a review of a task's pull request from the merge dialog: whom it offers, how each
// is listed, and what is said of it. Pure, so it can be tested. The people are read from
// GitHub, through the user's own `gh`, only once the list is opened (`taskPullReviewers`).

import type { Reviewer, ReviewerList } from "./api/types";
import type { Choice } from "./autocomplete";

/** The choice that opens the pull request on GitHub instead: no login holds a `#`. */
export const ON_GITHUB = "#github";

/**
 * How a person is listed: their login, their name, and what GitHub says of them, as in
 * "mira-k (Mira Kovač) · suggested", so that typing either name finds them.
 */
export function reviewerLabel(person: Reviewer): string {
    const name = person.name ? ` (${person.name})` : "";
    const notes = [person.suggested && "suggested", person.requested && "asked already"];
    const said = notes.filter((note) => note !== false).join(", ");
    return `${person.login}${name}${said ? ` · ${said}` : ""}`;
}

/**
 * Whom the list offers: each person GitHub named, in its order, then opening the pull request
 * on GitHub to ask there, offered whatever is typed, so that it is never out of reach. Only
 * that while the people are being read, or could not be.
 */
export function reviewerChoices(list: ReviewerList | null, pullRequest: string): Choice[] {
    const people = (list?.people ?? []).map((person) => ({
        value: person.login,
        label: reviewerLabel(person),
    }));
    const github = { value: ON_GITHUB, label: `Open the ${pullRequest} on GitHub ↗`, always: true };
    return [...people, github];
}

/**
 * What the list says under its choices, where nothing else is said: why the people could not
 * be read, that nobody else can be asked, or that only the first hundred are listed.
 */
export function reviewersNote(list: ReviewerList | null, unread: string | null): string {
    if (unread !== null) {
        return `Who can be asked could not be read: ${unread}`;
    }
    if (list === null) {
        return "";
    }
    if (list.people.length === 0) {
        return "Nobody else can be asked here.";
    }
    return list.cut ? "Only the first hundred people are listed." : "";
}

/** GitHub's own words, and whom it would not ask, where GitHub refused to ask for a review. */
export interface ReviewRefusal {
    login: string;
    said: string;
}

/**
 * GitHub's refusal to ask for a review: the core says "mira-k was not asked to review #412: "
 * and what `gh` said. Nothing where the refusal is the core's own, or about a merge.
 */
export function reviewRefused(problem: string, number: number): ReviewRefusal | null {
    const found = new RegExp(`^(\\S+) was not asked to review #${number}: `).exec(problem);
    const login = found?.[1];
    if (!(found && login)) {
        return null;
    }
    return { login, said: problem.slice(found[0].length) };
}

/** Who was asked from the dialog, in words: "Asked mira-k and theo to review". */
export function askedSaid(asked: string[]): string {
    const last = asked.at(-1);
    if (last === undefined) {
        return "";
    }
    const before = asked.slice(0, -1);
    const who = before.length === 0 ? last : `${before.join(", ")} and ${last}`;
    return `Asked ${who} to review`;
}
