// The sample's Linear and Jira issues, as the core reads them through the trackers' MCP servers
// (`issues/linear.rs`, `issues/jira.rs`), Swarmed's sign-in to each (`trackers/sign_in.rs`),
// and where each sample repository keeps its issues (`IssueSource`): bonsai-lint in the Linear
// team `BON`, whose `BON-12` its task `rule-engine` was started for; the others on GitHub
// (`mockIssues.ts`). Linear is signed in as `SAMPLE_USER` as the window opens, Jira is not: a
// list from a tracker signed out of is empty, says so and names the tracker to sign in to, and
// signing in finishes after `SIGN_IN_TAKES`, as though the browser came back. The Jira sites
// are read only while signed in to Jira. Setting a repository's source in the Issues view lists
// that source's samples, keyed by its team or project; a Jira JQL filter lists the project it
// names, else `OPS`'s. A tracker counts no comments and no total, and marks an issue the user's
// only in a list of their own, as the core does. One Jira issue holds an attachment, which
// Atlassian's server writes as a word. Words typed are matched as each tracker matches them:
// Linear's as the window does (`shownIssues`), Jira's as the core asks Jira (`jql_for`), where
// one key or an issue's address on the site picks that issue, and any other word made of
// letters and digits has to start a word of the title or body, so `voice` finds no invoice.

import { CHATS } from "../chats";
import { addressKey, shownIssues } from "../issues";
import type {
    Issue,
    IssueComment,
    IssueDetail,
    IssueFilter,
    IssueList,
    IssueSource,
    JiraSite,
    SignInStart,
    Tracker,
    TrackerIssue,
    TrackerSignIn,
} from "./types";

/** The user, as the trackers' samples name them. */
const YOU = "you";

const HOUR = 3_600_000;

/** When something changed, `hours` ago, as the trackers write it. */
function hoursAgo(hours: number): string {
    return new Date(Date.now() - hours * HOUR).toISOString().replace(/\.\d+Z$/, "Z");
}

/** A tracker's sample issue, by its key's number, before it is named for a team or project. */
interface TrackerSample {
    number: number;
    title: string;
    state: Issue["state"];
    labels: string[];
    assignees: string[];
    author: string;
    hours: number;
    body: string;
    comments: [author: string, body: string, hours: number][];
}

const LINEAR: TrackerSample[] = [
    {
        number: 12,
        title: "Rule engine: load rules from plugins",
        state: "open",
        labels: ["Feature"],
        assignees: [YOU],
        author: "kim",
        hours: 3,
        body: [
            "Rules live in the binary today. Load them from plugins instead, so that a team can",
            "keep its own rules beside its code.",
            "",
            "- [ ] A plugin API",
            "- [ ] Load rules found in `.bonsai/rules`",
        ].join("\n"),
        comments: [["lee", "Could the built-in rules be plugins too?", 2]],
    },
    {
        number: 15,
        title: "Crash on files that start with a byte order mark",
        state: "open",
        labels: ["Bug"],
        assignees: [],
        author: "lee",
        hours: 20,
        body: "A UTF-8 file with a BOM panics in the tokenizer.",
        comments: [],
    },
    {
        number: 14,
        title: "Report results as SARIF",
        state: "open",
        labels: ["Feature"],
        assignees: [],
        author: YOU,
        hours: 46,
        body: "So that code scanning can show them on pull requests.",
        comments: [],
    },
    {
        number: 9,
        title: "Write the rule authoring guide",
        state: "closed",
        labels: ["Docs"],
        assignees: [YOU],
        author: "kim",
        hours: 120,
        body: "Done in the docs folder.",
        comments: [],
    },
    {
        number: 7,
        title: "Drop support for Node 18",
        state: "closed",
        labels: [],
        assignees: [],
        author: "lee",
        hours: 300,
        body: "Cancelled: it is still asked for.",
        comments: [],
    },
];

