// The sample repositories' pull requests to review, as the core reads them through `gh`
// (`reviews.rs`). storefront has someone else's (#433, whose review is asked of you: a
// description with HTML GitHub draws, HTML it does not and an image; a conversation of reviews
// and comments; three files, one already Viewed; threads open, resolved, on a removed line,
// on the old side of a line that did not change, on a line the diff does not show, outdated
// and on a whole file), a fork's (#434, whose Viewed mark GitHub refuses) and one of yours
// (#412, the pull request of
// the task `fix-login-redirect`, with a thread). bonsai-lint has two of others', none of
// yours, listed without their checks, which GitHub gave up counting, and says why; fsum is not
// on GitHub, so every list is empty and says why. A review whose
// summary holds `moved` finds the head moved, once per pull request, as if its author pushed
// meanwhile. Sending, replying and Viewed change the sample as GitHub would.
//
// Guides (`guides.rs`): #92 has one kept from the start, with a file that did not fit under the
// limit and the cut said. #433, #434 and #412 have none until Write a guide, which takes
// `WRITES_IN` and writes it on the head as it is then, by the agent and model of the settings:
// #433's has a stop to look closely at, a lockfile among the mechanical changes and a file not
// covered; #412's a stop whose every place the core dropped, drawn with its words alone. A
// guide written before a `moved` review is out of date once the pull request is read again;
// one written after it, while the window still shows the head before, has the pull request
// read again. #93's cannot be written, since GitHub would not give its diff, and says so.

import { checksCounted } from "../pulls";
import type { Api } from "./client";
import type {
    Check,
    ConversationItem,
    Guide,
    GuideStop,
    GuideWriter,
    Project,
    PullUnderReview,
    ReviewList,
    ReviewListEntry,
    ReviewListKind,
    ReviewSent,
    ReviewThread,
    ReviewToSend,
    ReviewWork,
    Settings,
    Task,
    Verdict,
} from "./types";

/** The user's login on GitHub, in the sample. */
const YOU = "you";

/** How long the sample's `gh` takes to answer, in milliseconds. */
const ANSWERS_IN = 350;

/** How long the sample's agent takes to write a guide, in milliseconds. */
export const WRITES_IN = 1_500;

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

/** What #433 changed in the lockfile: a mechanical change, which its guide groups as one. */
const LOCK_DIFF = `diff --git a/package-lock.json b/package-lock.json
index 5d1e2f3..8a9b0c1 100644
--- a/package-lock.json
+++ b/package-lock.json
@@ -1912,6 +1912,6 @@
     "node_modules/vitest": {
-      "version": "3.2.3",
-      "resolved": "https://registry.npmjs.org/vitest/-/vitest-3.2.3.tgz",
+      "version": "3.2.4",
+      "resolved": "https://registry.npmjs.org/vitest/-/vitest-3.2.4.tgz",
       "dev": true,
       "license": "MIT",
       "dependencies": {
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

const THRESHOLD_DIFF = `diff --git a/src/threshold.ts b/src/threshold.ts
index 3a4b5c6..7d8e9f0 100644
--- a/src/threshold.ts
+++ b/src/threshold.ts
@@ -1,5 +1,9 @@
 import type { Config } from "./config";
 
