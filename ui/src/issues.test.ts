import { describe, expect, it } from "vitest";
import type {
    Issue,
    IssueDetail,
    IssueFilter,
    IssueList,
    IssueSource,
    Project,
    Session,
    Task,
} from "./api/types";
import { CHATS } from "./chats";
import {
    ageOf,
    authorLetter,
    draftSource,
    elsewhereSaid,
    FIRST_FILTER,
    issueComments,
    issueCount,
    issueLink,
    issueOpened,
    issuePrompt,
    issueRef,
    issueRowsShown,
    issueSaid,
    issuesAsking,
    issuesBeyond,
    issuesCloseBeside,
    issuesRepository,
    issueTasks,
    issueWhoAndWhen,
    jiraSiteOf,
    keptListed,
    labelTone,
    linkedIssue,
    linkRef,
    refSaid,
    sameSource,
    searchHint,
    shownIssues,
    signInSaid,
    siteChoices,
    siteHost,
    sourceDraft,
    sourceSaid,
    sourceWords,
    taskIssueRef,
    taskIssueWhere,
    taskIssueWords,
    trackerIssueOf,
    unsearchedFilter,
    unsearchedRead,
    whoChoices,
    withIssuePrompt,
} from "./issues";

const DAY = 86_400;
const NOW = Date.parse("2026-11-25T12:00:00Z") / 1000;

const GITHUB: IssueSource = { kind: "github" };
const LINEAR: IssueSource = { kind: "linear", team: "ENG" };
const SITE = "acme.atlassian.net";
const JIRA: IssueSource = { kind: "jira", site: SITE, project: "TEAM", jql: null };

const issue = (number: number, title: string, more: Partial<Issue> = {}): Issue => ({
    number,
    key: null,
    title,
    state: "open",
    url: `https://github.com/o/r/issues/${number}`,
    labels: [],
    assignees: [],
    author: "sam",
    updated_at: "2026-11-24T12:00:00Z",
    assigned_to_me: false,
    opened_by_me: false,
    comment_count: null,
    ...more,
});

describe("shownIssues", () => {
    const issues = [
        issue(428, "Login redirect loops", { labels: ["bug"] }),
        issue(425, "Invoice export drops VAT", { author: "you" }),
        issue(410, "Highlight search words", { labels: ["good first issue"] }),
    ];
    const numbers = (shown: Issue[]) => shown.map((one) => one.number);

    it("shows every issue for no words", () => {
        expect(numbers(shownIssues(issues, "  "))).toEqual([428, 425, 410]);
    });

    it("keeps those holding every word, in their title, labels, author or number", () => {
        expect(numbers(shownIssues(issues, "LOGIN loops"))).toEqual([428]);
        expect(numbers(shownIssues(issues, "bug"))).toEqual([428]);
        expect(numbers(shownIssues(issues, "you"))).toEqual([425]);
        expect(numbers(shownIssues(issues, "#410"))).toEqual([410]);
        expect(numbers(shownIssues(issues, "login vat"))).toEqual([]);
    });

    it("leaves GitHub's own syntax to GitHub", () => {
        expect(numbers(shownIssues(issues, "label:bug"))).toEqual([428, 425, 410]);
        expect(numbers(shownIssues(issues, "is:open invoice"))).toEqual([425]);
    });

    it("finds a tracker's issue by its key, whole or in part", () => {
        const keyed = [
            issue(12, "Load rules", { key: "ENG-12" }),
            issue(14, "SARIF", { key: "ENG-14" }),
        ];
        expect(numbers(shownIssues(keyed, "eng-12"))).toEqual([12]);
        expect(numbers(shownIssues(keyed, "#14"))).toEqual([14]);
    });

    it("finds a Jira issue by its address on the source's site, as its key", () => {
        const keyed = [
            issue(123, "Login loops", { key: "TEAM-123" }),
            issue(7, "Export", { key: "TEAM-7" }),
        ];
        const site = jiraSiteOf(JIRA);
        expect(site).toBe(SITE);
        const browse = `https://${SITE}/browse/TEAM-7`;
        expect(numbers(shownIssues(keyed, browse, site))).toEqual([7]);
        expect(numbers(shownIssues(keyed, `${browse}/`, site))).toEqual([7]);
        const under = `HTTPS://ACME.atlassian.net/jira/browse/TEAM-123?focusedCommentId=4#c`;
        expect(numbers(shownIssues(keyed, under, site))).toEqual([123]);
        expect(numbers(shownIssues(keyed, `login ${under}`, site))).toEqual([123]);
        // The key in an address is read in any case, as the core reads it.
        expect(numbers(shownIssues(keyed, `https://${SITE}/browse/team-7`, site))).toEqual([7]);
    });

    it("finds by an address the issue of its key alone, as a key typed is found in part", () => {
        const keyed = [
            issue(120, "Login", { key: "TEAM-120" }),
            issue(12, "Login", { key: "TEAM-12" }),
            issue(123, "Login", { key: "TEAM-123" }),
        ];
        const browse = `https://${SITE}/browse/TEAM-12`;
        expect(numbers(shownIssues(keyed, browse, SITE))).toEqual([12]);
        expect(numbers(shownIssues(keyed, "team-12", SITE))).toEqual([120, 12, 123]);
    });

    it("reads an address's path only as Jira writes it", () => {
        const keyed = [issue(7, "Export", { key: "TEAM-7" }), issue(8, "Login", { key: "TEAM-8" })];
        const shouted = `https://${SITE}/JIRA/BROWSE/TEAM-7`;
        expect(numbers(shownIssues(keyed, shouted, SITE))).toEqual([7, 8]);
    });

    it("leaves an address on another site, or not of an issue, to the source", () => {
        const keyed = [
            issue(123, "Login loops", { key: "TEAM-123" }),
            issue(7, "Export", { key: "TEAM-7" }),
        ];
        const elsewhere = "https://other.atlassian.net/browse/TEAM-7";
        expect(numbers(shownIssues(keyed, elsewhere, SITE))).toEqual([123, 7]);
        const board = `https://${SITE}/jira/software/projects/TEAM/boards/1`;
        expect(numbers(shownIssues(keyed, board, SITE))).toEqual([123, 7]);
        // Without a Jira source, no address is anyone's issue.
        expect(jiraSiteOf(LINEAR)).toBeNull();
        expect(jiraSiteOf(null)).toBeNull();
        const browse = `https://${SITE}/browse/TEAM-7`;
        expect(numbers(shownIssues(keyed, browse, jiraSiteOf(GITHUB)))).toEqual([123, 7]);
    });
});

