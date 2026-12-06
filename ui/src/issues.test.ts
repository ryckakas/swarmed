import { describe, expect, it } from "vitest";
import type { Issue, IssueDetail, Project, Session, Task } from "./api/types";
import { CHATS } from "./chats";
import {
    ageOf,
    authorLetter,
    FIRST_FILTER,
    issueComments,
    issueCount,
    issueLink,
    issueOpened,
    issuePrompt,
    issueRowsShown,
    issueSaid,
    issuesAsking,
    issuesBeyond,
    issuesCloseBeside,
    issuesRepository,
    issueTasks,
    issueWhoAndWhen,
    labelTone,
    shownIssues,
    withIssuePrompt,
} from "./issues";

const DAY = 86_400;
const NOW = Date.parse("2026-11-25T12:00:00Z") / 1000;

const issue = (number: number, title: string, more: Partial<Issue> = {}): Issue => ({
    number,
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
});

describe("issuePrompt", () => {
    it("names the issue, where it is, and how to read it, without what it says", () => {
        const prompt = issuePrompt(issue(428, "Login redirect loops"));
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
        const first = issuePrompt(issue(428, "Login redirect loops")).split("\n")[0];
        expect(first).toBe("Login redirect loops (issue #428)");
    });
});

describe("withIssuePrompt", () => {
    const before = issueLink(issue(1, "First"));
    const prompt = issuePrompt(issue(2, "Second"));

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
    const task = (name: string, issueOf: number | null, archived = false) =>
        ({ name, issue: issueOf, archived, sessions: [] }) as unknown as Task;
    const project = {
        name: "storefront",
        tasks: [task("shop-142", 142), task("old-142", 142, true), task("other", 7)],
    } as Project;

    it("finds the tasks started for an issue, leaving out removed ones", () => {
        expect(issueTasks(project, 142).map((one) => one.name)).toEqual(["shop-142"]);
        expect(issueTasks(project, 1)).toEqual([]);
        expect(issueTasks(undefined, 142)).toEqual([]);
    });
});

describe("issueSaid", () => {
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
    const list = { issues: [], unavailable: null, total: 0 };

    it("says GitHub is asked the first time, and again beside what the list held", () => {
        expect(issuesAsking(null, true)).toBe("Asking GitHub…");
        expect(issuesAsking(list, true)).toBe("Asking GitHub again…");
    });

    it("says nothing once it answered", () => {
        expect(issuesAsking(null, false)).toBeNull();
        expect(issuesAsking(list, false)).toBeNull();
    });
});
