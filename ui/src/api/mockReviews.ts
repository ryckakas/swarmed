// The sample repositories' pull requests to review, as the core reads them through `gh`
// (`reviews.rs`). storefront has someone else's (#433, whose review is asked of you: a
// description with HTML GitHub draws, HTML it does not and an image; a conversation of reviews
// and comments; three files, one already Viewed; threads open, resolved, on a removed line,
// on the old side of a line that did not change, on a line the diff does not show, outdated
// and on a whole file), a fork's (#434, whose Viewed mark GitHub refuses) and one of yours
// (#412, the pull request of
// the task `fix-login-redirect`, with a thread). bonsai-lint has two of others', none of
// yours, and fsum is not on GitHub, so every list is empty and says why. A review whose
// summary holds `moved` finds the head moved, once per pull request, as if its author pushed
// meanwhile. Sending, replying and Viewed change the sample as GitHub would.

import type { Api } from "./client";
import type {
    Check,
    ConversationItem,
    Project,
    PullUnderReview,
    ReviewList,
    ReviewListEntry,
    ReviewListKind,
    ReviewSent,
    ReviewThread,
    ReviewToSend,
    ReviewWork,
    Task,
    Verdict,
} from "./types";

/** The user's login on GitHub, in the sample. */
const YOU = "you";

/** How long the sample's `gh` takes to answer, in milliseconds. */
const ANSWERS_IN = 350;

const HOUR = 3_600_000;

/** When something happened, `hours` ago, as GitHub writes it. */
function hoursAgo(hours: number): string {
    return new Date(Date.now() - hours * HOUR).toISOString().replace(/\.\d+Z$/, "Z");
}

/** A pull request of the sample, with what only its lists show. */
interface SamplePull extends PullUnderReview {
    /** Whether the user's review is asked for. */
    requested: boolean;
    updated_at: string;
    checks: Check[];
}

/** What a summary holds to find the head moved before the review goes. */
const MOVES = "moved";

const CART_DIFF = `diff --git a/src/cart/discount.ts b/src/cart/discount.ts
index b89f0a7..3c340c0 100644
--- a/src/cart/discount.ts
+++ b/src/cart/discount.ts
@@ -1,14 +1,18 @@
 import type { Cart, Discount } from "./types";
 import { DISCOUNTS } from "./discounts";
 
-export function applyDiscount(cart: Cart, code: string): Cart {
-    const discount = findDiscount(code);
+export function applyDiscount(cart: Cart, code: string | null): Cart {
+    if (code === null) {
+        return cart;
+    }
+    const discount = DISCOUNTS.find((one) => one.code === code.toUpperCase());
     if (!discount) {
         return cart;
     }
-    return { ...cart, total: cart.total - discount.amount };
+    const total = Math.max(0, cart.total - amountOf(discount, cart));
+    return { ...cart, code, total };
 }
 
-function findDiscount(code: string): Discount | undefined {
-    return DISCOUNTS.find((discount) => discount.code === code);
+function amountOf(discount: Discount, cart: Cart): number {
+    return discount.percent ? (cart.total * discount.percent) / 100 : discount.amount;
 }
diff --git a/src/cart/quantity.ts b/src/cart/quantity.ts
index 00d2ae6..6d8521b 100644
--- a/src/cart/quantity.ts
+++ b/src/cart/quantity.ts
@@ -6,5 +6,6 @@ export function setQuantity(cart: Cart, item: string, quantity: number): Cart {
         line.item === item ? { ...line, quantity } : line,
     );
     const total = lines.reduce((sum, line) => sum + line.price * line.quantity, 0);
-    return { ...cart, lines, total, code: null };
+    // The code stays: the discount is worked out again on the new total.
+    return applyDiscount({ ...cart, lines, total }, cart.code);
 }
diff --git a/test/cart.test.ts b/test/cart.test.ts
new file mode 100644
index 0000000..56bfa32
--- /dev/null
+++ b/test/cart.test.ts
@@ -0,0 +1,14 @@
+import { expect, it } from "vitest";
+import { applyDiscount } from "../src/cart/discount";
+import { setQuantity } from "../src/cart/quantity";
+
+const cart = { lines: [{ item: "mug", price: 10, quantity: 1 }], total: 10, code: null };
+
+it("accepts a code in any case", () => {
+    expect(applyDiscount(cart, "summer10").total).toBe(9);
+});
+
+it("keeps the code when the quantity changes", () => {
+    const discounted = applyDiscount(cart, "SUMMER10");
+    expect(setQuantity(discounted, "mug", 3).total).toBe(27);
+});
`;