describe("keptListed", () => {
    const filter: IssueFilter = { ...FIRST_FILTER, search: "inv" };
    const listOf = (issues: Issue[], more: Partial<IssueList> = {}): IssueList => ({
        issues,
        source: JIRA,
        sign_in: null,
        unavailable: null,
        total: null,
        ...more,
    });
    const keyed = (number: number, title: string, updated_at: string) =>
        issue(number, title, { key: `TEAM-${number}`, updated_at });
    const invoice = keyed(98, "Add a VAT field to the invoice address", "2026-11-23T12:00:00Z");
    const export_ = keyed(97, "Invoice export drops VAT", "2026-11-24T12:00:00Z");
    const checkout = keyed(101, "Checkout times out", "2026-11-25T12:00:00Z");
    const unsearched = { filter: FIRST_FILTER, list: listOf([checkout, export_, invoice]) };
    const keys = (list: IssueList) => list.issues.map((one) => one.key);

    it("adds the window's own matches the answer left out, the latest changed first", () => {
        // Jira matched `voice` as a whole word, finding neither, or found only one of them.
        expect(keys(keptListed(listOf([]), unsearched, filter, "voice"))).toEqual([
            "TEAM-97",
            "TEAM-98",
        ]);
        const answer = listOf([invoice]);
        expect(keys(keptListed(answer, unsearched, filter, "inv"))).toEqual(["TEAM-97", "TEAM-98"]);
        // A key, or an address on the source's site, finds what the window lists by it.
        const address = `https://${SITE}/browse/TEAM-98`;
        expect(keys(keptListed(listOf([]), unsearched, filter, address))).toEqual(["TEAM-98"]);
    });

    it("finds by an address the issue of its key alone, and by a key typed those it is part of", () => {
        const twelve = keyed(12, "Login loops", "2026-11-20T12:00:00Z");
        const more = keyed(120, "Login copy", "2026-11-21T12:00:00Z");
        const from = { filter: FIRST_FILTER, list: listOf([more, twelve]) };
        const address = `https://${SITE}/browse/TEAM-12`;
        expect(keys(keptListed(listOf([]), from, filter, address))).toEqual(["TEAM-12"]);
        expect(keys(keptListed(listOf([]), from, filter, "team-12"))).toEqual([
            "TEAM-120",
            "TEAM-12",
        ]);
    });

    it("orders issues changed together by their number, the newest first", () => {
        const at = "2026-11-24T12:00:00Z";
        const older = keyed(40, "Invoice rounding", at);
        const newer = keyed(41, "Invoice footer", at);
        const from = { filter: FIRST_FILTER, list: listOf([older, newer]) };
        expect(keys(keptListed(listOf([older]), from, filter, "invoice"))).toEqual([
            "TEAM-41",
            "TEAM-40",
        ]);
    });

    it("with no word typed, is the list for no words as it was read", () => {
        const github = {
            filter: FIRST_FILTER,
            list: listOf([checkout], { source: GITHUB, total: 230 }),
        };
        const words = listOf([], { source: GITHUB, total: 3 });
        expect(keptListed(words, github, filter, "")).toBe(github.list);
        expect(keptListed(words, github, filter, "   ")).toBe(github.list);
        // Not one read for other issues.
        const closed = { ...github, filter: { ...FIRST_FILTER, state: "closed" as const } };
        expect(keptListed(words, closed, filter, "")).toBe(words);
    });

    it("adds from the list for no words read for the state chosen with words typed", () => {
        // Words typed, then Closed chosen: the list for no words is read for closed ones too.
        const closedFilter = { ...filter, state: "closed" as const };
        const done = keyed(90, "Move invoice emails", "2026-11-20T12:00:00Z");
        const closed = {
            filter: { ...FIRST_FILTER, state: "closed" as const },
            list: listOf([done]),
        };
        expect(keys(keptListed(listOf([]), closed, closedFilter, "voice"))).toEqual(["TEAM-90"]);
        // Back to Open, the closed list adds nothing until the open one is read again.
        expect(keptListed(listOf([]), closed, filter, "voice").issues).toEqual([]);
        expect(keys(keptListed(listOf([]), unsearched, filter, "voice"))).toEqual([
            "TEAM-97",
            "TEAM-98",
        ]);
    });

    it("puts an issue whose time cannot be read last", () => {
        const unread = keyed(5, "Invoice totals", "a while ago");
        const from = { filter: FIRST_FILTER, list: listOf([unread, export_]) };
        expect(keys(keptListed(listOf([invoice]), from, filter, "invoice"))).toEqual([
            "TEAM-97",
            "TEAM-98",
            "TEAM-5",
        ]);
    });

    it("raises a total to what the list holds, and leaves an unknown one unknown", () => {
        const counted = keptListed(listOf([invoice], { total: 1 }), unsearched, filter, "vat");
        expect(counted.total).toBe(2);
        const more = keptListed(listOf([invoice], { total: 9 }), unsearched, filter, "vat");
        expect(more.total).toBe(9);
        expect(keptListed(listOf([]), unsearched, filter, "vat").total).toBeNull();
    });

    it("returns the answer as it is when nothing is added", () => {
        const answer = listOf([export_, invoice]);
        expect(keptListed(answer, unsearched, filter, "invoice")).toBe(answer);
        const none = listOf([]);
        expect(keptListed(none, unsearched, filter, "nowhere")).toBe(none);
        expect(keptListed(none, null, filter, "voice")).toBe(none);
    });

    it("adds nothing while a word is left to the source", () => {
        const github = listOf([], { source: GITHUB, total: 0 });
        expect(keptListed(github, unsearched, filter, "label:bug invoice")).toBe(github);
        const elsewhere = listOf([]);
        const address = "https://other.atlassian.net/browse/TEAM-98";
        expect(keptListed(elsewhere, unsearched, filter, address)).toBe(elsewhere);
    });

    it("adds nothing from a list read for other issues", () => {
        const answer = listOf([]);
        const closed = {
            filter: { ...FIRST_FILTER, state: "closed" as const },
            list: unsearched.list,
        };
        expect(keptListed(answer, closed, filter, "voice")).toBe(answer);
        const mine = {
            filter: { ...FIRST_FILTER, who: "assigned" as const },
            list: unsearched.list,
        };
        expect(keptListed(answer, mine, filter, "voice")).toBe(answer);
        const fewer = { filter: { ...FIRST_FILTER, limit: 10 }, list: unsearched.list };
        expect(keptListed(answer, fewer, filter, "voice")).toBe(answer);
    });

    it("adds nothing to, or from, a list that could not be read", () => {
        const why = "Swarmed is not signed in to Jira: sign in to list its issues";
        const signedOut = listOf([], { unavailable: why, sign_in: "jira" });
        expect(keptListed(signedOut, unsearched, filter, "voice")).toBe(signedOut);
        const unread = { filter: FIRST_FILTER, list: listOf([], { unavailable: why }) };
        const answer = listOf([]);
        expect(keptListed(answer, unread, filter, "voice")).toBe(answer);
    });
});