const JIRA: TrackerSample[] = [
    {
        number: 101,
        title: "Checkout times out on slow card readers",
        state: "open",
        labels: ["checkout"],
        assignees: [YOU],
        author: "dana",
        hours: 4,
        body: [
            "## Steps",
            "",
            "1. Pay with a reader on a slow line",
            "2. Wait thirty seconds",
            "",
            "The page gives up before the reader answers. (attachment)",
        ].join("\n"),
        comments: [["dana", "Seen in two shops this week.", 3]],
    },
    {
        number: 98,
        title: "Add a VAT number field to the invoice address",
        state: "open",
        labels: ["invoices"],
        assignees: [],
        author: YOU,
        hours: 30,
        body: "Business customers need it on every invoice.",
        comments: [],
    },
    {
        number: 95,
        title: "Search ignores accents",
        state: "open",
        labels: ["search"],
        assignees: [],
        author: "omar",
        hours: 70,
        body: "Searching for `creme` does not find `crème`.",
        comments: [],
    },
    {
        number: 90,
        title: "Move order emails to the new template",
        state: "closed",
        labels: [],
        assignees: [YOU],
        author: "dana",
        hours: 200,
        body: "Done with the spring release.",
        comments: [],
    },
];

/** Where each sample repository keeps its issues as the window opens, where not on GitHub. */
const FIRST_SOURCES: Record<string, IssueSource> = {
    "bonsai-lint": { kind: "linear", team: "BON" },
};

/** Whom the sample signs in as, to either tracker. */
export const SAMPLE_USER = "Ada Sample";

/** How long the sample's browser takes to come back from a sign-in, in milliseconds. */
export const SIGN_IN_TAKES = 1500;

/** The Jira sites the sample's Atlassian sign-in reaches. */
const SITES: JiraSite[] = [
    {
        id: "c0ffee00-0000-4000-8000-000000000001",
        name: "example",
        url: "https://example.atlassian.net",
    },
    {
        id: "c0ffee00-0000-4000-8000-000000000002",
        name: "Example Labs",
        url: "https://example-labs.atlassian.net",
    },
];

/** A Jira site's hostname, from its address. */
function siteHostOf(site: JiraSite | undefined): string {
    return site === undefined ? "example.atlassian.net" : new URL(site.url).hostname;
}

/** A Jira project's key: a letter, then letters, digits and underscores. */
const KEY = /^[A-Za-z][A-Za-z0-9_]*$/;

/** A Jira site's hostname: names of letters, digits and hyphens, with a dot between. */
const HOST = /^[a-z0-9-]+(\.[a-z0-9-]+)+$/i;

/** What the core says of a tracker signed out of, which the list says. */
function notSignedIn(tracker: Tracker): string {
    const name = tracker === "linear" ? "Linear" : "Jira";
    return `Swarmed is not signed in to ${name}: sign in to list its issues`;
}

/** The project a JQL filter names, which the sample lists, else `OPS`'s. */
function jqlProject(jql: string): string {
    return /project\s*=\s*"?([A-Za-z][A-Za-z0-9_]*)/i.exec(jql)?.[1]?.toUpperCase() ?? "OPS";
}

/** Why the core refuses a name, as `plain` in `issues/source.rs` says it; `null` for one it takes. */
function unnamed(text: string | null, what: string): string | null {
    const named = text?.trim() ?? "";
    if (named === "") {
        return `${what} is not named`;
    }
    // biome-ignore lint/suspicious/noControlCharactersInRegex: control characters are what it looks for
    return /[\u0000-\u001f\u007f]/.test(named) ? `${what} is named on one line` : null;
}