const README_DIFF = `diff --git a/README.md b/README.md
index 07f9cbf..fdfd960 100644
--- a/README.md
+++ b/README.md
@@ -1,5 +1,5 @@
 # Storefront
 
-The shop's web front, made with TypeScript.
+The shop's web front end, in TypeScript.
 
-Run it with \`npm run dev\`, then open the page it prints.
+Run it with \`npm run dev\`, then open the address it prints.
`;

const LOGIN_DIFF = `diff --git a/src/auth/login.ts b/src/auth/login.ts
index ec7161b..96c29d0 100644
--- a/src/auth/login.ts
+++ b/src/auth/login.ts
@@ -1,5 +1,6 @@
+/** Where to go once logged in: \`next\`, unless it leads back to the login page. */
 export function afterLogin(next: string | null): string {
-    if (next === null) {
+    if (next === null || next.startsWith("/login")) {
         return "/";
     }
     return next;
diff --git a/test/redirect.test.ts b/test/redirect.test.ts
new file mode 100644
index 0000000..e87e0d9
--- /dev/null
+++ b/test/redirect.test.ts
@@ -0,0 +1,6 @@
+import { expect, it } from "vitest";
+import { afterLogin } from "../src/auth/login";
+
+it("never goes back to the login page", () => {
+    expect(afterLogin("/login?next=/login")).toBe("/");
+});
`;

/**
 * What anyone can write in a pull request: HTML GitHub draws (a folded part), HTML it does not
 * (a script, a handler) and an image, which is drawn as a link.
 */
const CART_BODY = [
    "Keeps the discount when the quantity in the cart changes, and accepts codes in any case.",
    "",
    "Closes #431.",
    "",
    "<details>",
    "<summary>Before and after</summary>",
    "",
    "| | Before | After |",
    "| --- | --- | --- |",
    "| `summer10` | refused | 10% off |",
    "| quantity 1 → 3 | discount lost | kept |",
    "",
    "</details>",
    "",
    "![the cart after the change](https://example.com/cart.png)",
    "",
    '<img src="x" onerror="alert(1)"> <script>alert("not run")</script>',
].join("\n");

let commentIds = 9000;

function comment(author: string, body: string, hours: number) {
    commentIds += 1;
    return { id: commentIds, author, body, created_at: hoursAgo(hours) };
}

function thread(
    id: string,
    at: Pick<ReviewThread, "path" | "line" | "side"> & Partial<ReviewThread>,
    comments: ReviewThread["comments"],
): ReviewThread {
    return {
        id,
        start_line: null,
        original_line: at.line,
        outdated: false,
        resolved: false,
        can_reply: true,
        ...at,
        comments,
    };
}

function said(author: string, body: string, hours: number, verdict: string | null = null) {
    return { author, body, created_at: hoursAgo(hours), verdict };
}

const PASSED: Check[] = [
    { name: "Lint", workflow: "CI", outcome: "passed", url: null },
    { name: "Unit tests", workflow: "CI", outcome: "passed", url: null },
];