describe("issueRef", () => {
    it("knows a GitHub issue by its number and a tracker's by its key", () => {
        expect(issueRef(issue(428, "Loops"))).toBe(428);
        expect(issueRef(issue(123, "Loops", { key: "ENG-123" }))).toBe("ENG-123");
        expect(refSaid(428)).toBe("#428");
        expect(refSaid("ENG-123")).toBe("ENG-123");
    });

    it("tells a tracker's issue by the source it was listed from", () => {
        const keyed = issue(123, "Loops", { key: "ENG-123" });
        expect(trackerIssueOf(keyed, LINEAR)).toEqual({ tracker: "linear", key: "ENG-123" });
        expect(trackerIssueOf(issue(57, "Crash"), LINEAR)).toBeNull();
        expect(trackerIssueOf(keyed, GITHUB)).toBeNull();
    });
});

describe("sources", () => {
    it("names each source, alone and in full", () => {
        expect([GITHUB, LINEAR, JIRA].map(sourceWords)).toEqual(["GitHub", "Linear", "Jira"]);
        expect(sourceSaid(LINEAR)).toBe("Linear, team ENG");
        expect(sourceSaid(JIRA)).toBe("Jira, project TEAM on acme.atlassian.net");
        expect(sourceSaid({ kind: "jira", site: SITE, project: null, jql: "labels = x" })).toBe(
            "Jira, a JQL filter on acme.atlassian.net",
        );
    });

    it("offers whose issues each source can list", () => {
        const whose = (source: IssueSource) => whoChoices(source).map(([who]) => who);
        expect(whose(GITHUB)).toEqual(["anyone", "assigned", "authored", "mentioned"]);
        expect(whose(LINEAR)).toEqual(["anyone", "assigned"]);
        expect(whose(JIRA)).toEqual(["anyone", "assigned", "authored"]);
        expect(whoChoices(JIRA)[2]).toEqual(["authored", "Reported by me"]);
    });

    it("hints at GitHub's search syntax only where GitHub reads it", () => {
        expect(searchHint(GITHUB)).toContain("label:");
        expect(searchHint(null)).toContain("label:");
        expect(searchHint(LINEAR)).not.toContain(":");
    });

    it("takes a source from the form, a Jira key in capitals, once what it needs is there", () => {
        const draft = sourceDraft(GITHUB);
        expect(draftSource(draft)).toEqual(GITHUB);
        expect(draftSource({ ...draft, kind: "linear" })).toBeNull();
        expect(draftSource({ ...draft, kind: "linear", team: " ENG " })).toEqual(LINEAR);
        // A team may be named as Linear names it, which `linear --team` takes too.
        const named = { ...draft, kind: "linear", team: "Platform" } as const;
        expect(draftSource(named)).toEqual({ kind: "linear", team: "Platform" });
        const jira = { ...draft, kind: "jira", site: SITE, project: "team" } as const;
        expect(draftSource(jira)).toEqual(JIRA);
        // A Jira source needs its site as well.
        expect(draftSource({ ...jira, site: "" })).toBeNull();
        const jql = { ...jira, jiraBy: "jql", jql: " labels = x " } as const;
        expect(draftSource(jql)).toEqual({
            kind: "jira",
            site: SITE,
            project: null,
            jql: "labels = x",
        });
        expect(draftSource({ ...jql, jql: "  " })).toBeNull();
    });

    it("starts the form on the source as it is, and tells one source from another", () => {
        const byJql: IssueSource = { kind: "jira", site: SITE, project: null, jql: "labels = x" };
        expect(draftSource(sourceDraft(byJql))).toEqual(byJql);
        expect(draftSource(sourceDraft(LINEAR))).toEqual(LINEAR);
        expect(sameSource(LINEAR, { kind: "linear", team: "ENG" })).toBe(true);
        expect(sameSource(LINEAR, { kind: "linear", team: "OPS" })).toBe(false);
        expect(sameSource(JIRA, byJql)).toBe(false);
        expect(sameSource(JIRA, { ...JIRA, site: "other.atlassian.net" })).toBe(false);
        expect(sameSource(GITHUB, GITHUB)).toBe(true);
    });

    it("picks a Jira site by its hostname, keeping the one chosen among those listed", () => {
        const sites = [
            { id: "1", name: "acme", url: "https://acme.atlassian.net" },
            { id: "2", name: "Acme Labs", url: "https://acme-labs.atlassian.net/" },
        ];
        expect(siteHost(sites[1] ?? { url: "" })).toBe("acme-labs.atlassian.net");
        expect(siteHost({ url: "not an address" })).toBe("not an address");
        expect(siteChoices(sites, SITE)).toEqual([
            [SITE, SITE],
            ["acme-labs.atlassian.net", "Acme Labs (acme-labs.atlassian.net)"],
        ]);
        expect(siteChoices(sites, "")).toHaveLength(2);
        expect(siteChoices(sites, "gone.atlassian.net")[0]).toEqual([
            "gone.atlassian.net",
            "gone.atlassian.net",
        ]);
    });

    it("says whether Swarmed is signed in to a tracker, and as whom", () => {
        expect(signInSaid({ who: "Ada" })).toBe("Signed in as Ada");
        expect(signInSaid({ who: "" })).toBe("Signed in");
        expect(signInSaid({ who: null })).toBe("Not signed in");
    });
});

