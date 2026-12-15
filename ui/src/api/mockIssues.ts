// The sample repositories' GitHub issues, as the core reads them through `gh` (`issues.rs`);
// those of a repository whose issues are on Linear or Jira are `mockTrackers.ts`'s:
// storefront has a handful, one of them its task `shop-142`'s, and sixty older closed ones, so
// that its closed list goes past the 50 a list holds and says how many there are in all;
// bonsai-lint has three, one of them what the sample watch started its task `issue-57` for; a
// few of each are assigned to the user or opened by them (`YOU`), and fsum is not on GitHub,
// so its list is empty and says why. Each issue counts its comments, as the list shows them.
// One issue's text holds HTML GitHub draws, HTML it does not, an HTML comment and an image, to
// check what the window draws of issue text, and that it says when it leaves something out.
// A GitHub issue is read by its number whatever the repository's source, as a task started for
// one before the repository moved to a tracker reads it (bonsai-lint's `issue-57`).

import { shownIssues } from "../issues";
import type { Api } from "./client";
import { MockSources } from "./mockTrackers";
import type { Issue, IssueComment, IssueDetail, IssueFilter, Project } from "./types";

/** The user's login on GitHub, in the sample. */
const YOU = "you";

/** How long the sample's `gh` takes to answer, in milliseconds. */
const ANSWERS_IN = 350;

const HOUR = 3_600_000;

/** When something changed, `hours` ago, as GitHub writes it. */
function hoursAgo(hours: number): string {
    return new Date(Date.now() - hours * HOUR).toISOString().replace(/\.\d+Z$/, "Z");
}

interface SampleIssue extends IssueDetail {
    /** The logins it mentions, for the filter of issues that mention the user. */
    mentions: string[];
}

function sample(
    project: string,
    issue: Omit<
        Issue,
        "key" | "url" | "updated_at" | "assigned_to_me" | "opened_by_me" | "comment_count"
    > & {
        hours: number;
    },
    body: string,
    extra: Partial<SampleIssue> = {},
): SampleIssue {
    const { hours, ...rest } = issue;
    const comments = extra.comments ?? [];
    return {
        ...rest,
        // GitHub's issues are known by their number alone.
        key: null,
        url: `https://github.com/example/${project}/issues/${issue.number}`,
        updated_at: hoursAgo(hours),
        // As the core tells them, by the login `gh api user` gives.
        assigned_to_me: issue.assignees.includes(YOU),
        opened_by_me: issue.author === YOU,
        // As GitHub counts them, those it hides included.
        comment_count: comments.length,
        created_at: hoursAgo(hours + 24 * 9),
        body,
        mentions: [],
        ...extra,
        comments,
    };
}

/** A comment by `author`, `hours` ago. */
function said(author: string, body: string, hours: number): IssueComment {
    return { author, body, created_at: hoursAgo(hours), hidden: null };
}

const OLD_PLACES = [
    "Cart",
    "Checkout",
    "Search",
    "Wishlist",
    "Footer",
    "Sitemap",
    "Order mail",
    "Account page",
    "Product gallery",
    "Price filter",
];
const OLD_FAULTS = [
    "is slow on phones",
    "shows a stray border",
    "breaks in Safari",
    "misses a translation",
    "logs an error",
    "loses its scroll position",
];

/**
 * Storefront's sixty older closed issues, #300 to #359, each a place and what was wrong with
 * it, every other one with a comment: enough that its closed list holds the 50 it asks for and
 * its head says how many there are in all.
 */
function olderClosed(): SampleIssue[] {
    return OLD_FAULTS.flatMap((fault, row) =>
        OLD_PLACES.map((place, column) => {
            const index = row * OLD_PLACES.length + column;
            const hours = 500 + index * 20;
            // A day before it last changed, when it was closed.
            const fixed = said("sam", "Fixed in the next release.", hours + 24);
            const comments = index % 2 === 0 ? [fixed] : [];
            return sample(
                "storefront",
                {
                    number: 300 + index,
                    title: `${place} ${fault}`,
                    state: "closed",
                    labels: index % 3 === 0 ? ["bug"] : [],
                    assignees: [],
                    author: index % 4 === 0 ? YOU : "mira",
                    hours,
                },
                `The ${place.toLowerCase()} ${fault}.`,
                { comments },
            );
        }),
    );
}

/**
 * What anyone can write in an issue: HTML GitHub draws (a folded part, keys), HTML it does not
 * (a script, a handler), a comment GitHub hides, an image, and a view's block, which stays code.
 */