/** Why the core refuses `source`, as it says it; `null` for one it takes. */
export function sourceRefused(source: IssueSource): string | null {
    if (source.kind === "linear") {
        return unnamed(source.team, "a Linear team");
    }
    if (source.kind !== "jira") {
        return null;
    }
    if (!HOST.test(source.site.trim())) {
        return `\`${source.site}\` is not a Jira site's hostname, such as acme.atlassian.net`;
    }
    if (source.project !== null) {
        const project = source.project.trim().toUpperCase();
        return (
            unnamed(source.project, "a Jira project") ??
            (KEY.test(project)
                ? null
                : `\`${project}\` is not a Jira project's key, such as TEAM: letters, digits and underscores, starting with a letter`)
        );
    }
    const refused = unnamed(source.jql, "a Jira filter");
    if (refused === null && /\border\s+by\b/i.test(source.jql ?? "")) {
        return "a Jira filter is given without `ORDER BY`: Swarmed lists the latest changed first";
    }
    return refused;
}

/** A source as the core keeps it: names trimmed, a Jira project's key in capitals. */
function kept(source: IssueSource): IssueSource {
    if (source.kind === "linear") {
        return { kind: "linear", team: source.team.trim() };
    }
    if (source.kind === "jira") {
        const project = source.project?.trim().toUpperCase() ?? null;
        return {
            kind: "jira",
            site: source.site.trim().toLowerCase(),
            project,
            jql: project === null ? (source.jql?.trim() ?? null) : null,
        };
    }
    return source;
}

/** A source on Linear or Jira. */
type TrackerSource = Exclude<IssueSource, { kind: "github" }>;

/** The prefix a source's keys take: its team or project. */
function prefixOf(source: TrackerSource): string {
    if (source.kind === "linear") {
        return source.team;
    }
    return source.project ?? jqlProject(source.jql ?? "");
}

/** Where a tracker source's issue `key` is: Linear's address, or `/browse/KEY` on its site. */
function addressOf(source: TrackerSource, key: string, title: string): string {
    if (source.kind === "jira") {
        return `https://${source.site}/browse/${key}`;
    }
    const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, "-");
    return `https://linear.app/example/issue/${key}/${slug}`;
}

/** A tracker's sample named for its source's team or project, read whole. */
function named(source: TrackerSource, sample: TrackerSample): IssueDetail {
    const key = `${prefixOf(source)}-${sample.number}`;
    const url = addressOf(source, key, sample.title);
    const comments: IssueComment[] = sample.comments.map(([author, body, hours]) => ({
        author,
        body,
        created_at: hoursAgo(hours),
        hidden: null,
    }));
    return {
        number: sample.number,
        key,
        title: sample.title,
        state: sample.state,
        url,
        labels: sample.labels,
        assignees: sample.assignees,
        author: sample.author,
        updated_at: hoursAgo(sample.hours),
        // Told only in a list of the user's own, as the core tells them (`issues/source.rs`).
        assigned_to_me: false,
        opened_by_me: false,
        comment_count: null,
        created_at: hoursAgo(sample.hours + 24 * 6),
        body: sample.body,
        comments,
    };
}

/** Whether `filter` asks for `sample`, as the tracker would pick it. */
function picked(sample: TrackerSample, filter: IssueFilter): boolean {
    const whose = {
        anyone: true,
        assigned: sample.assignees.includes(YOU),
        authored: sample.author === YOU,
        mentioned: false,
    }[filter.who];
    return whose && sample.state === filter.state;
}

/** Why `source` lists nothing for `filter`, as the core says it; `null` where it lists. */
function unlisted(source: TrackerSource, filter: IssueFilter) {
    const asked =
        source.kind === "linear" ? ["anyone", "assigned"] : ["anyone", "assigned", "authored"];
    if (!asked.includes(filter.who)) {
        const name = source.kind === "linear" ? "Linear" : "Jira";
        return `${name} lists anyone's issues, or those assigned to you${source.kind === "jira" ? " or reported by you" : ""}`;
    }
    return null;
}

/** An issue as a list shows it: without what it says or its comments. */
function listedOnly(detail: IssueDetail): Issue {
    const { body: _body, comments: _comments, created_at: _created, ...rest } = detail;
    return rest;
}