describe("issuePrompt", () => {
    it("names the issue, where it is, and how to read it, without what it says", () => {
        const prompt = issuePrompt(issue(428, "Login redirect loops"), null);
        expect(prompt).toBe(
            [
                "Login redirect loops (issue #428)",
                "https://github.com/o/r/issues/428",
                "",
                "Work on this issue of the repository. Read it first, with its comments: `gh issue view 428 --comments`.",
            ].join("\n"),
        );
    });

    it("starts with the title, which a task named without a model is named after", () => {
        const first = issuePrompt(issue(428, "Login redirect loops"), null).split("\n")[0];
        expect(first).toBe("Login redirect loops (issue #428)");
    });

    it("names a Linear issue by its key, read with a Linear tool or at its address", () => {
        const keyed = issue(123, "Login loops", {
            key: "ENG-123",
            url: "https://linear.app/example/issue/ENG-123/login-loops",
        });
        expect(issuePrompt(keyed, "linear")).toBe(
            [
                "Login loops (issue ENG-123)",
                "https://linear.app/example/issue/ENG-123/login-loops",
                "",
                "Work on this issue of the repository. Read it first, with a Linear tool you have, or at its address.",
            ].join("\n"),
        );
    });

    it("names a Jira issue by its key, read with a Jira tool or at its address", () => {
        const keyed = issue(7, "Login loops", { key: "TEAM-7" });
        const asked = issuePrompt(keyed, "jira").split("\n");
        expect(asked[0]).toBe("Login loops (issue TEAM-7)");
        expect(asked[3]).toBe(
            "Work on this issue of the repository. Read it first, with a Jira tool you have, or at its address.",
        );
    });
});

