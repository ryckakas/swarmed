// PROTOTYPE: sample data only.
import type { SessionStatus } from "../api/types";

export interface Question {
    ask: string;
    short: string;
    multi: boolean;
    options: { label: string; note: string }[];
}
export type Ask =
    | { kind: "permission"; tool: string; why: string; what: string }
    | { kind: "plan"; what: string }
    | { kind: "question"; questions: Question[] };
export interface Item {
    who: "me" | "agent" | "tools" | "view" | "app" | "image" | "host" | "error";
    text: string;
    more?: string[];
    images?: number;
}
export interface Session {
    id: number;
    task: number;
    parent?: number;
    title: string;
    agent: string;
    role?: string;
    status: SessionStatus;
    unread?: boolean;
    agents?: number;
    commands?: number;
    since: string;
    items: Item[];
    ask?: Ask;
    queue: string[];
    draft: string;
    images: number;
    pinned?: boolean;
    snoozed?: string;
    closed?: boolean;
}
export interface ChangedFile {
    path: string;
    added: number;
    removed: number;
    turn: boolean;
    diff: string;
}
export interface Task {
    id: number;
    project: string;
    name: string;
    done?: boolean;
    files: ChangedFile[];
}
export interface Host {
    id: string;
    name: string;
    colour: string;
    tasks: Task[];
    sessions: Session[];
}

const LOGIN: ChangedFile[] = [
    {
        path: "src/auth/redirect.ts",
        added: 9,
        removed: 3,
        turn: true,
        diff: `@@ -14,9 +14,15 @@ export function afterLogin(url: URL)
     const next = url.searchParams.get("next");
-    if (next) {
-        return redirect(next);
-    }
+    // A page behind the login sends here again: never go back to it.
+    if (next && !isLoginPage(next)) {
+        return redirect(safePath(next));
+    }
+    return redirect("/account");
+}
+
+function isLoginPage(path: string) {
+    return path.startsWith("/login");
 }`,
    },
    {
        path: "src/auth/redirect.test.ts",
        added: 6,
        removed: 0,
        turn: true,
        diff: `@@ -1,4 +1,10 @@
 import { afterLogin } from "./redirect";
+
+test("never returns to the login page", () => {
+    const url = new URL("https://shop.test/login?next=/login");
+    expect(afterLogin(url).location).toBe("/account");
+});
 
 test("goes to the page asked for", () => {`,
    },
    {
        path: "docs/auth.md",
        added: 1,
        removed: 1,
        turn: false,
        diff: `@@ -8,3 +8,3 @@
 After signing in, a shopper goes to the page they asked for,
-whatever it is.
+unless that is the login page itself.`,
    },
];

const base = { queue: [], draft: "", images: 0 };

export const VIEW = `<style>body{margin:0;font:15px system-ui;color:#e6e3da;background:#241c2e;padding:14px}
h4{margin:0 0 10px}.r{display:flex;gap:8px;align-items:center;margin:8px 0}.r span{width:46px}.b{height:14px;flex:none;border-radius:4px;background:#6cc4ff}
button{font:inherit;padding:10px 14px;border-radius:8px;border:1px solid #55456a;background:#33283f;color:inherit}</style>
<h4>Redirects per sign-in</h4><div class=r><span>before</span><div class=b style="width:180px"></div>9</div>
<div class=r><span>after</span><div class=b id=a style="width:20px;background:#7fb58a"></div>1</div>
<button onclick="this.textContent='Shown for guests: 0'">Guests only</button>`;