function storefront(): SamplePull[] {
    return [
        {
            number: 433,
            title: "Cart: keep the discount when the quantity changes",
            body: CART_BODY,
            author: "mira",
            url: "https://github.com/example/storefront/pull/433",
            state: "open",
            draft: false,
            fork: false,
            node_id: "PR_sample433",
            head: "mira/cart-discount",
            head_oid: "c0ffee0433000000000000000000000000000001",
            base: "main",
            review: "changes_requested",
            commits: [
                { oid: "a1b2c3d", headline: "Accept discount codes in any case", author: "mira" },
                {
                    oid: "b2c3d4e",
                    headline: "Keep the code when the quantity changes",
                    author: "mira",
                },
                { oid: "c0ffee0", headline: "Test the cart's discount", author: "mira" },
            ],
            conversation: [
                said("mira", "Ready for a look. The rounding is in `amountOf` now.", 30),
                said(
                    "sam",
                    "One question about gift cards, in the thread.",
                    26,
                    "changes_requested",
                ),
                said("kim", "", 20, "commented"),
                said("mira", "@you, could you have a look too? You wrote the checkout part.", 4),
            ],
            files: [
                { path: "src/cart/discount.ts", additions: 9, deletions: 5, viewed: "unviewed" },
                { path: "src/cart/quantity.ts", additions: 2, deletions: 1, viewed: "viewed" },
                { path: "test/cart.test.ts", additions: 14, deletions: 0, viewed: "unviewed" },
            ],
            threads: [
                thread("T_total", { path: "src/cart/discount.ts", line: 12, side: "right" }, [
                    comment(
                        "sam",
                        "What if the cart holds a gift card? The total should not go below what the card covers.",
                        26,
                    ),
                    comment(
                        "mira",
                        "A gift card is paid already, so it is taken off after this.",
                        22,
                    ),
                ]),
                thread(
                    "T_trim",
                    { path: "src/cart/discount.ts", line: 8, side: "right", resolved: true },
                    [
                        comment(
                            "sam",
                            "Should a code be trimmed too? Pasted ones often end in a space.",
                            26,
                        ),
                        comment("mira", "The form trims it before it gets here.", 25),
                    ],
                ),
                thread("T_early", { path: "src/cart/discount.ts", line: 6, side: "left" }, [
                    comment("kim", "This early return was here before. Is it still reached?", 19),
                ]),
                thread("T_import", { path: "src/cart/quantity.ts", line: 2, side: "right" }, [
                    comment("sam", "Is `applyDiscount` imported twice now?", 18),
                ]),
                thread("T_find", { path: "src/cart/discount.ts", line: 13, side: "left" }, [
                    comment(
                        "kim",
                        "The checkout page called `findDiscount` too. Does it still build?",
                        20,
                    ),
                ]),
                thread(
                    "T_null",
                    {
                        path: "src/cart/quantity.ts",
                        line: null,
                        side: "right",
                        original_line: 9,
                        outdated: true,
                    },
                    [comment("sam", "Setting `code: null` here is what dropped the discount.", 29)],
                ),
                thread("T_fixtures", { path: "test/cart.test.ts", line: null, side: "right" }, [
                    comment("kim", "Could these use the cart in `test/fixtures.ts`?", 20),
                ]),
            ],
            diff: CART_DIFF,
            diff_refused: null,
            cut: null,
            requested: true,
            updated_at: hoursAgo(4),
            checks: [
                ...PASSED,
                { name: "chromium", workflow: "E2E", outcome: "running", url: null },
            ],
        },
        {
            number: 434,
            title: "Reword the README's first lines",
            body: "Found while reading it. Thanks for the shop!",
            author: "passer-by",
            url: "https://github.com/example/storefront/pull/434",
            state: "open",
            draft: false,
            fork: true,
            node_id: "PR_sample434",
            head: "patch-1",
            head_oid: "f0f0f0f434000000000000000000000000000001",
            base: "main",
            review: "review_required",
            commits: [{ oid: "f0f0f0f", headline: "Reword README.md", author: "passer-by" }],
            conversation: [],
            files: [{ path: "README.md", additions: 2, deletions: 2, viewed: "unviewed" }],
            threads: [],
            diff: README_DIFF,
            diff_refused: null,
            cut: null,
            requested: false,
            updated_at: hoursAgo(9),
            checks: [],
        },
        {
            number: 412,
            title: "Fix the redirect loop after login",
            body: "Never sends a user back to the login page once they are logged in.\n\nCloses #428.",
            author: YOU,
            url: "https://github.com/example/storefront/pull/412",
            state: "open",
            draft: false,
            fork: false,
            node_id: "PR_sample412",
            head: "you/fix-login-redirect",
            head_oid: "a11ce00412000000000000000000000000000001",
            base: "main",
            review: "review_required",
            commits: [{ oid: "a11ce00", headline: "Stop the loop after login", author: YOU }],
            conversation: [said("mira", "Thanks! One case left, see the thread.", 2, "commented")],
            files: [
                { path: "src/auth/login.ts", additions: 2, deletions: 1, viewed: "unviewed" },
                { path: "test/redirect.test.ts", additions: 6, deletions: 0, viewed: "unviewed" },
            ],
            threads: [
                thread("T_slash", { path: "src/auth/login.ts", line: 3, side: "right" }, [
                    comment(
                        "mira",
                        "`/LOGIN` or `/login/` would still loop. Compare the path once it is parsed?",
                        2,
                    ),
                ]),
            ],
            diff: LOGIN_DIFF,
            diff_refused: null,
            cut: null,
            requested: false,
            updated_at: hoursAgo(2),
            checks: [
                ...PASSED,
                { name: "chromium", workflow: "E2E", outcome: "failed", url: null },
            ],
        },
    ];
}