describe("issueLink", () => {
    it("links a task to GitHub's issue by its number, sent as `issue`", () => {
        const link = issueLink(issue(57, "Crash"), LINEAR);
        expect(link.tracker_issue).toBeNull();
        expect(linkRef(link)).toBe(57);
        expect(linkedIssue(link)).toEqual({ issue: 57, tracker_issue: null });
    });

    it("links a task to a tracker's issue by its key, sent as `tracker_issue` alone", () => {
        const link = issueLink(issue(12, "Load rules", { key: "BON-12" }), LINEAR);
        expect(link.prompt).toContain("with a Linear tool you have");
        expect(linkRef(link)).toBe("BON-12");
        expect(linkedIssue(link)).toEqual({
            issue: null,
            tracker_issue: { tracker: "linear", key: "BON-12" },
        });
        expect(linkedIssue(null)).toEqual({ issue: null, tracker_issue: null });
    });
});

describe("withIssuePrompt", () => {
    const before = issueLink(issue(1, "First"), GITHUB);
    const prompt = issuePrompt(issue(2, "Second"), null);

    it("fills an empty box", () => {
        expect(withIssuePrompt("", null, prompt)).toBe(prompt);
        expect(withIssuePrompt("  \n", before, prompt)).toBe(prompt);
    });

    it("replaces the prompt of the issue it was opened for before, untouched", () => {
        expect(withIssuePrompt(`${before.prompt}\n`, before, prompt)).toBe(prompt);
    });

    it("keeps what the user typed, under the prompt", () => {
        expect(withIssuePrompt("also check Safari", null, prompt)).toBe(
            `${prompt}\n\nalso check Safari`,
        );
        const changed = `${before.prompt}\nand Safari`;
        expect(withIssuePrompt(changed, before, prompt)).toBe(`${prompt}\n\n${changed}`);
    });
});