-export function thresholdFor(config: Config): number {
-    return config.threshold;
+/** The threshold for a file: its folder's, the nearest one up, or the repository's. */
+export function thresholdFor(config: Config, path: string): number {
+    const folders = Object.keys(config.folders ?? {}).filter((f) => path.startsWith(f + "/"));
+    // The longest folder that holds the file is the nearest one.
+    const nearest = folders.sort((a, b) => b.length - a.length)[0];
+    return nearest === undefined ? config.threshold : (config.folders?.[nearest] ?? 0);
 }
`;

/** A snapshot too large for a guide to read, as #92's guide says. */
const SNAPSHOT_DIFF = [
    "diff --git a/test/__snapshots__/folders.test.ts.snap b/test/__snapshots__/folders.test.ts.snap",
    "new file mode 100644",
    "index 0000000..9f8e7d6",
    "--- /dev/null",
    "+++ b/test/__snapshots__/folders.test.ts.snap",
    "@@ -0,0 +1,400 @@",
    ...Array.from(
        { length: 400 },
        (_, at) => `+  "src/rules/r${at + 1}.ts": { "depth": ${at % 7}, "threshold": 4 },`,
    ),
    "",
].join("\n");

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
    { name: "Lint", workflow: "CI", outcome: "passed", url: null, required: null },
    { name: "Unit tests", workflow: "CI", outcome: "passed", url: null, required: null },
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
                { path: "package-lock.json", additions: 2, deletions: 2, viewed: "unviewed" },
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
            diff: CART_DIFF + LOCK_DIFF,
            diff_refused: null,
            cut: null,
            requested: true,
            updated_at: hoursAgo(4),
            checks: [
                ...PASSED,
                {
                    name: "chromium",
                    workflow: "E2E",
                    outcome: "running",
                    url: null,
                    required: null,
                },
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
                { name: "chromium", workflow: "E2E", outcome: "failed", url: null, required: null },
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
            files: [
                { path: "README.md", additions: 2, deletions: 2, viewed: "unviewed" },
                { path: "src/threshold.ts", additions: 6, deletions: 2, viewed: "unviewed" },
                {
                    path: "test/__snapshots__/folders.test.ts.snap",
                    additions: 400,
                    deletions: 0,
                    viewed: "unviewed",
                },
            ],
            diff:
                README_DIFF.replaceAll("Storefront", "bonsai-lint") +
                THRESHOLD_DIFF +
                SNAPSHOT_DIFF,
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

/** What the sample's agent writes of a pull request: what a guide holds beside its head. */
type GuideText = Pick<Guide, "stops" | "mechanical" | "not_covered" | "unread" | "cut">;

function stopAt(
    title: string,
    why: string,
    places: GuideStop["places"],
    look_closely = false,
): GuideStop {
    return { title, why, look_closely, places };
}

const DISCOUNT = "src/cart/discount.ts";

/** The guides the sample's agent writes, by `<repository>#<number>`. */
const GUIDE_TEXTS: Record<string, GuideText> = {
    "storefront#433": {
        stops: [
            stopAt(
                "Codes are looked up in any case, and no code changes nothing",
                "Start here. `applyDiscount` now takes `null` for no code, and upper-cases a code before it looks it up in `DISCOUNTS`. `findDiscount` is gone: anything else that called it no longer builds.",
                [{ path: DISCOUNT, lines: { from: 4, to: 8 } }],
            ),
            stopAt(
                "A discount can be a percent, and the total stops at zero",
                "`amountOf` works a percent out from the total, and the total is held at zero.\n\nNothing rounds a percent to cents, and a review asks about gift cards: whether either matters is for a maintainer to say.",
                [
                    { path: DISCOUNT, lines: { from: 12, to: 13 } },
                    { path: DISCOUNT, lines: { from: 16, to: 17 } },
                ],
                true,
            ),
            stopAt(
                "The code stays when the quantity changes",
                "The fix the title names: the discount is worked out again on the new total, where before the code was cleared. `cart.code` may be `null`, which the first stop allows.",
                [{ path: "src/cart/quantity.ts", lines: { from: 8, to: 10 } }],
            ),
        ],
        mechanical: [{ kind: "lockfile", files: ["package-lock.json"] }],
        not_covered: ["test/cart.test.ts"],
        unread: [],
        cut: null,
    },
    "storefront#434": {
        stops: [
            stopAt(
                "Two sentences reworded",
                'Wording only: "front end" for "front", and "address" for "page".',
                [{ path: "README.md", lines: { from: 3, to: 5 } }],
            ),
        ],
        mechanical: [],
        not_covered: [],
        unread: [],
        cut: null,
    },
    "storefront#412": {
        stops: [
            stopAt(
                "A login never leads back to the login page",
                "`afterLogin` sends the user home when `next` starts with `/login`. Only that prefix is checked: `/LOGIN` still loops, as the thread on line 3 says.",
                [{ path: "src/auth/login.ts", lines: { from: 1, to: 4 } }],
                true,
            ),
            // Its only place named a file the pull request does not change, which the core
            // dropped: the stop is drawn with its words alone.
            stopAt(
                "Nothing else reads it",
                "`afterLogin` is called from the login form alone, so no other page changes with it.",
                [],
            ),
            stopAt("A test for the loop", "One case: a `next` that is the login page itself.", [
                { path: "test/redirect.test.ts", lines: null },
            ]),
        ],
        mechanical: [],
        not_covered: [],
        unread: [],
        cut: null,
    },
    "bonsai-lint#92": {
        stops: [
            stopAt(
                "The nearest folder's threshold wins",
                "`thresholdFor` now takes the file's path and picks the longest folder in `folders` that holds it, else the repository's threshold.\n\nA folder whose threshold is missing gets **0**, not the repository's: is that meant? <img src=x onerror=alert(1)> stays text.",
                [{ path: "src/threshold.ts", lines: { from: 3, to: 8 } }],
                true,
            ),
        ],
        mechanical: [],
        not_covered: ["README.md"],
        unread: ["test/__snapshots__/folders.test.ts.snap"],
        // As the core's `cut_said` words it.
        cut: "The diff is 151204 characters, more than the 150000 a guide is written from: 1 of its 3 files was not read, and is listed as not covered.",
    },
};

/** The agent and model the settings have write guides; an empty model is the agent's default. */
export function writerOf(settings: Pick<Settings, "guide_agent" | "guide_model">): GuideWriter {
    return { agent: settings.guide_agent, model: settings.guide_model || null };
}

/** A moment as the store writes times: `2026-12-05 09:30:00`, in UTC. */
function storeTime(at: number): string {
    return new Date(at).toISOString().replace("T", " ").slice(0, 19);
}

/** A guide as the sample's agent writes it of `pull`, on its head as it is. */
function guideOf(pull: SamplePull, text: GuideText, writer: GuideWriter, at: number): Guide {
    return {
        number: pull.number,
        head: pull.head_oid,
        written_at: storeTime(at),
        writer,
        ...structuredClone(text),
    };
}

/** The sample repository whose lists' checks GitHub gives up counting, and what `gh` says. */
const UNCOUNTED = "bonsai-lint";
const COUNTS_TIMED_OUT = "HTTP 504: 504 Gateway Timeout (https://api.github.com/graphql)";

/** What `gh` says in a repository that is not on GitHub, as fsum is in the sample. */
const NOT_ON_GITHUB =
    "none of the git remotes configured for this repository point to a known GitHub host";

function wait(): Promise<void> {
    return new Promise((done) => setTimeout(done, ANSWERS_IN));
}

function listed(pull: SamplePull): ReviewListEntry {
    const { number, title, author, head, base, draft, review, updated_at, checks } = pull;
    return {
        number,
        title,
        author,
        head,
        base,
        draft,
        review,
        updated_at,
        checks: checksCounted(checks),
    };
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
    /** The guides kept, by `<repository>#<number>`: #92's from the start, written hours ago. */
    private readonly guides = new Map<string, Guide>(keptAtFirst());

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
            return { pulls: [], unavailable: NOT_ON_GITHUB, checks_unread: null };
        }
        const chosen = pulls.filter((pull) => pull.state === "open" && listedIn(pull, kind));
        if (project === UNCOUNTED) {
            const uncounted = chosen.map((pull) => ({ ...listed(pull), checks: null }));
            return { pulls: uncounted, unavailable: null, checks_unread: COUNTS_TIMED_OUT };
        }
        return { pulls: chosen.map(listed), unavailable: null, checks_unread: null };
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

    /** The guide kept for a pull request, whatever head it is of; asks GitHub nothing. */
    guide(project: string, number: number): Guide | null {
        return structuredClone(this.guides.get(`${project}#${number}`) ?? null);
    }

    /** Writes a guide on the head as it is now, by `writer`, in place of the one kept. */
    writeGuide(project: string, number: number, writer: GuideWriter): Guide {
        const pull = this.one(project, number);
        if (pull.diff_refused !== null) {
            throw new Error(
                `GitHub would not give this pull request's diff, so there is nothing to write a guide from: ${pull.diff_refused}`,
            );
        }
        const text = GUIDE_TEXTS[`${project}#${number}`];
        if (!text) {
            throw new Error("the answer was not a guide: it has no stops");
        }
        const written = guideOf(pull, text, writer, Date.now());
        this.guides.set(`${project}#${number}`, written);
        return structuredClone(written);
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

/** The guides kept before the window opens: #92's, written three hours before on its head. */
function keptAtFirst(): [string, Guide][] {
    const pull = bonsaiLint().find((one) => one.number === 92);
    const text = GUIDE_TEXTS["bonsai-lint#92"];
    if (!(pull && text)) {
        return [];
    }
    const writer = { agent: "claude", model: "sonnet" };
    return [["bonsai-lint#92", guideOf(pull, text, writer, Date.now() - 3 * HOUR)]];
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
    | "projectReviewGuide"
    | "projectReviewGuideWrite"
>;

/**
 * The sample's pull requests to review. `projects` are the sample's repositories as they are
 * now, and `writer` the agent and model the settings have write guides.
 */
export function reviewsApi(projects: () => Project[], writer: () => GuideWriter): ReviewsApi {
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
        projectReviewGuide: async (project, number) => {
            await wait();
            return reviews.guide(project, number);
        },
        projectReviewGuideWrite: async (project, number) => {
            await new Promise((done) => setTimeout(done, WRITES_IN));
            return reviews.writeGuide(project, number, writer());
        },
    };
}