function bonsaiLint(): SamplePull[] {
    const quiet = {
        state: "open" as const,
        fork: false,
        base: "main",
        conversation: [],
        threads: [],
        diff_refused: null,
        cut: null,
        checks: [],
    };
    return [
        {
            ...quiet,
            number: 92,
            title: "A threshold per folder",
            body: "Tests may nest deeper than the code they test. Closes #91.",
            author: "kim",
            url: "https://github.com/example/bonsai-lint/pull/92",
            draft: false,
            node_id: "PR_sample92",
            head: "kim/folder-threshold",
            head_oid: "b0b0b0b092000000000000000000000000000001",
            review: "review_required",
            commits: [{ oid: "b0b0b0b", headline: "Read a threshold per folder", author: "kim" }],
            files: [{ path: "README.md", additions: 2, deletions: 2, viewed: "unviewed" }],
            diff: README_DIFF.replaceAll("Storefront", "bonsai-lint"),
            requested: true,
            updated_at: hoursAgo(30),
        },
        {
            ...quiet,
            number: 93,
            title: "no-unused: skip empty files",
            body: "Fixes the crash in #57.",
            author: "lee",
            url: "https://github.com/example/bonsai-lint/pull/93",
            draft: true,
            node_id: "PR_sample93",
            head: "lee/empty-files",
            head_oid: "1ee1ee1093000000000000000000000000000001",
            review: null,
            commits: [],
            files: [],
            diff: "",
            diff_refused:
                "could not find pull request diff: HTTP 406: Sorry, the diff exceeded the maximum number of files (300).",
            requested: false,
            updated_at: hoursAgo(50),
        },
    ];
}

/** What `gh` says in a repository that is not on GitHub, as fsum is in the sample. */
const NOT_ON_GITHUB =
    "none of the git remotes configured for this repository point to a known GitHub host";

function wait(): Promise<void> {
    return new Promise((done) => setTimeout(done, ANSWERS_IN));
}

function listed(pull: SamplePull): ReviewListEntry {
    const { number, title, author, head, base, draft, review, updated_at, checks } = pull;
    return { number, title, author, head, base, draft, review, updated_at, checks };
}

function whole(pull: SamplePull): PullUnderReview {
    const { requested: _requested, updated_at: _updated, checks: _checks, ...read } = pull;
    return structuredClone(read);
}

const VERDICT_STATES: Record<Verdict, string> = {
    comment: "commented",
    approve: "approved",
    request_changes: "changes_requested",
};

/** What GitHub keeps of a review once it is sent: its summary, and a thread per comment. */
function keepReview(pull: SamplePull, review: ReviewToSend) {
    const item: ConversationItem = {
        author: YOU,
        body: review.summary,
        created_at: hoursAgo(0),
        verdict: VERDICT_STATES[review.verdict],
    };
    pull.conversation.push(item);
    if (review.verdict !== "comment") {
        pull.review = VERDICT_STATES[review.verdict];
    }
    for (const sent of review.comments) {
        pull.threads.push(
            thread(`T_sent${commentIds}`, { path: sent.path, line: sent.line, side: sent.side }, [
                comment(YOU, sent.body, 0),
            ]),
        );
    }
    pull.updated_at = hoursAgo(0);
}

/** The head moved, as if its author pushed a commit meanwhile. */
function pushTo(pull: SamplePull): string {
    // Unlike the head before from its first letter, as the short form shows it.
    const now = `5ca1ab1e${pull.head_oid.slice(8)}`;
    pull.head_oid = now;
    pull.commits.push({
        oid: now.slice(0, 7),
        headline: "Round the discount to cents",
        author: pull.author,
    });
    return now;
}

function refusal(review: ReviewToSend): string | null {
    if (review.summary.trim() !== "") {
        return null;
    }
    if (review.verdict === "request_changes") {
        return "a review that requests changes needs a summary";
    }
    return review.verdict === "comment" && review.comments.length === 0
        ? "a review that comments needs a summary or a comment on a line"
        : null;
}

/** Whether a pull request is in list `kind`. */
function listedIn(pull: SamplePull, kind: ReviewListKind): boolean {
    switch (kind) {
        case "open":
            return true;
        case "mine":
            return pull.author === YOU;
        case "requested":
            return pull.requested;
    }
}

const REPOSITORIES: Record<string, () => SamplePull[]> = {
    storefront,
    "bonsai-lint": bonsaiLint,
};

/** The sample's pull requests, read once and changed as the user reviews them. */
class SampleReviews {
    private readonly kept = new Map<string, SamplePull[] | undefined>();
    private readonly moved = new Set<string>();

    of(project: string): SamplePull[] | undefined {
        if (!this.kept.has(project)) {
            this.kept.set(project, REPOSITORIES[project]?.());
        }
        return this.kept.get(project);
    }