const UNTRUSTED_BODY = [
    "<!-- Thanks for the report! Please fill in the steps below. -->",
    "After logging in, the browser goes back to `/login` and loops.",
    "",
    "**Steps**",
    "",
    "1. Open `/login?next=/login`",
    "2. Log in, pressing <kbd>⌘</kbd> <kbd>Enter</kbd> to send the form",
    "",
    "<details>",
    "<summary>Server log</summary>",
    "",
    "```",
    "302 /login?next=/login",
    "302 /login?next=/login",
    "```",
    "",
    "</details>",
    "",
    '<img src="x" onerror="alert(1)"> <script>alert("not run")</script>',
    "",
    "![screenshot of the loop](https://example.com/loop.png)",
    "",
    "```html-view",
    "<h1>Never drawn as a view</h1>",
    "```",
].join("\n");

const ISSUES: Record<string, SampleIssue[]> = {
    storefront: [
        sample(
            "storefront",
            {
                number: 431,
                title: "Checkout: accept discount codes in any case",
                state: "open",
                labels: ["enhancement"],
                assignees: [],
                author: "mira",
                hours: 2,
            },
            "`SUMMER10` works and `summer10` does not.",
            { comments: [said("sam", "Codes are stored in capitals, so this is one line.", 1)] },
        ),
        sample(
            "storefront",
            {
                number: 428,
                title: "Login redirect loops when `next` points at the login page",
                state: "open",
                labels: ["bug"],
                assignees: [YOU],
                author: "sam",
                hours: 5,
            },
            UNTRUSTED_BODY,
            {
                comments: [
                    {
                        author: "mira",
                        body: "Same on Safari. @you, could you take this one?",
                        created_at: hoursAgo(30),
                        hidden: null,
                    },
                    {
                        author: "bot-of-spam",
                        body: "",
                        created_at: hoursAgo(20),
                        hidden: "spam",
                    },
                    {
                        author: YOU,
                        body: "On it.",
                        created_at: hoursAgo(6),
                        hidden: null,
                    },
                ],
                mentions: [YOU],
            },
        ),
        sample(
            "storefront",
            {
                number: 425,
                title: "Invoice CSV export drops the VAT column",
                state: "open",
                labels: ["bug", "invoices"],
                assignees: [],
                author: YOU,
                hours: 26,
            },
            "Exports since 2.3 have no `vat` column. Accounting needs it by Friday.",
        ),
        sample(
            "storefront",
            {
                number: 410,
                title: "Search results: highlight the words searched for",
                state: "open",
                labels: ["good first issue"],
                assignees: [],
                author: "sam",
                hours: 50,
            },
            "Like GitHub does in its own search. cc @you",
            { mentions: [YOU] },
        ),
        sample(
            "storefront",
            {
                number: 402,
                title: "Move to the new payments API before March",
                state: "open",
                labels: ["chore"],
                assignees: ["mira"],
                author: "mira",
                hours: 120,
            },
            "The old one is switched off on 1 March.",
            {
                comments: [
                    said("sam", "Is there a sandbox for the new one yet?", 140),
                    said("mira", "Yes, keys are in the vault.", 125),
                ],
            },
        ),
        sample(
            "storefront",
            {
                number: 142,
                title: "Shop page shows prices in the wrong currency",
                state: "open",
                labels: ["bug"],
                assignees: [YOU],
                author: "sam",
                hours: 200,
            },
            "Switching the country to Germany keeps the prices in pounds.",
        ),
        sample(
            "storefront",
            {
                number: 419,
                title: "Add a dark mode that follows the system",
                state: "closed",
                labels: ["enhancement"],
                assignees: [YOU],
                author: "mira",
                hours: 48,
            },
            "Follow `prefers-color-scheme`.",
        ),
        sample(
            "storefront",
            {
                number: 398,
                title: "Product images load slowly on phones",
                state: "closed",
                labels: [],
                assignees: [],
                author: "sam",
                hours: 400,
            },
            "Fixed by serving them in WebP.",
        ),
        ...olderClosed(),
    ],
    "bonsai-lint": [
        sample(
            "bonsai-lint",
            {
                number: 88,
                title: "Support Rust",
                state: "open",
                labels: ["language"],
                assignees: [YOU],
                author: YOU,
                hours: 10,
            },
            "Functions, closures and match arms, counted as the other languages are.",
            { comments: [said("kim", "tree-sitter-rust would do the parsing.", 12)] },
        ),
        sample(
            "bonsai-lint",
            {
                number: 91,
                title: "A threshold per folder",
                state: "open",
                labels: [],
                assignees: [],
                author: "kim",
                hours: 70,
            },
            "Tests may nest deeper than the code they test.",
        ),
        // What the sample watch saw: it started the task `issue-57` (`mockWatches.ts`).
        sample(
            "bonsai-lint",
            {
                number: 57,
                title: "no-unused crashes on an empty file",
                state: "open",
                labels: ["bug"],
                assignees: [],
                author: "lee",
                hours: 26,
            },
            "Running `bonsai-lint` on an empty `.rs` file panics in `no-unused`.",
        ),
    ],
};