describe("issuesRepository", () => {
    const session = { id: 7, task_id: 3 } as Session;
    const task = { id: 3, name: "fix", archived: false, sessions: [session] } as Task;
    const repository = (name: string, tasks: Task[] = []) =>
        ({ name, chats: false, tasks }) as unknown as Project;
    const chats = { name: CHATS, chats: true, tasks: [] } as unknown as Project;
    const projects = [chats, repository("storefront"), repository("fsum", [task])];

    it("is the repository of the session on screen", () => {
        expect(issuesRepository(projects, 7, "storefront")).toBe("fsum");
    });

    it("is the new-task view's repository with no session on screen", () => {
        expect(issuesRepository(projects, null, "fsum")).toBe("fsum");
    });

    it("is the first repository otherwise, and never the chats", () => {
        expect(issuesRepository(projects, null, CHATS)).toBe("storefront");
        expect(issuesRepository(projects, null, null)).toBe("storefront");
        expect(issuesRepository([chats], null, CHATS)).toBeNull();
    });
});

describe("issueWhoAndWhen", () => {
    const said = (one: Issue) =>
        issueWhoAndWhen(one, NOW)
            .map((part) => (part.yours ? `[${part.said}]` : part.said))
            .join(" · ");

    it("says the author and when it changed, leaving number, labels and state to the row", () => {
        const closed = issue(9, "Old", {
            state: "closed",
            labels: ["bug"],
            updated_at: new Date((NOW - 3 * DAY) * 1000).toISOString(),
        });
        expect(said(closed)).toBe("sam · changed 3 days ago");
    });

    it("marks the user's own: by you in place of their login, and assigned to you", () => {
        const assigned = issue(428, "Loops", { assignees: ["ada", "me"], assigned_to_me: true });
        expect(said(assigned)).toBe("sam · [assigned to you] · changed yesterday");
        const opened = issue(425, "VAT", { author: "me", opened_by_me: true });
        expect(said(opened)).toBe("[by you] · changed yesterday");
        const both = { ...opened, assigned_to_me: true };
        expect(said(both)).toBe("[by you] · [assigned to you] · changed yesterday");
    });

    it("leaves out what it does not know", () => {
        expect(said(issue(9, "Gone", { author: "" }))).toBe("changed yesterday");
        expect(issueWhoAndWhen(issue(9, "Bare", { author: "", updated_at: "" }), NOW)).toEqual([]);
        expect(ageOf("not a time", NOW)).toBeNull();
    });
});

describe("issueOpened", () => {
    const detail = (more: Partial<IssueDetail>): IssueDetail => ({
        ...issue(9, "Old"),
        created_at: new Date((NOW - 2 * DAY) * 1000).toISOString(),
        body: "",
        comments: [],
        ...more,
    });

    it("says who opened it and when", () => {
        expect(issueOpened(detail({}), NOW)).toBe("opened by sam 2 days ago");
        expect(issueOpened(detail({ author: "me", opened_by_me: true }), NOW)).toBe(
            "opened by you 2 days ago",
        );
    });

    it("names an account that is gone, and leaves out a time it was not given", () => {
        expect(issueOpened(detail({ author: "", created_at: "" }), NOW)).toBe(
            "opened by a deleted account",
        );
    });
});

describe("labelTone", () => {
    it("colours a label by what it means, whatever its case", () => {
        expect(labelTone("bug")).toBe("clay");
        expect(labelTone("Enhancement")).toBe("sky");
        expect(labelTone("good first issue")).toBe("moss");
    });

    it("only outlines any other label", () => {
        expect(labelTone("invoices")).toBe("outline");
        expect(labelTone("bugfix")).toBe("outline");
    });
});

describe("issueCount", () => {
    const listed = (count: number, total: number | null) => ({
        issues: Array.from({ length: count }, (_, at) => issue(at + 1, `Issue ${at + 1}`)),
        total,
    });

    it("says how many there are in all, past the most a list holds", () => {
        expect(issueCount(listed(6, 6), 50)).toBe("6");
        expect(issueCount(listed(50, 230), 50)).toBe("230");
        expect(issueCount(listed(0, 0), 50)).toBe("0");
    });

    it("says a count GitHub did not give as listed, and one at the limit as possibly more", () => {
        expect(issueCount(listed(6, null), 50)).toBe("6");
        expect(issueCount(listed(50, null), 50)).toBe("50+");
    });

    it("says under a list when its filter picks more than it holds", () => {
        expect(issuesBeyond(listed(50, 230))).toBe("50 of 230 listed; search to find the others");
        expect(issuesBeyond(listed(6, 6))).toBeNull();
        expect(issuesBeyond(listed(50, null))).toBeNull();
    });
});

