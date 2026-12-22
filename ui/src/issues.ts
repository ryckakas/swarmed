// A repository's issues in the window, from GitHub, a Linear team or a Jira project: the
// filters, what the list shows while the source is asked again and what it keeps of its own
// match once the source answers, the prompt a task started on an issue begins with, and how a
// task's issue is told. A GitHub issue is known by its number, `#12`; a tracker's by its key,
// `ENG-123` (`issueRef`). Pure, so it can be tested; the Issues view and the store only call
// these.

import type {
    Issue,
    IssueDetail,
    IssueFilter,
    IssueList,
    IssueRef,
    IssueSource,
    IssueState,
    IssueWho,
    JiraSite,
    Project,
    Task,
    Tracker,
    TrackerIssue,
    TrackerSignIn,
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

/** What an issue is known by: a tracker's key, such as `ENG-123`, else GitHub's number. */
export function issueRef(issue: Pick<Issue, "number" | "key">): IssueRef {
    return issue.key ?? issue.number;
}

/** An issue as the window names it: `#12` on GitHub, its key, `ENG-123`, on a tracker. */
export function refSaid(ref: IssueRef): string {
    return typeof ref === "number" ? `#${ref}` : ref;
}

/** The tracker a source is, or `null` for GitHub. */
export function trackerOf(source: IssueSource): Tracker | null {
    return source.kind === "github" ? null : source.kind;
}

/** Where issues are, by name: GitHub's (`null`), Linear or Jira. */
export function trackerWords(tracker: Tracker | null): string {
    if (tracker === null) {
        return "GitHub";
    }
    return tracker === "linear" ? "Linear" : "Jira";
}

/** A source by its name alone: "GitHub", "Linear" or "Jira". */
export function sourceWords(source: IssueSource): string {
    return trackerWords(trackerOf(source));
}

/** A source in full, as the Issues view says where its issues are from: "Linear, team ENG". */
export function sourceSaid(source: IssueSource): string {
    switch (source.kind) {
        case "github":
            return "GitHub";
        case "linear":
            return `Linear, team ${source.team}`;
        case "jira":
            return source.project === null
                ? `Jira, a JQL filter on ${source.site}`
                : `Jira, project ${source.project} on ${source.site}`;
    }
}

/**
 * The tracker's issue `issue` is, by its key, in a list from `source`; `null` for a GitHub one,
 * which is known by its number. An issue with no key is GitHub's whatever the source is, as a
 * task started for one before the repository moved to a tracker reads it.
 */
export function trackerIssueOf(
    issue: Pick<Issue, "key">,
    source: IssueSource,
): TrackerIssue | null {
    const tracker = trackerOf(source);
    return issue.key === null || tracker === null ? null : { tracker, key: issue.key };
}

const ANYONE: [IssueWho, string] = ["anyone", "Anyone's"];
const ASSIGNED: [IssueWho, string] = ["assigned", "Assigned to me"];

/**
 * Whose issues, as the menu offers them for `source`: all four on GitHub; anyone's and those
 * assigned to the user on Linear; and on Jira those the user reported too. The core answers
 * any other with a reason.
 */
export function whoChoices(source: IssueSource): [IssueWho, string][] {
    switch (source.kind) {
        case "github":
            return [ANYONE, ASSIGNED, ["authored", "Opened by me"], ["mentioned", "Mentioning me"]];
        case "linear":
            return [ANYONE, ASSIGNED];
        case "jira":
            return [ANYONE, ASSIGNED, ["authored", "Reported by me"]];
    }
}

/** `filter` as `source` can ask it: whose issues set back to anyone's where it is not offered. */
export function filterFor(filter: IssueFilter, source: IssueSource): IssueFilter {
    const offered = whoChoices(source).some(([who]) => who === filter.who);
    return offered ? filter : { ...filter, who: FIRST_FILTER.who };
}

/** What the search box shows before anything is typed: GitHub's syntax only where it is read. */
export function searchHint(source: IssueSource | null): string {
    return source === null || source.kind === "github" ? "label:bug login" : "login loop";
}

/** Open ones or closed ones, as the menu offers them. */
export const STATE_CHOICES: [IssueState, string][] = [
    ["open", "Open"],
    ["closed", "Closed"],
];

/** What an issue is found by among those listed: its number or key, title, labels and author. */
function foundBy(issue: Issue): string {
    const ref = refSaid(issueRef(issue));
    return [ref, issue.title, ...issue.labels, issue.author].join(" ").toLowerCase();
}

/** The Jira site a source lists from, by its hostname; `null` for GitHub, Linear or none. */
export function jiraSiteOf(source: IssueSource | null): string | null {
    return source?.kind === "jira" ? source.site : null;
}

/**
 * A Jira issue's key, by its shape alone: a letter, then letters, digits or underscores, a dash
 * and digits, in any case. The core also limits how long one is (`key_checked`).
 */
export const ISSUE_KEY = /^[A-Za-z][A-Za-z0-9_]*-\d+$/;

/** Where a Jira site shows an issue: `/browse/<KEY>`, or `/jira/browse/<KEY>`, a `/` after. */
const BROWSE = /^\/(?:jira\/)?browse\/([^/]+)\/?$/;

/** `text` read as an address; `null` for text that is none. */
function addressIn(text: string): URL | null {
    try {
        return new URL(text);
    } catch {
        return null;
    }
}

/**
 * The key of the issue whose address on the Jira site `site` is `word`, as it is written there:
 * `TEAM-123` for `https://acme.atlassian.net/browse/TEAM-123`, also under `/jira`, a query or
 * fragment allowed. Its host is read in any case, its path only as Jira writes it. `null` for
 * any other word, an address on another site among them.
 */
export function addressKey(word: string, site: string | null): string | null {
    const address = addressIn(word);
    if (site === null || address === null) {
        return null;
    }
    const web = address.protocol === "https:" || address.protocol === "http:";
    if (!web || address.hostname !== site.toLowerCase()) {
        return null;
    }
    const key = BROWSE.exec(address.pathname)?.[1];
    return key !== undefined && ISSUE_KEY.test(key) ? key : null;
}

/**
 * A word typed as the window matches it, lower-cased: found anywhere in what an issue is found
 * by, or, for an issue's address, its key, which picks that issue alone (`whole`).
 */
interface WordMatched {
    word: string;
    whole: boolean;
}

/**
 * A word typed as the window matches it: an issue's address on the Jira site `site` as its key,
 * a `#` before a number left off; `null` for a word left to the source, one holding a `:` such
 * as GitHub's `label:bug` or an address elsewhere.
 */
function wordMatched(typed: string, site: string | null): WordMatched | null {
    const key = addressKey(typed, site);
    if (key !== null) {
        return { word: key.toLowerCase(), whole: true };
    }
    const word = typed.toLowerCase();
    return word.includes(":") ? null : { word: word.replace(/^#/, ""), whole: false };
}

/** The words typed, each as `wordMatched` takes it. */
function typedWords(typed: string, site: string | null): (WordMatched | null)[] {
    return typed
        .split(/\s+/)
        .filter((word) => word !== "")
        .map((word) => wordMatched(word, site));
}

/** Whether `issue` holds every one of `words`, as the window matches them. */
function holdsAll(issue: Issue, words: WordMatched[]): boolean {
    const text = foundBy(issue);
    const ref = refSaid(issueRef(issue)).toLowerCase();
    return words.every(({ word, whole }) => (whole ? ref === word : text.includes(word)));
}

/**
 * The issues of a list that hold every word typed, for the list to show at once while the
 * source is asked again with the words. A key typed is found whole or in part; an issue's
 * address on the Jira site `site` finds the issue of its key alone. A word in GitHub's own
 * syntax, such as `label:bug`, or any other holding a `:`, is left to the source: it holds back
 * nothing here.
 */
export function shownIssues<T extends Issue>(
    issues: T[],
    typed: string,
    site: string | null = null,
): T[] {
    const words = typedWords(typed, site).filter((word) => word !== null);
    if (words.length === 0) {
        return issues;
    }
    return issues.filter((issue) => holdsAll(issue, words));
}

/** A list the Issues view read, and the filter it was read under. */
export interface ListRead {
    filter: IssueFilter;
    list: IssueList;
}

/** Whether lists read under filters `a` and `b` hold the same issues before words narrow them. */
function sameAsked(a: IssueFilter, b: IssueFilter): boolean {
    return a.who === b.who && a.state === b.state && a.limit === b.limit;
}

/**
 * The filter to read the list for no words with, beside the list for `filter`, so that the
 * Issues view can keep its own matches the source's answer leaves out (`keptListed`): when
 * words are typed and `unsearched`, the list kept for no words, is none, out of date (pass
 * `null` once the view is asked to read again, as by Refresh or a sign-in) or for other issues
 * (whose, open or closed, how many). `null` when no such read is needed, as for no words, whose
 * own list is that list.
 */
export function unsearchedFilter(
    filter: IssueFilter,
    unsearched: ListRead | null,
): IssueFilter | null {
    if (filter.search.trim() === "") {
        return null;
    }
    const kept = unsearched !== null && sameAsked(unsearched.filter, filter);
    return kept ? null : { ...filter, search: "" };
}

/**
 * The list for no words a reading gives: its answer `list` itself, read under `filter`, for no
 * words, else `none`, read beside it under `bare` (`unsearchedFilter`); `null` where it gave
 * none, as when that one was not asked for or could not be read.
 */
export function unsearchedRead(
    filter: IssueFilter,
    list: IssueList,
    bare: IssueFilter | null,
    none: IssueList | null,
): ListRead | null {
    if (filter.search.trim() === "") {
        return { filter, list };
    }
    return bare !== null && none !== null ? { filter: bare, list: none } : null;
}

/**
 * The list issues may be added from to `list`, read under `filter`: that of `unsearched`, when
 * it was read for the same issues and both lists could be read; else `null`.
 */
function addableFrom(
    list: IssueList,
    unsearched: ListRead | null,
    filter: IssueFilter,
): IssueList | null {
    if (unsearched === null || !sameAsked(unsearched.filter, filter)) {
        return null;
    }
    const readable = list.unavailable === null && unsearched.list.unavailable === null;
    return readable ? unsearched.list : null;
}

/** The words typed, as the window matches them; `null` when any is left to the source. */
function localWords(typed: string, site: string | null): WordMatched[] | null {
    const words = typedWords(typed, site);
    return words.every((word) => word !== null) ? words : null;
}

/** When an issue last changed, for ordering; one whose time cannot be read is the oldest. */
function changedAt(issue: Issue): number {
    const at = Date.parse(issue.updated_at);
    return Number.isNaN(at) ? Number.NEGATIVE_INFINITY : at;
}

/** The latest changed first, as the core lists them; of those changed together, the newest. */
function latestFirst(a: Issue, b: Issue): number {
    const [first, second] = [changedAt(a), changedAt(b)];
    return first === second ? b.number - a.number : second - first;
}

/**
 * The list the Issues view holds: the source's answer `list`, read under `filter`, with the
 * issues of `unsearched` (the list last read for no words, with its filter) that hold every
 * word typed, as `shownIssues` matches them, and that `list` left out. A source matches words
 * its own way (Jira whole words, and never a key), so its answer may leave out what the
 * window's own match found: the list never shows fewer than that. With no word typed, the
 * list for no words is the list, as it was read. Nothing is added while a word is left to the
 * source (GitHub's `label:bug`), from a list read for other issues (whose, open or closed, how
 * many), or where either list could not be read. Once any is added, the latest changed come
 * first and a total counts at least those held; else `list` is returned as it is.
 */
export function keptListed(
    list: IssueList,
    unsearched: ListRead | null,
    filter: IssueFilter,
    typed: string,
): IssueList {
    const from = addableFrom(list, unsearched, filter);
    const words = localWords(typed, jiraSiteOf(list.source));
    if (from === null || words === null) {
        return list;
    }
    if (words.length === 0) {
        return from;
    }
    const held = new Set(list.issues.map((issue) => refSaid(issueRef(issue))));
    const added = from.issues.filter(
        (issue) => !held.has(refSaid(issueRef(issue))) && holdsAll(issue, words),
    );
    if (added.length === 0) {
        return list;
    }
    const issues = [...list.issues, ...added].sort(latestFirst);
    const total = list.total === null ? null : Math.max(list.total, issues.length);
    return { ...list, issues, total };
}

/**
 * How the agent is asked to read an issue: with `gh`, comments included, on GitHub; with a tool
 * of the tracker's it has, or at the issue's address, on Linear or Jira, whose sign-in is
 * Swarmed's and never the agent's.
 */
function readWith(ref: IssueRef, tracker: Tracker | null): string {
    if (tracker === null) {
        return `Read it first, with its comments: \`gh issue view ${ref} --comments\`.`;
    }
    return `Read it first, with a ${trackerWords(tracker)} tool you have, or at its address.`;
}

/**
 * The prompt a task started on an issue begins with: the issue's title and its number or key,
 * its address, and a line asking the agent to read it: with `gh` on GitHub, with a tracker's
 * tool it has or at its address on Linear or Jira. The title comes first, since a session is
 * titled after its first line, and a task named without a model after its first words. What the
 * issue says is not pasted in: the agent reads it as it reads anything else, and the user reads
 * this before sending it.
 */
export function issuePrompt(
    issue: Pick<Issue, "number" | "key" | "title" | "url">,
    tracker: Tracker | null,
): string {
    const ref = tracker === null ? issue.number : issueRef(issue);
    return [
        `${issue.title} (issue ${refSaid(ref)})`,
        issue.url,
        "",
        `Work on this issue of the repository. ${readWith(ref, tracker)}`,
    ].join("\n");
}

/** The repository whose issues the Issues view lists, and the issue it opens on, if any. */
export interface IssuesTarget {
    project: string;
    /** GitHub's number, or a tracker's key. */
    issue: IssueRef | null;
}

/** The issue a new task is started for, as the new-task view of a repository keeps it. */
export interface IssueLink {
    /** GitHub's number; for a tracker's issue, its key's number. */
    number: number;
    /** The Linear or Jira issue it is, by its key; `null` for GitHub's, known by `number`. */
    tracker_issue: TrackerIssue | null;
    title: string;
    /** The prompt that was put into the box for it, as it was put there. */
    prompt: string;
}

/** What a link's issue is known by: its tracker's key, else GitHub's number. */
export function linkRef(link: Pick<IssueLink, "number" | "tracker_issue">): IssueRef {
    return link.tracker_issue?.key ?? link.number;
}

/**
 * What a new task records of the issue it is for: GitHub's number as `issue`, a tracker's key
 * as `tracker_issue`, never both.
 */
export function linkedIssue(link: Pick<IssueLink, "number" | "tracker_issue"> | null): {
    issue: number | null;
    tracker_issue: TrackerIssue | null;
} {
    if (link === null) {
        return { issue: null, tracker_issue: null };
    }
    const tracked = link.tracker_issue;
    return { issue: tracked === null ? link.number : null, tracker_issue: tracked };
}

/** What a task's issue is known by: its tracker's key, else GitHub's number; `null` for none. */
export function taskIssueRef(task: Pick<Task, "issue" | "tracker_issue">): IssueRef | null {
    return task.tracker_issue?.key ?? task.issue;
}

/** Where a task's issue is, by name: "GitHub", "Linear" or "Jira". */
export function taskIssueWords(task: Pick<Task, "tracker_issue">): string {
    return trackerWords(task.tracker_issue?.tracker ?? null);
}

/**
 * Where a task's issue can be read whole: in its repository's Issues view (`view`), or only on
 * its tracker (`elsewhere`), for a Linear or Jira issue whose repository lists its issues from
 * elsewhere now (`source`), where the Issues view would refuse its key. GitHub's issue is read in
 * the view whatever the source, by its number; so is any while the source cannot be read.
 */
export function taskIssueWhere(
    task: Pick<Task, "tracker_issue">,
    source: IssueSource | null,
): "view" | "elsewhere" {
    const tracked = task.tracker_issue;
    if (tracked === null || source === null) {
        return "view";
    }
    return trackerOf(source) === tracked.tracker ? "view" : "elsewhere";
}

/**
 * What the task panel says of a task's Linear or Jira issue whose repository lists its issues
 * from elsewhere now: "a Linear issue, while bonsai-lint's issues are listed from GitHub now".
 */
export function elsewhereSaid(
    task: Pick<Task, "tracker_issue">,
    source: IssueSource,
    project: string,
): string {
    const where = taskIssueWords(task);
    return `a ${where} issue, while ${project}'s issues are listed from ${sourceWords(source)} now`;
}

/**
 * What the new-task box holds once an issue's prompt is put in. An empty box, or one holding
 * only the prompt of the issue it was opened for before, gets the new prompt; anything the user
 * typed stays, under it.
 */
export function withIssuePrompt(
    typed: string,
    before: Pick<IssueLink, "prompt"> | null,
    prompt: string,
): string {
    const kept = typed.trim();
    if (kept === "" || kept === before?.prompt.trim()) {
        return prompt;
    }
    return `${prompt}\n\n${kept}`;
}

/** The link a new task keeps to `issue`, listed from `source`, with the prompt put in for it. */
export function issueLink(
    issue: Pick<Issue, "number" | "key" | "title" | "url">,
    source: IssueSource,
): IssueLink {
    const tracked = trackerIssueOf(issue, source);
    return {
        number: issue.number,
        tracker_issue: tracked,
        title: issue.title,
        prompt: issuePrompt(issue, tracked?.tracker ?? null),
    };
}

/**
 * The repository whose issues the keyboard opens: that of the session on screen, else that of
 * the new-task view, else the first one there is. The chats and the groups have none.
 */
export function issuesRepository(
    projects: Project[],
    selectedSessionId: number | null,
    draftProject: string | null,
): string | null {
    const session = findSession(projects, selectedSessionId);
    const home = session && findSessionHome(projects, session);
    const repositories = projects.filter((project) => !(project.chats || project.group));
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
 * What the Issues view's list shows: skeleton rows while the source is asked and none of what
 * it gave matches yet (`reading`), the issues (`rows`), why none can be listed, that none
 * matches, or nothing where the first reading failed, which was reported (`failed`). `asking`
 * is whether the source is asked or about to be, for words typed: "none" is not said meanwhile.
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
 * What the Issues view's head says while the source is asked, by its name ("Asking Linear…"),
 * as the list or else `source` says it: the first time, beside the skeleton rows, and again,
 * beside what the list held, which stays as it was, never dimmed. Before the source is known,
 * only that it asks.
 */
export function issuesAsking(
    list: IssueList | null,
    reading: boolean,
    source: IssueSource | null,
): string | null {
    if (!reading) {
        return null;
    }
    const from = list?.source ?? source;
    const asked = from === null ? "Asking" : `Asking ${sourceWords(from)}`;
    return list === null ? `${asked}…` : `${asked} again…`;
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
 * none, as GitHub's own list says nothing. Nothing either when they were not counted, as a
 * tracker's are not, which is never said as none.
 */
export function issueComments(count: number | null): string {
    if (count === null || count === 0) {
        return "";
    }
    return count === 1 ? "1 comment" : `${count} comments`;
}

/** The letter a comment's author is drawn as: never a picture, which would be loaded from afar. */
export function authorLetter(author: string): string {
    return author.trim().charAt(0).toUpperCase() || "?";
}

/**
 * The tasks of `project` started for issue `ref`, GitHub's number or a tracker's key, which the
 * issue's row names: removed ones left out, and those put away kept, as the work done for it.
 */
export function issueTasks(project: Project | undefined, ref: IssueRef): Task[] {
    return project?.tasks.filter((task) => taskIssueRef(task) === ref && !task.archived) ?? [];
}

/** What the task panel says of the issue a task is for: its number or key, state and title. */
export function issueSaid(ref: IssueRef, issue: Issue | null): string {
    if (issue === null) {
        return `Issue ${refSaid(ref)}`;
    }
    const state = issue.state === "closed" ? "closed" : "open";
    return `Issue ${refSaid(ref)}, ${state}: ${issue.title}`;
}

/** How the Issues from form holds a source while it is chosen: every field kept as typed. */
export interface SourceDraft {
    kind: IssueSource["kind"];
    /** The Linear team. */
    team: string;
    /** The Jira site, by its hostname. */
    site: string;
    /** Whether a Jira source is a project or a JQL filter. */
    jiraBy: "project" | "jql";
    project: string;
    jql: string;
}

/** The form for `source` as it is. */
export function sourceDraft(source: IssueSource): SourceDraft {
    const draft: SourceDraft = {
        kind: source.kind,
        team: "",
        site: "",
        jiraBy: "project",
        project: "",
        jql: "",
    };
    if (source.kind === "linear") {
        return { ...draft, team: source.team };
    }
    if (source.kind === "jira") {
        const jiraBy = source.jql === null ? "project" : "jql";
        const { site } = source;
        return { ...draft, site, jiraBy, project: source.project ?? "", jql: source.jql ?? "" };
    }
    return draft;
}

/**
 * The source the form holds: a Linear team as typed (its key, name or id), a Jira site and a
 * project's key in capitals, as Jira writes it, or a JQL filter; `null` while what it needs is
 * empty. The core checks the rest, and says what it refuses.
 */
export function draftSource(draft: SourceDraft): IssueSource | null {
    const team = draft.team.trim();
    switch (draft.kind) {
        case "github":
            return { kind: "github" };
        case "linear":
            return team === "" ? null : { kind: "linear", team };
        case "jira":
            return jiraSource(draft);
    }
}

/** The Jira source the form holds: a site, and a project or a JQL filter; `null` while empty. */
function jiraSource(draft: SourceDraft): IssueSource | null {
    const site = draft.site.trim();
    const project = draft.project.trim().toUpperCase();
    const jql = draft.jql.trim();
    const byProject = draft.jiraBy === "project";
    if (site === "" || (byProject ? project : jql) === "") {
        return null;
    }
    return byProject
        ? { kind: "jira", site, project, jql: null }
        : { kind: "jira", site, project: null, jql };
}

/** Whether two sources are the same, field by field. */
export function sameSource(a: IssueSource, b: IssueSource): boolean {
    return JSON.stringify(sourceDraft(a)) === JSON.stringify(sourceDraft(b));
}

/** A Jira site as a source keeps it: its address's hostname. */
export function siteHost(site: Pick<JiraSite, "url">): string {
    try {
        return new URL(site.url).hostname;
    } catch {
        return site.url;
    }
}

/**
 * The Jira sites to pick from, by hostname, named as Atlassian names them where that is more
 * than the hostname says; `chosen` kept among them even when the sign-in no longer lists it, so
 * that a source is shown as it is.
 */
export function siteChoices(sites: JiraSite[], chosen: string): [string, string][] {
    const listed = sites.map((site): [string, string] => {
        const host = siteHost(site);
        const plain = site.name === "" || host.startsWith(`${site.name}.`);
        return [host, plain ? host : `${site.name} (${host})`];
    });
    const kept = chosen === "" || listed.some(([host]) => host === chosen);
    return kept ? listed : [[chosen, chosen], ...listed];
}

/**
 * Whether Swarmed is signed in to a tracker, in words: "Signed in as Ada", "Signed in" when the
 * tracker gave no name (Atlassian gives none), "Not signed in".
 */
export function signInSaid(signIn: Pick<TrackerSignIn, "who">): string {
    if (signIn.who === null) {
        return "Not signed in";
    }
    return signIn.who === "" ? "Signed in" : `Signed in as ${signIn.who}`;
}