/** What `gh` says in a repository that is not on GitHub, as fsum is in the sample. */
const NOT_ON_GITHUB =
    "none of the git remotes configured for this repository point to a known GitHub host";

/** An issue as a list shows it: without what it says, its comments or whom it mentions. */
function listed(issue: SampleIssue): Issue {
    const { body: _body, comments: _comments, created_at: _created, mentions: _m, ...rest } = issue;
    return rest;
}

/** Whether `issue` is one of those `filter` asks for, as GitHub would pick them. */
function picked(issue: SampleIssue, filter: IssueFilter): boolean {
    const whose = {
        anyone: true,
        assigned: issue.assigned_to_me,
        authored: issue.opened_by_me,
        mentioned: issue.mentions.includes(YOU),
    }[filter.who];
    return whose && issue.state === filter.state;
}

function wait(): Promise<void> {
    return new Promise((done) => setTimeout(done, ANSWERS_IN));
}

function notFound(number: number): Error {
    return new Error(
        `GraphQL: Could not resolve to an issue or pull request with the number of ${number}. (repository.issue)`,
    );
}

/** A sample repository's issues as a list shows them; `undefined` for one not on GitHub. */
export function sampleIssues(project: string): Issue[] | undefined {
    return ISSUES[project]?.map(listed);
}

/** How long reading where a repository's issues are takes, in milliseconds: a row of the store. */
const SOURCE_READ_IN = 120;

type IssuesCalls =
    | "projectIssues"
    | "projectIssue"
    | "taskIssue"
    | "projectIssueSource"
    | "projectIssueSourceSet"
    | "trackerSignIns"
    | "trackerSignInStart"
    | "trackerSignInFinish"
    | "trackerSignOut"
    | "jiraSites";

export function issuesApi(projects: () => Project[]): Pick<Api, IssuesCalls> {
    const sources = new MockSources();
    const of = (project: string) => ISSUES[project];
    const one = (project: string, number: number) => {
        const found = of(project)?.find((issue) => issue.number === number);
        if (!found) {
            throw notFound(number);
        }
        return found;
    };
    /** `project`'s GitHub issues `filter` picks, as `gh` lists them. */
    const onGitHub = (project: string, filter: IssueFilter) => {
        const github = { kind: "github" } as const;
        const issues = of(project);
        if (!issues) {
            const unavailable = NOT_ON_GITHUB;
            return { issues: [], source: github, sign_in: null, unavailable, total: null };
        }
        const chosen = issues.filter((issue) => picked(issue, filter)).map(listed);
        const found = shownIssues(chosen, filter.search);
        // In the order GitHub lists them, the latest changed first.
        const latest = [...found].sort((a, b) => b.updated_at.localeCompare(a.updated_at));
        return {
            issues: latest.slice(0, filter.limit),
            source: github,
            sign_in: null,
            unavailable: null,
            total: found.length,
        };
    };
    const taskOf = (project: string, name: string) => {
        const tasks = projects().find((candidate) => candidate.name === project)?.tasks ?? [];
        return tasks.find((task) => task.name === name && !task.archived);
    };
    return {
        projectIssues: async (project, filter) => {
            await wait();
            return sources.list(project, filter) ?? onGitHub(project, filter);
        },
        projectIssue: async (project, issue) => {
            await wait();
            if (typeof issue === "string") {
                return sources.read(project, issue);
            }
            const { mentions: _mentions, ...detail } = one(project, issue);
            return structuredClone(detail);
        },
        taskIssue: async (project, name) => {
            await wait();
            const task = taskOf(project, name);
            const tracked = task?.tracker_issue;
            if (tracked) {
                const {
                    body: _b,
                    comments: _c,
                    created_at: _at,
                    ...issue
                } = sources.readTask(project, tracked);
                return issue;
            }
            const number = task?.issue;
            return number == null ? null : listed(one(project, number));
        },
        projectIssueSource: async (project) => {
            await new Promise((done) => setTimeout(done, SOURCE_READ_IN));
            return sources.of(project);
        },
        projectIssueSourceSet: async (project, source) => {
            await new Promise((done) => setTimeout(done, SOURCE_READ_IN));
            sources.put(project, source);
        },
        trackerSignIns: async () => {
            await new Promise((done) => setTimeout(done, SOURCE_READ_IN));
            return sources.signIns();
        },
        trackerSignInStart: async (tracker) => sources.signInStart(tracker),
        trackerSignInFinish: (id) => sources.signInFinish(id),
        trackerSignOut: async (tracker) => sources.signOut(tracker),
        jiraSites: async () => {
            await wait();
            return sources.sites();
        },
    };
}