describe("issueComments", () => {
    it("says how many comments an issue has, and nothing for none or a count not read", () => {
        expect(issueComments(1)).toBe("1 comment");
        expect(issueComments(4)).toBe("4 comments");
        expect(issueComments(0)).toBe("");
        expect(issueComments(null)).toBe("");
    });
});

describe("authorLetter", () => {
    it("draws an author as the first letter of their login", () => {
        expect(authorLetter("mira")).toBe("M");
        expect(authorLetter("")).toBe("?");
    });
});

describe("issueTasks", () => {
    const task = (name: string, issueOf: number | null, archived = false, key?: string) =>
        ({
            name,
            issue: issueOf,
            tracker_issue: key === undefined ? null : { tracker: "linear", key },
            archived,
            sessions: [],
        }) as unknown as Task;
    const project = {
        name: "storefront",
        tasks: [
            task("shop-142", 142),
            task("old-142", 142, true),
            task("other", 7),
            task("eng-142", null, false, "ENG-142"),
        ],
    } as Project;

    it("finds the tasks started for an issue, leaving out removed ones", () => {
        expect(issueTasks(project, 142).map((one) => one.name)).toEqual(["shop-142"]);
        expect(issueTasks(project, 1)).toEqual([]);
        expect(issueTasks(undefined, 142)).toEqual([]);
    });

    it("finds a tracker's issue's tasks by its key, never by its number", () => {
        expect(issueTasks(project, "ENG-142").map((one) => one.name)).toEqual(["eng-142"]);
    });
});

describe("taskIssueRef", () => {
    it("knows a task's issue by its tracker's key, else GitHub's number", () => {
        const linear = { tracker: "linear", key: "BON-12" } as const;
        expect(taskIssueRef({ issue: 142, tracker_issue: null })).toBe(142);
        expect(taskIssueRef({ issue: null, tracker_issue: linear })).toBe("BON-12");
        expect(taskIssueRef({ issue: null, tracker_issue: null })).toBeNull();
        expect(taskIssueWords({ tracker_issue: linear })).toBe("Linear");
        expect(taskIssueWords({ tracker_issue: { tracker: "jira", key: "T-1" } })).toBe("Jira");
        expect(taskIssueWords({ tracker_issue: null })).toBe("GitHub");
    });
});

describe("taskIssueWhere", () => {
    const linear = { tracker: "linear", key: "BON-12" } as const;

    it("reads a tracker's issue in the Issues view only while the repository lists from it", () => {
        expect(taskIssueWhere({ tracker_issue: linear }, LINEAR)).toBe("view");
        expect(taskIssueWhere({ tracker_issue: linear }, GITHUB)).toBe("elsewhere");
        expect(taskIssueWhere({ tracker_issue: linear }, JIRA)).toBe("elsewhere");
        // Where the source cannot be read, the view says what it can.
        expect(taskIssueWhere({ tracker_issue: linear }, null)).toBe("view");
    });

    it("reads GitHub's issue in the view whatever the source, by its number", () => {
        expect(taskIssueWhere({ tracker_issue: null }, LINEAR)).toBe("view");
        expect(taskIssueWhere({ tracker_issue: null }, GITHUB)).toBe("view");
    });

    it("says plainly where an issue left behind is", () => {
        expect(elsewhereSaid({ tracker_issue: linear }, GITHUB, "bonsai-lint")).toBe(
            "a Linear issue, while bonsai-lint's issues are listed from GitHub now",
        );
    });
});

describe("issueSaid", () => {
    it("says a tracker's issue by its key", () => {
        expect(issueSaid("BON-12", null)).toBe("Issue BON-12");
        expect(issueSaid("BON-12", issue(12, "Load rules", { key: "BON-12" }))).toBe(
            "Issue BON-12, open: Load rules",
        );
    });

    it("says the number until the issue is read, then its state and title", () => {
        expect(issueSaid(12, null)).toBe("Issue #12");
        expect(issueSaid(12, issue(12, "Login loops"))).toBe("Issue #12, open: Login loops");
        expect(issueSaid(12, issue(12, "Login loops", { state: "closed" }))).toBe(
            "Issue #12, closed: Login loops",
        );
    });
});

