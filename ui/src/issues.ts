// A repository's GitHub issues in the window: the filters, what the list shows while GitHub is
// asked again, the prompt a task started on an issue begins with, and how a task's issue is
// told. Pure, so it can be tested; the Issues view and the store only call these.

import type {
    Issue,
    IssueDetail,
    IssueFilter,
    IssueList,
    IssueState,
    IssueWho,
    Project,
    Task,
} from "./api/types";
import { age } from "./cleanup";
import type { PillTone } from "./components/Pill";
import { findSession, findSessionHome } from "./tree";

/** What the Issues view starts on: everyone's open issues, the latest changed first. */
export const FIRST_FILTER: IssueFilter = { who: "anyone", state: "open", search: "", limit: 50 };

/**
 * Whether a click beside the Issues view closes it: only while nothing is typed in its search
 * box and its filters are as it opened, so that a slip of the pointer loses nothing chosen.
 */
export function issuesCloseBeside(filter: IssueFilter, typed: string): boolean {
    const chosen = filter.who !== FIRST_FILTER.who || filter.state !== FIRST_FILTER.state;
    return typed.trim() === "" && !chosen;
}

/** Whose issues, as the menu offers them. */
export const WHO_CHOICES: [IssueWho, string][] = [
    ["anyone", "Anyone's"],
    ["assigned", "Assigned to me"],
    ["authored", "Opened by me"],
    ["mentioned", "Mentioning me"],
];

/** Open ones or closed ones, as the menu offers them. */
export const STATE_CHOICES: [IssueState, string][] = [
    ["open", "Open"],
    ["closed", "Closed"],
];

/** What an issue is found by among those listed: its number, title, labels and author. */
function foundBy(issue: Issue): string {
    return [`#${issue.number}`, issue.title, ...issue.labels, issue.author].join(" ").toLowerCase();
}

/**
 * The issues of a list that hold every word typed, for the list to show at once while GitHub
 * is asked again with the words. A word in GitHub's own syntax, such as `label:bug`, is left
 * to GitHub: it holds back nothing here.
 */
