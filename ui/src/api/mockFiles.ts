import { worktreeVersion } from "./mockVersions";
import type { FileListing, FileVersion, TaskFile } from "./types";

// The sample task's worktree as the Files tab walks it and shows its files (`Files.tsx`,
// `FileView.tsx`), as the core lists and reads them (`files.rs`): code in several languages,
// `src/auth/login.ts` holding the sample diff's lines where the diff puts them, so a comment made
// in Changes shows there too; the files the task changed as they are now (`mockVersions.ts`):
// `public/logo.png` and `public/icons/check.svg` images, `docs/scan.tiff` a TIFF the window does
// not draw; `docs/changelog.md` longer than the core reads, so it comes cut short and plain;
// `public/.nojekyll` empty; and `.env`, which `.gitignore` names, so a comment on its lines goes
// without their text.

/** How long the sample takes to read a file, so the skeleton holding its room shows. */
export const FILE_READS_IN = 400;

/** A small worktree to walk through: each folder by its path, with folders ending in a slash. */
const SAMPLE_TREE: Record<string, string[]> = {
    "": [
        ".github/",
        "docs/",
        "public/",
        "src/",
        "test/",
        ".env",
        ".gitignore",
        "README.md",
        "package.json",
    ],
    ".github": ["workflows/"],
    ".github/workflows": ["ci.yml", "e2e.yml"],
    docs: ["changelog.md", "scan.tiff"],
    public: ["icons/", ".nojekyll", "index.html", "logo.png"],
    "public/icons": ["check.svg"],
    src: ["auth/", "main.ts"],
    "src/auth": ["login.ts", "safe-next.ts"],
    test: ["auth/"],
    "test/auth": ["login.test.ts"],
};

/** Whether the sample worktree holds a file at `path`. */
function holds(path: string): boolean {
    const slash = path.lastIndexOf("/");
    const [dir, name] = slash < 0 ? ["", path] : [path.slice(0, slash), path.slice(slash + 1)];
    return SAMPLE_TREE[dir]?.includes(name) ?? false;
}

/** Refuses a path the sample worktree does not hold, in the core's words. */
function refuseOutside(path: string) {
    if (!holds(path)) {
        throw new Error(`\`${path}\` is not a path inside the worktree`);
    }
}

/**
 * Opens a sample file, as the core does: one the sample worktree does not hold is refused in
 * the core's words.
 */
export function openSampleFile(path: string) {
    refuseOutside(path);
}

export function sampleFiles(dir: string): FileListing {
    const names = SAMPLE_TREE[dir] ?? [];
    return {
        entries: names.map((name) => ({ name: name.replace(/\/$/, ""), dir: name.endsWith("/") })),
        more: 0,
    };
}

/** The lines of `src/auth/login.ts`: 12 to 26 are the sample diff's, and 41 the message's. */
const LOGIN = [
    'import { redirect } from "./redirect";',
    'import { readSession } from "./session";',
    "",
    "/** Whether the request is for the login page itself. */",
    "function isLoginPage(request: Request): boolean {",
    '    return new URL(request.url).pathname === "/login";',
    "}",
    "",
    "/** Signs the user in, or sends them to log in first, keeping where they were going. */",
    "// The session cookie is read on every request: it may have expired since the last one.",
    "export async function login(request: Request) {",
    "    const session = await readSession(request);",
    '    const next = new URL(request.url).searchParams.get("next");',
    "    if (!session && !isLoginPage(request)) {",
    // biome-ignore lint/suspicious/noTemplateCurlyInString: a line of sample code, as written
    "        return redirect(`/login?next=${encodeURIComponent(safeNext(next))}`);",
    "    }",
    "    return redirectAfterLogin(next);",
    "}",
    "",
    "/** Where to go after logging in: never back to the login page itself. */",
    "export function safeNext(next: string | null): string {",
    '    if (!next || !next.startsWith("/") || next.startsWith("/login")) {',
    '        return "/dashboard";',
    "    }",
    "    return next;",
    "}",
    "",
    "/** How many redirects in a row are followed before giving up on the dashboard. */",
    "const MOST_HOPS = 3;",
    "",
    "/*",
    " * Where a signed-in user lands: the page they asked for, if it is one of the site's.",
    " *",
    " * Before the fix, a `next` of `/login` sent them back to the login page, which sent",
    " * them here again: the redirect loop. Each hop is counted in the address, so a loop",
    " * that comes back some other way still ends on the dashboard instead of spinning.",
    " */",
    "",
    "/** Sends a signed-in user on to `next`, counting the hops. */",
    "// Called with the address alone, so it is tested without a request.",
    "export function redirectAfterLogin(next: string | null, hops = 0) {",
    "    if (hops >= MOST_HOPS) {",
    '        return redirect("/dashboard");',
    "    }",
    // biome-ignore lint/suspicious/noTemplateCurlyInString: a line of sample code, as written
    "    return redirect(`${safeNext(next)}?hops=${hops + 1}`);",
    "}",
];

const SAFE_NEXT = [
    "/** Where to go after logging in: never back to the login page itself. */",
    "export function safeNext(next: string | null): string {",
    '    if (!next || !next.startsWith("/") || next.startsWith("/login")) {',
    '        return "/dashboard";',
    "    }",
    "    return next;",
    "}",
];

const MAIN = [
    'import { login } from "./auth/login";',
    "",
    "const PORT = Number(process.env.PORT ?? 3000);",
    "",
    "Bun.serve({",
    "    port: PORT,",
    "    fetch: (request) => login(request),",
    "});",
    "",
    // biome-ignore lint/suspicious/noTemplateCurlyInString: a line of sample code, as written
    "console.log(`Storefront on http://localhost:${PORT}`);",
];