/** A Jira issue's key: a letter, then letters, digits or underscores, a dash and digits. */
const ISSUE_KEY = /^[A-Za-z][A-Za-z0-9_]*-\d+$/;

/** A word Jira takes as the start of words (`ephe*`): letters and digits alone. */
const PREFIX = /^[\p{L}\p{N}]+$/u;

/** The key the words `search` name on Jira site `site`: one key, or an issue's address there. */
function jiraKey(search: string, site: string): string | null {
    const typed = search.trim();
    const key = ISSUE_KEY.test(typed) ? typed : addressKey(typed, site);
    return key?.toUpperCase() ?? null;
}

/**
 * Whether Jira picks `issue` for the words `search`, as the core asks it (`jql_for`): the words
 * as one key, in any case, or as an issue's address on `site`, pick the issue of that key;
 * otherwise each word of letters and digits starts a word of its title or body, case ignored,
 * and any other word is in them.
 */
function jiraFinds(issue: IssueDetail, search: string, site: string): boolean {
    const key = jiraKey(search, site);
    if (key !== null) {
        return issue.key === key;
    }
    const text = `${issue.title} ${issue.body}`.toLowerCase();
    const starts = text.split(/[^\p{L}\p{N}]+/u);
    const words = search
        .toLowerCase()
        .split(/\s+/)
        .filter((word) => word !== "");
    return words.every((word) =>
        PREFIX.test(word) ? starts.some((start) => start.startsWith(word)) : text.includes(word),
    );
}

/** The issues of a tracker source the words `search` find, as the tracker matches them. */
function trackerFound(source: TrackerSource, issues: IssueDetail[], search: string) {
    if (source.kind === "linear") {
        return shownIssues(issues, search);
    }
    return issues.filter((issue) => jiraFinds(issue, search, source.site));
}

/** A tracker source's issues that `filter` picks, the latest changed first. */
function trackerList(source: TrackerSource, filter: IssueFilter): IssueList {
    const why = unlisted(source, filter);
    if (why !== null) {
        return { issues: [], source, sign_in: null, unavailable: why, total: null };
    }
    const samples = source.kind === "linear" ? LINEAR : JIRA;
    const chosen = samples
        .filter((sample) => picked(sample, filter))
        .map((sample) => named(source, sample));
    const found = trackerFound(source, chosen, filter.search).map((detail) => ({
        ...listedOnly(detail),
        assigned_to_me: filter.who === "assigned",
        opened_by_me: filter.who === "authored",
    }));
    const latest = [...found].sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    const shown = latest.slice(0, filter.limit);
    return { issues: shown, source, sign_in: null, unavailable: null, total: null };
}

/** A tracker source's issue `key` read whole, or the tracker's refusal. */
function trackerRead(source: TrackerSource, key: string): IssueDetail {
    const samples = source.kind === "linear" ? LINEAR : JIRA;
    const found = samples.find((sample) => `${prefixOf(source)}-${sample.number}` === key);
    if (!found) {
        throw new Error(`${key} was not found, or it is not open to you`);
    }
    return named(source, found);
}

/**
 * Where each sample repository's issues are, which the Issues view sets: GitHub for any not
 * set, as the core reads none.
 */
export class MockSources {
    private readonly set = new Map<string, IssueSource>(Object.entries(FIRST_SOURCES));

    /** Whom Swarmed is signed in to each tracker as; Jira not at first. */
    private readonly who = new Map<Tracker, string | null>([
        ["linear", SAMPLE_USER],
        ["jira", null],
    ]);

    /** The sign-ins begun and waiting on the browser, by id. */
    private readonly begun = new Map<string, Tracker>();

    private count = 0;

    /** Whether Swarmed is signed in to each tracker, and as whom. */
    signIns(): TrackerSignIn[] {
        return [...this.who].map(([tracker, who]) => ({ tracker, who }));
    }