describe("issuesCloseBeside", () => {
    it("closes on a click beside it only while nothing is typed or chosen", () => {
        expect(issuesCloseBeside(FIRST_FILTER, "")).toBe(true);
        expect(issuesCloseBeside(FIRST_FILTER, "login")).toBe(false);
        expect(issuesCloseBeside({ ...FIRST_FILTER, who: "assigned" }, "")).toBe(false);
        expect(issuesCloseBeside({ ...FIRST_FILTER, state: "closed" }, "")).toBe(false);
    });
});

describe("issueRowsShown", () => {
    const listed = { unavailable: null };

    it("stands skeleton rows in the list until GitHub first answers", () => {
        expect(issueRowsShown(null, 0, true)).toBe("reading");
    });

    it("shows nothing moving where the first reading failed: nothing is asked any more", () => {
        expect(issueRowsShown(null, 0, false)).toBe("failed");
    });

    it("shows the issues that match, even while GitHub is asked again", () => {
        expect(issueRowsShown(listed, 3, true)).toBe("rows");
        expect(issueRowsShown(listed, 3, false)).toBe("rows");
    });

    it("says none matches only once GitHub has answered for what is typed", () => {
        expect(issueRowsShown(listed, 0, true)).toBe("reading");
        expect(issueRowsShown(listed, 0, false)).toBe("none");
    });

    it("says why none can be listed", () => {
        expect(issueRowsShown({ unavailable: "not on GitHub" }, 0, true)).toBe("unavailable");
    });
});

describe("issuesAsking", () => {
    const list = { issues: [], source: GITHUB, sign_in: null, unavailable: null, total: 0 };

    it("says GitHub is asked the first time, and again beside what the list held", () => {
        expect(issuesAsking(null, true, GITHUB)).toBe("Asking GitHub…");
        expect(issuesAsking(list, true, null)).toBe("Asking GitHub again…");
    });

    it("names the source the list was asked from, else the one read", () => {
        expect(issuesAsking(null, true, LINEAR)).toBe("Asking Linear…");
        expect(issuesAsking({ ...list, source: JIRA }, true, LINEAR)).toBe("Asking Jira again…");
        expect(issuesAsking(null, true, null)).toBe("Asking…");
    });

    it("says nothing once it answered", () => {
        expect(issuesAsking(null, false, GITHUB)).toBeNull();
        expect(issuesAsking(list, false, GITHUB)).toBeNull();
    });
});

describe("unsearchedFilter", () => {
    const words: IssueFilter = { ...FIRST_FILTER, search: "inv" };
    const list: IssueList = {
        issues: [],
        source: JIRA,
        sign_in: null,
        unavailable: null,
        total: null,
    };
    const open = { filter: FIRST_FILTER, list };

    it("reads the list for no words beside words, for the same issues, when none is kept for them", () => {
        expect(unsearchedFilter(words, null)).toEqual(FIRST_FILTER);
        const closed = { ...words, state: "closed" as const };
        expect(unsearchedFilter(closed, open)).toEqual({ ...FIRST_FILTER, state: "closed" });
        const mine = { ...words, who: "assigned" as const };
        expect(unsearchedFilter(mine, open)).toEqual({ ...FIRST_FILTER, who: "assigned" });
        expect(unsearchedFilter({ ...words, limit: 10 }, open)).toEqual({
            ...FIRST_FILTER,
            limit: 10,
        });
    });

    it("reads nothing more for no words, or where the list kept is for the same issues", () => {
        expect(unsearchedFilter(FIRST_FILTER, null)).toBeNull();
        expect(unsearchedFilter({ ...FIRST_FILTER, search: "  " }, null)).toBeNull();
        expect(unsearchedFilter(words, open)).toBeNull();
        expect(unsearchedFilter({ ...words, search: "voice" }, open)).toBeNull();
    });
});

describe("unsearchedRead", () => {
    const list: IssueList = {
        issues: [],
        source: JIRA,
        sign_in: null,
        unavailable: null,
        total: null,
    };
    const none: IssueList = { ...list, total: 3 };
    const words: IssueFilter = { ...FIRST_FILTER, search: "inv" };

    it("is the answer itself for no words, else the list read beside it", () => {
        expect(unsearchedRead(FIRST_FILTER, list, null, null)).toEqual({
            filter: FIRST_FILTER,
            list,
        });
        expect(unsearchedRead(words, list, FIRST_FILTER, none)).toEqual({
            filter: FIRST_FILTER,
            list: none,
        });
    });

    it("is none where the list for no words was not asked for, or could not be read", () => {
        expect(unsearchedRead(words, list, null, null)).toBeNull();
        expect(unsearchedRead(words, list, FIRST_FILTER, null)).toBeNull();
    });
});