const LOGIN_TEST = [
    'import { describe, expect, it } from "vitest";',
    'import { safeNext } from "../../src/auth/login";',
    "",
    'describe("safeNext", () => {',
    '    it("never goes back to the login page", () => {',
    '        expect(safeNext("/login")).toBe("/dashboard");',
    '        expect(safeNext("/login?next=/orders")).toBe("/dashboard");',
    "    });",
    "",
    '    it("keeps a page of the site", () => {',
    '        expect(safeNext("/orders")).toBe("/orders");',
    "    });",
    "",
    '    it("leaves the site for nobody", () => {',
    '        expect(safeNext("https://evil.example.com")).toBe("/dashboard");',
    '        expect(safeNext(null)).toBe("/dashboard");',
    "    });",
    "});",
];

const PACKAGE = [
    "{",
    '    "name": "storefront",',
    '    "private": true,',
    '    "type": "module",',
    '    "scripts": {',
    '        "dev": "bun --watch src/main.ts",',
    '        "test": "vitest run",',
    '        "e2e": "playwright test"',
    "    },",
    '    "devDependencies": {',
    '        "@playwright/test": "1.52.0",',
    '        "vitest": "3.2.0"',
    "    }",
    "}",
];

const CI = [
    "name: CI",
    "",
    "on:",
    "  push:",
    "    branches: [main]",
    "  pull_request:",
    "",
    "jobs:",
    "  test:",
    "    runs-on: ubuntu-latest",
    "    steps:",
    "      - uses: actions/checkout@v4",
    "      - uses: oven-sh/setup-bun@v2",
    "      - run: bun install --frozen-lockfile",
    "      - run: bun run test",
];

const E2E = [
    "name: End to end",
    "",
    "on:",
    "  schedule:",
    '    - cron: "0 3 * * *"',
    "",
    "jobs:",
    "  e2e:",
    "    runs-on: ubuntu-latest",
    "    timeout-minutes: 20",
    "    steps:",
    "      - uses: actions/checkout@v4",
    "      - uses: oven-sh/setup-bun@v2",
    "      - run: bun install --frozen-lockfile",
    "      - run: bunx playwright install --with-deps chromium",
    "      - run: bun run e2e",
];

const GITIGNORE = [
    "node_modules/",
    "dist/",
    "test-results/",
    "# Local settings, never committed.",
    ".env",
];

/** Made-up local settings: what an ignored file holds, whose lines no message quotes. */
const ENV = [
    "# Local settings for the dev server.",
    "PORT=3000",
    "DATABASE_URL=postgres://localhost:5432/storefront",
    "SESSION_COOKIE=storefront_session",
    "LOG_LEVEL=debug",
];

/** The core reads this many bytes of a file at most, as of a diff (`MAX_DIFF_BYTES`). */
const MOST_READ = 400_000;

/**
 * A changelog longer than the core reads, cut as the core cuts it: at the last line end before
 * `MOST_READ`. Too long to colour, so it also shows the window stays quick with thousands of lines.
 */
function changelog(): FileVersion {
    const lines = ["# Changelog", "", "Every release of the storefront, newest first.", ""];
    for (let release = 2000; release > 0; release--) {
        const version = `${Math.floor(release / 100)}.${Math.floor(release / 10) % 10}.${release % 10}`;
        lines.push(
            `## ${version}`,
            "",
            `- Orders: the list keeps its filter after release ${release} is opened and closed.`,
            "- Sign in: an address that leads off the site goes to the dashboard instead.",
            `- Checkout: totals are rounded once, at the end, not per line (#${release + 400}).`,
            "",
        );
    }
    const whole = `${lines.join("\n")}\n`;
    const cut = whole.slice(0, whole.lastIndexOf("\n", MOST_READ) + 1);
    return { kind: "text", text: cut, truncated: true, bytes: whole.length, opens: false };
}

/** A text file of `lines`, each ending in a line break; none is an empty file. */
function text(lines: readonly string[]): FileVersion {
    const written = lines.map((line) => `${line}\n`).join("");
    const bytes = new TextEncoder().encode(written).length;
    return { kind: "text", text: written, truncated: false, bytes, opens: false };
}

/** The sample's own files, by path; the files the task changed are `mockVersions.ts`'s. */
const CONTENTS: ReadonlyMap<string, () => FileVersion> = new Map([
    [".env", () => text(ENV)],
    [".gitignore", () => text(GITIGNORE)],
    [".github/workflows/ci.yml", () => text(CI)],
    [".github/workflows/e2e.yml", () => text(E2E)],
    ["docs/changelog.md", changelog],
    ["package.json", () => text(PACKAGE)],
    ["public/.nojekyll", () => text([])],
    ["src/auth/login.ts", () => text(LOGIN)],
    ["src/auth/safe-next.ts", () => text(SAFE_NEXT)],
    ["src/main.ts", () => text(MAIN)],
    ["test/auth/login.test.ts", () => text(LOGIN_TEST)],
]);

/** What `.gitignore` names. */
const IGNORED = new Set([".env"]);

/**
 * Reads a sample file after `FILE_READS_IN`, as the core reads one: refused if the sample
 * worktree does not hold it, and said ignored if `.gitignore` names it.
 */
export async function sampleFile(path: string): Promise<TaskFile> {
    refuseOutside(path);
    await new Promise((done) => setTimeout(done, FILE_READS_IN));
    const version = worktreeVersion(path) ?? CONTENTS.get(path)?.() ?? text([]);
    return { version, ignored: IGNORED.has(path) };
}