export function shownIssues(issues: Issue[], typed: string): Issue[] {
    const words = typed
        .toLowerCase()
        .split(/\s+/)
        .filter((word) => word !== "" && !word.includes(":"));
    if (words.length === 0) {
        return issues;
    }
    return issues.filter((issue) => {
        const text = foundBy(issue);
        return words.every((word) => text.includes(word.replace(/^#/, "")));
    });
}

/**
 * The prompt a task started on an issue begins with: the issue's title and number, its address,
 * and a line asking the agent to read it, comments included, with `gh`. The title comes first,
 * since a session is titled after its first line, and a task named without a model after its
 * first words. What the issue says is not pasted in: the agent reads it as it reads anything
 * else, and the user reads this before sending it.
 */
export function issuePrompt(issue: Pick<Issue, "number" | "title" | "url">): string {
    return [
        `${issue.title} (issue #${issue.number})`,
        issue.url,
        "",
        `Work on this issue of the repository. Read it first, with its comments: \`gh issue view ${issue.number} --comments\`.`,
    ].join("\n");
}

/** The repository whose issues the Issues view lists, and the issue it opens on, if any. */
export interface IssuesTarget {
    project: string;
    issue: number | null;
}

/** The issue a new task is started for, as the new-task view of a repository keeps it. */
export interface IssueLink {
    number: number;
    title: string;
    /** The prompt that was put into the box for it, as it was put there. */
    prompt: string;
}

/**
 * What the new-task box holds once an issue's prompt is put in. An empty box, or one holding
 * only the prompt of the issue it was opened for before, gets the new prompt; anything the user
 * typed stays, under it.
 */
export function withIssuePrompt(typed: string, before: IssueLink | null, prompt: string): string {
    const kept = typed.trim();
    if (kept === "" || kept === before?.prompt.trim()) {
        return prompt;
    }
    return `${prompt}\n\n${kept}`;
}

/** The link a new task keeps to `issue`, with the prompt put in for it. */
export function issueLink(issue: Pick<Issue, "number" | "title" | "url">): IssueLink {
    return { number: issue.number, title: issue.title, prompt: issuePrompt(issue) };
}

/**
 * The repository whose issues the keyboard opens: that of the session on screen, else that of
 * the new-task view, else the first one there is. The chats have none.
 */
export function issuesRepository(
    projects: Project[],
    selectedSessionId: number | null,
    draftProject: string | null,
): string | null {
    const session = findSession(projects, selectedSessionId);
    const home = session && findSessionHome(projects, session);
    const repositories = projects.filter((project) => !project.chats);
    const named = (name: string | null | undefined) =>
        repositories.find((project) => project.name === name)?.name;
    const first = repositories[0]?.name;
    return named(home?.project.name) ?? named(draftProject) ?? first ?? null;
}

/** How long ago GitHub's moment `at` was, as people say it; `null` for one it did not give. */
export function ageOf(at: string, now: number): string | null {
    const moment = Date.parse(at);
    return Number.isNaN(moment) ? null : age(moment / 1000, now);
}

/** One part of what a list says of an issue, and whether it says the issue is the user's. */
export interface IssueRowPart {
    said: string;
    yours: boolean;
}

/**
 * Who opened an issue, whether it is assigned to the user, and when it last changed, as a list
 * says it after the issue's number and labels: "sam · assigned to you · changed today", or "by
 * you" for one the user opened. Nothing it does not know. Its state is its icon.
 */
export function issueWhoAndWhen(issue: Issue, now: number): IssueRowPart[] {
    const changed = ageOf(issue.updated_at, now);
    const who = issue.opened_by_me ? "by you" : issue.author;
    const parts: IssueRowPart[] = [
        { said: who, yours: issue.opened_by_me },
        { said: issue.assigned_to_me ? "assigned to you" : "", yours: true },
        { said: changed === null ? "" : `changed ${changed}`, yours: false },
    ];
    return parts.filter((part) => part.said !== "");
}

/**
 * Who opened an issue and when, as its header says it: "opened by sam 3 days ago", or "opened by
 * you" for one the user opened.
 */
export function issueOpened(issue: IssueDetail, now: number): string {
    const author = issue.author === "" ? "a deleted account" : issue.author;
    const by = issue.opened_by_me ? "you" : author;
    const when = ageOf(issue.created_at, now);
    return when === null ? `opened by ${by}` : `opened by ${by} ${when}`;
}

/**
 * What a label's pill is coloured by: what it means, never the colour GitHub gives it, which
 * the window does not take from anyone. A bug is clay, an enhancement sky, a good first issue
 * moss; any other label is only outlined.
 */
export function labelTone(label: string): PillTone {
    return LABEL_TONES[label.trim().toLowerCase()] ?? "outline";
}

const LABEL_TONES: Partial<Record<string, PillTone>> = {
    bug: "clay",
    enhancement: "sky",
    "good first issue": "moss",
};

/**
 * How many issues a list's filter picks, as a count says it: how many there are in all, which
 * may be more than the list holds. When GitHub could not say, one at the limit asked for may
 * stand for more, so it says "50+".
 */
export function issueCount(list: Pick<IssueList, "issues" | "total">, limit: number): string {
    if (list.total !== null) {
        return `${list.total}`;
    }
    const listed = list.issues.length;
    return listed >= limit ? `${limit}+` : `${listed}`;
}

/**
 * What the Issues view's list shows: skeleton rows while GitHub is asked and none of what it
 * gave matches yet (`reading`), the issues (`rows`), why none can be listed, that none matches,
 * or nothing where the first reading failed, which was reported (`failed`). `asking` is whether
 * GitHub is asked or about to be, for words typed: "none" is never said before it answers.
 */
export type IssueRowsShown = "reading" | "failed" | "unavailable" | "none" | "rows";

/** What the list shows of `list`, of which `shown` issues match what is typed. */
export function issueRowsShown(
    list: Pick<IssueList, "unavailable"> | null,
    shown: number,
    asking: boolean,
): IssueRowsShown {
    if (list === null) {
        return asking ? "reading" : "failed";
    }
    if (list.unavailable !== null) {
        return "unavailable";
    }
    if (shown > 0) {
        return "rows";
    }
    return asking ? "reading" : "none";
}

/**
 * What the Issues view's head says while GitHub is asked: the first time, beside the skeleton
 * rows, and again, beside what the list held, which stays as it was, never dimmed.
 */
export function issuesAsking(list: IssueList | null, reading: boolean): string | null {
    if (!reading) {
        return null;
    }
    return list === null ? "Asking GitHub…" : "Asking GitHub again…";
}

/**
 * What a list says under its issues when its filter picks more than it holds: "50 of 230
 * listed; search to find the others". Nothing when it holds them all, or when how many there
 * are could not be read.
 */
export function issuesBeyond(list: Pick<IssueList, "issues" | "total">): string | null {
    const listed = list.issues.length;
    if (list.total === null || list.total <= listed) {
        return null;
    }
    return `${listed} of ${list.total} listed; search to find the others`;
}

/**
 * How many comments an issue has, as its row says it: "1 comment", "4 comments", or nothing for
 * none, as GitHub's own list says nothing. Nothing either when GitHub could not count them,
 * which is never said as none.
 */
export function issueComments(count: number | null): string {
    if (count === null || count === 0) {
        return "";
    }
    return count === 1 ? "1 comment" : `${count} comments`;
}

/** The letter a comment's author is drawn as: never a picture, which would be loaded from GitHub. */
export function authorLetter(author: string): string {
    return author.trim().charAt(0).toUpperCase() || "?";
}

/**
 * The tasks of `project` started for issue `number`, which the issue's row names: removed ones
 * left out, and those put away kept, as the work done for it.
 */
export function issueTasks(project: Project | undefined, number: number): Task[] {
    return project?.tasks.filter((task) => task.issue === number && !task.archived) ?? [];
}

/** What the task panel says of the issue a task is for: its number, state and title. */
export function issueSaid(number: number, issue: Issue | null): string {
    if (issue === null) {
        return `Issue #${number}`;
    }
    const state = issue.state === "closed" ? "closed" : "open";
    return `Issue #${number}, ${state}: ${issue.title}`;
}