    /** Begins signing in to `tracker`: an address the sample never reaches, and an id. */
    signInStart(tracker: Tracker): SignInStart {
        this.count += 1;
        const id = `sample-sign-in-${this.count}`;
        this.begun.set(id, tracker);
        return { id, url: `https://example.com/sample-sign-in/${tracker}?state=${id}` };
    }

    /** The sign-in begun as `id`, once the sample's browser came back after `SIGN_IN_TAKES`. */
    async signInFinish(id: string): Promise<TrackerSignIn> {
        const tracker = this.begun.get(id);
        if (tracker === undefined) {
            throw new Error("no sign-in is waiting under this id: begin it again");
        }
        await new Promise((done) => setTimeout(done, SIGN_IN_TAKES));
        this.begun.delete(id);
        this.who.set(tracker, SAMPLE_USER);
        return { tracker, who: SAMPLE_USER };
    }

    /** Forgets the sign-in to `tracker`. */
    signOut(tracker: Tracker): void {
        this.who.set(tracker, null);
    }

    /** The Jira sites the Atlassian sign-in reaches; refused while signed out of Jira. */
    sites(): JiraSite[] {
        if (this.who.get("jira") == null) {
            throw new Error("Swarmed is not signed in to Jira");
        }
        return structuredClone(SITES);
    }

    /** Where `project`'s issues are; refused for the chats, as the core refuses them. */
    of(project: string): IssueSource {
        if (project === CHATS) {
            throw new Error("a chat has no repository: start a task in a repository for that");
        }
        return this.set.get(project) ?? { kind: "github" };
    }

    /** Sets where `project`'s issues are, refusing what the core refuses. */
    put(project: string, source: IssueSource): void {
        this.of(project);
        const refused = sourceRefused(source);
        if (refused !== null) {
            throw new Error(refused);
        }
        this.set.set(project, kept(source));
    }

    /**
     * `project`'s tracker issues `filter` picks; `null` where its issues are on GitHub. Signed
     * out of the tracker, none, with why and the tracker to sign in to.
     */
    list(project: string, filter: IssueFilter): IssueList | null {
        const source = this.of(project);
        if (source.kind === "github") {
            return null;
        }
        if (this.who.get(source.kind) == null) {
            const unavailable = notSignedIn(source.kind);
            return { issues: [], source, sign_in: source.kind, unavailable, total: null };
        }
        return trackerList(source, filter);
    }

    /**
     * Tracker issue `key` of `project`, read whole, as the Issues view asks for it: a key is read
     * only from the tracker the repository's issues are on.
     */
    read(project: string, key: string): IssueDetail {
        const source = this.of(project);
        if (source.kind === "github") {
            throw new Error(`${key} is a tracker's key, and ${project}'s issues are on GitHub`);
        }
        if (this.who.get(source.kind) == null) {
            throw new Error(notSignedIn(source.kind));
        }
        return trackerRead(source, key);
    }

    /**
     * A task's issue on `tracker`, by its key, read whatever its repository lists its issues
     * from now, as the core's `task_issue` reads it: on the repository's source where that is
     * the tracker, else on the tracker by the key alone (a Jira one on the sample's first site).
     */
    readTask(project: string, tracked: TrackerIssue): IssueDetail {
        const source = this.of(project);
        if (source.kind === tracked.tracker) {
            return this.read(project, tracked.key);
        }
        if (this.who.get(tracked.tracker) == null) {
            throw new Error(notSignedIn(tracked.tracker));
        }
        const prefix = tracked.key.replace(/-\d+$/, "");
        const site = siteHostOf(SITES[0]);
        const own: TrackerSource =
            tracked.tracker === "linear"
                ? { kind: "linear", team: prefix }
                : { kind: "jira", site, project: prefix, jql: null };
        return trackerRead(own, tracked.key);
    }
}