    one(project: string, number: number): SamplePull {
        const pulls = this.of(project);
        if (!pulls) {
            throw new Error(NOT_ON_GITHUB);
        }
        const found = pulls.find((pull) => pull.number === number);
        if (!found) {
            throw new Error(
                `GraphQL: Could not resolve to a PullRequest with the number of ${number}. (repository.pullRequest)`,
            );
        }
        return found;
    }

    list(project: string, kind: ReviewListKind): ReviewList {
        const pulls = this.of(project);
        if (!pulls) {
            return { pulls: [], unavailable: NOT_ON_GITHUB };
        }
        const chosen = pulls.filter((pull) => pull.state === "open" && listedIn(pull, kind));
        return { pulls: chosen.map(listed), unavailable: null };
    }

    /** Sends a review as GitHub would take it: not on a head that moved, nor one it refuses. */
    send(project: string, number: number, review: ReviewToSend): ReviewSent {
        const pull = this.one(project, number);
        if (this.moves(project, number, review)) {
            pushTo(pull);
        }
        if (review.head_oid !== pull.head_oid) {
            return { kind: "head_moved", now: pull.head_oid };
        }
        const refused = refusal(review);
        if (refused !== null) {
            throw new Error(refused);
        }
        keepReview(pull, review);
        return { kind: "sent", url: `${pull.url}#pullrequestreview-${commentIds}` };
    }

    reply(project: string, number: number, commentId: number, body: string) {
        const answered = this.one(project, number).threads.find((one) =>
            one.comments.some((said) => said.id === commentId),
        );
        if (!answered) {
            throw new Error(`gh: Not Found (HTTP 404): no comment ${commentId}`);
        }
        answered.comments.push(comment(YOU, body, 0));
    }

    viewed(project: string, number: number, path: string, viewed: boolean) {
        const pull = this.one(project, number);
        if (pull.fork) {
            throw new Error("GraphQL: Resource not accessible by integration (markFileAsViewed)");
        }
        const file = pull.files.find((one) => one.path === path);
        if (!file) {
            throw new Error(`GraphQL: no file ${path} in pull request #${number}`);
        }
        file.viewed = viewed ? "viewed" : "unviewed";
    }

    work(project: string, number: number, tasks: Task[]): ReviewWork {
        const pull = this.one(project, number);
        const on = tasks.find((task) => !task.archived && task.branch === pull.head);
        return { head: pull.head, fork: pull.fork, task: on?.name ?? null };
    }

    /** Whether the head moves before this review goes: once per pull request, when asked. */
    moves(project: string, number: number, review: ReviewToSend): boolean {
        const key = `${project}#${number}`;
        if (this.moved.has(key) || !review.summary.includes(MOVES)) {
            return false;
        }
        this.moved.add(key);
        return true;
    }
}

/**
 * The branch a sample task is made on: the one asked for, or for a pull request its own, or
 * `pr-<n>` for a fork's, as the core makes it.
 */
export function sampleStartBranch(
    project: string,
    start: { branch: string | null; pull: number | null },
): string | null {
    if (start.pull === null) {
        return start.branch;
    }
    // A head's branch never changes, whatever was reviewed since.
    const pull = new SampleReviews().one(project, start.pull);
    return pull.fork ? `pr-${start.pull}` : pull.head;
}

type ReviewsApi = Pick<
    Api,
    | "projectReviewList"
    | "projectReviewPull"
    | "projectReviewHead"
    | "projectReviewSend"
    | "projectReviewReply"
    | "projectReviewViewed"
    | "projectReviewWork"
>;

export function reviewsApi(projects: () => Project[]): ReviewsApi {
    // Each sample starts afresh: what one reviews is never in another's.
    const reviews = new SampleReviews();
    const tasksOf = (project: string) =>
        projects().find((one) => one.name === project)?.tasks ?? [];
    return {
        projectReviewList: async (project, kind) => {
            await wait();
            return reviews.list(project, kind);
        },
        projectReviewPull: async (project, number) => {
            await wait();
            return whole(reviews.one(project, number));
        },
        projectReviewHead: async (project, number) => {
            await wait();
            return reviews.one(project, number).head_oid;
        },
        projectReviewSend: async (project, number, review) => {
            await wait();
            return reviews.send(project, number, review);
        },
        projectReviewReply: async (project, number, commentId, body) => {
            await wait();
            reviews.reply(project, number, commentId, body);
        },
        projectReviewViewed: async (project, number, path, viewed) => {
            await wait();
            reviews.viewed(project, number, path, viewed);
        },
        projectReviewWork: async (project, number) => {
            await wait();
            return reviews.work(project, number, tasksOf(project));
        },
    };
}