export function hosts(): Host[] {
    return [
        {
            id: "mac",
            name: "MacBook",
            colour: "var(--teal)",
            tasks: [
                { id: 1, project: "storefront", name: "fix-login-redirect", files: LOGIN },
                { id: 2, project: "storefront", name: "invoice-export", files: LOGIN.slice(2) },
                { id: 3, project: "bonsai-lint", name: "rule-engine", files: LOGIN.slice(0, 2) },
                { id: 4, project: "bonsai-lint", name: "rust-support", files: [] },
                { id: 5, project: "Chats", name: "what-is-a-monad", files: [] },
                { id: 6, project: "storefront", name: "dark-mode", done: true, files: [] },
            ],
            sessions: [
                {
                    ...base,
                    id: 11,
                    task: 1,
                    title: "Fix the redirect loop after login",
                    agent: "Claude Code",
                    status: "waiting",
                    commands: 1,
                    since: "4 min",
                    pinned: true,
                    items: [
                        {
                            who: "me",
                            text: "After signing in, some shoppers bounce between /login and /account. Find out why and fix it.",
                        },
                        {
                            who: "tools",
                            text: "Read 6 files, searched twice",
                            more: [
                                "Read src/auth/redirect.ts",
                                "Search next= in src",
                                "Read src/auth/session.ts",
                            ],
                        },
                        {
                            who: "agent",
                            text: "The loop comes from `next`. When a session expires **on the login page itself**, `next` is `/login`, so signing in sends the shopper straight back:\n\n1. `/login?next=/login`\n2. signed in, redirect to `next`\n3. `/login` again\n\nI made `afterLogin` refuse the login page, and never leave the shop.",
                        },
                        {
                            who: "tools",
                            text: "Edited 2 files",
                            more: ["Edit src/auth/redirect.ts", "Edit src/auth/redirect.test.ts"],
                        },
                        { who: "view", text: "Redirects per sign-in" },
                        { who: "agent", text: "Now I want to run the tests before I go on." },
                    ],
                    ask: {
                        kind: "permission",
                        tool: "Bash",
                        why: "Run the sign-in tests",
                        what: "pnpm test src/auth --run --reporter=verbose",
                    },
                },
                {
                    ...base,
                    id: 12,
                    task: 1,
                    title: "Write a regression test for the loop",
                    agent: "Codex",
                    status: "working",
                    commands: 1,
                    since: "1 min",
                    items: [
                        {
                            who: "me",
                            text: "Write a browser test that signs in from an expired session.",
                        },
                        { who: "tools", text: "Read 3 files", more: ["Read e2e/login.spec.ts"] },
                        {
                            who: "agent",
                            text: "There is a fixture for expired sessions already. I am building on it.",
                        },
                    ],
                },
                {
                    ...base,
                    id: 21,
                    task: 2,
                    title: "Why does the export drop rows?",
                    agent: "Claude Code",
                    status: "idle",
                    unread: true,
                    since: "12 min",
                    items: [
                        { who: "me", text: "The CSV export loses rows past 10,000. Why?" },
                        {
                            who: "agent",
                            text: "The export reads one page of 10,000 and never asks for the next. The fix is small: follow `next_cursor` until it is empty.\n\nShall I make it?",
                        },
                        { who: "app", text: "Invoice preview" },
                    ],
                },
                {
                    ...base,
                    id: 31,
                    task: 3,
                    title: "Plan the rule engine",
                    agent: "Claude Code",
                    role: "Broodkeeper",
                    status: "waiting",
                    since: "26 min",
                    agents: 0,
                    items: [
                        {
                            who: "me",
                            text: "Plan how rules are loaded, so that a team can add its own.",
                        },
                        {
                            who: "agent",
                            text: "Two things decide the shape of this, so I would rather ask.",
                        },
                    ],
                    ask: {
                        kind: "question",
                        questions: [
                            {
                                ask: "Where should a team's own rules live?",
                                short: "Place",
                                multi: false,
                                options: [
                                    {
                                        label: "In the repository",
                                        note: "Reviewed like code, the same for everyone",
                                    },
                                    {
                                        label: "In a package",
                                        note: "Shared between repositories, with versions",
                                    },
                                    {
                                        label: "Both",
                                        note: "More to build: which one wins has to be settled",
                                    },
                                ],
                            },
                            {
                                ask: "Which languages come first?",
                                short: "Languages",
                                multi: true,
                                options: [
                                    { label: "TypeScript", note: "Most of the rules asked for" },
                                    { label: "Rust", note: "The parser is ready" },
                                    { label: "Go", note: "Needs a parser" },
                                ],
                            },
                        ],
                    },
                },
                {
                    ...base,
                    id: 32,
                    task: 3,
                    parent: 31,
                    title: "Build the rule loader",
                    agent: "Claude Code",
                    role: "Worker",
                    status: "idle",
                    agents: 2,
                    since: "3 min",
                    items: [
                        { who: "me", text: "Build the loader as the plan says." },
                        {
                            who: "agent",
                            text: "Two sub-agents are porting the built-in rules. I go on when they are back.",
                        },
                    ],
                },
                {
                    ...base,
                    id: 41,
                    task: 4,
                    title: "Sketch a Rust language spec",
                    agent: "Cursor",
                    status: "errored",
                    since: "40 min",
                    items: [
                        { who: "me", text: "Sketch how Rust files are read." },
                        { who: "host", text: "Claude Code's screen /login" },
                        { who: "error", text: "The agent stopped: connection reset by peer" },
                    ],
                },
                {
                    ...base,
                    id: 51,
                    task: 5,
                    title: "What is a monad, in plain words?",
                    agent: "Claude Code",
                    status: "idle",
                    since: "2 h",
                    items: [
                        { who: "me", text: "What is a monad, in plain words?" },
                        {
                            who: "agent",
                            text: "A way to chain steps that each may do something extra, such as fail, without writing that extra by hand at every step.",
                        },
                    ],
                },
            ],
        },
        {
            id: "mini",
            name: "Mac mini",
            colour: "var(--violet)",
            tasks: [
                { id: 101, project: "home-lab", name: "backup-rotation", files: LOGIN.slice(2) },
            ],
            sessions: [
                {
                    ...base,
                    id: 111,
                    task: 101,
                    title: "Rotate the nightly backups",
                    agent: "Claude Code",
                    status: "working",
                    since: "8 min",
                    items: [
                        { who: "me", text: "Keep seven daily and four weekly backups." },
                        { who: "agent", text: "Reading how they are made today." },
                    ],
                },
            ],
        },
    ];
}
