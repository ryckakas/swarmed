import { describe, expect, it } from "vitest";
// The diff the core's guide tests read too (`guides/diff.rs`): both sides must name its files alike.
import sharedFixture from "../../crates/core/tests/integration/fixtures/guide.diff?raw";
import { parseDiff, placeOf, placesOf, splitDiff, splitPath, unquoted } from "./diff";

const DIFF = `diff --git a/src/auth/login.ts b/src/auth/login.ts
index 1a2b3c4..5d6e7f8 100644
--- a/src/auth/login.ts
+++ b/src/auth/login.ts
@@ -10,4 +10,5 @@ export function login() {
 const a = 1;
-const b = 2;
+const b = 3;
+const c = 4;
 return a;
\\ No newline at end of file
`;

describe("parseDiff", () => {
    it("numbers the lines of both sides and drops the file header", () => {
        expect(parseDiff(DIFF)).toEqual([
            { kind: "hunk", text: "export function login() {" },
            { kind: "context", text: "const a = 1;", oldLine: 10, newLine: 10 },
            { kind: "removed", text: "const b = 2;", oldLine: 11 },
            { kind: "added", text: "const b = 3;", newLine: 11 },
            { kind: "added", text: "const c = 4;", newLine: 12 },
            { kind: "context", text: "return a;", oldLine: 12, newLine: 13 },
            { kind: "note", text: "No newline at end of file" },
        ]);
    });

    it("keeps what git says instead of lines", () => {
        const binary =
            "diff --git a/logo.png b/logo.png\nBinary files a/logo.png and b/logo.png differ\n";
        expect(parseDiff(binary)).toEqual([
            { kind: "note", text: "Binary files a/logo.png and b/logo.png differ" },
        ]);
    });

    it("reads a new file's diff, which starts at line one", () => {
        const added =
            "diff --git a/n b/n\nnew file\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n+one\n+two\n";
        expect(parseDiff(added).slice(1)).toEqual([
            { kind: "added", text: "one", newLine: 1 },
            { kind: "added", text: "two", newLine: 2 },
        ]);
    });
});

describe("splitPath", () => {
    it("separates the folder from the file name", () => {
        expect(splitPath("src/auth/login.ts")).toEqual({ folder: "src/auth/", name: "login.ts" });
        expect(splitPath("README.md")).toEqual({ folder: "", name: "README.md" });
    });
});

const MANY = `diff --git a/src/cart.ts b/src/cart.ts
index 1111111..2222222 100644
--- a/src/cart.ts
+++ b/src/cart.ts
@@ -1,2 +1,2 @@
-const a = 1;
+const a = 2;
 const b = 3;
diff --git a/old name.ts b/new name.ts
similarity index 90%
rename from old name.ts
rename to new name.ts
index 3333333..4444444 100644
--- a/old name.ts	
+++ b/new name.ts	
@@ -1 +1 @@
-x
+y
diff --git a/docs/new.md b/docs/new.md
new file mode 100644
index 0000000..5555555
--- /dev/null
+++ b/docs/new.md
@@ -0,0 +1 @@
+hello
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
index 6666666..0000000
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/logo with space.png b/logo with space.png
new file mode 100644
index 0000000..7777777
Binary files /dev/null and b/logo with space.png differ
diff --git "a/Z\\303\\274rich.txt" "b/Z\\303\\274rich.txt"
index 8888888..9999999 100644
--- "a/Z\\303\\274rich.txt"
+++ "b/Z\\303\\274rich.txt"
@@ -1 +1 @@
-a
+b
`;

describe("splitDiff", () => {
    const files = splitDiff(MANY);

    it("finds every file, in order, each with its own part", () => {
        expect(files.map((file) => file.path)).toEqual([
            "src/cart.ts",
            "new name.ts",
            "docs/new.md",
            "gone.txt",
            "logo with space.png",
            "Zürich.txt",
        ]);
        expect(files[0]?.text.split("\n")[0]).toBe("diff --git a/src/cart.ts b/src/cart.ts");
        expect(files[0]?.text.endsWith(" const b = 3;")).toBe(true);
    });

    it("gives each part to parseDiff as one file's diff", () => {
        expect(parseDiff(files[0]?.text ?? "")).toEqual([
            { kind: "hunk", text: "" },
            { kind: "removed", text: "const a = 1;", oldLine: 1 },
            { kind: "added", text: "const a = 2;", newLine: 1 },
            { kind: "context", text: "const b = 3;", oldLine: 2, newLine: 2 },
        ]);
    });

    it("says where a renamed file was, and that a new one was nowhere", () => {
        expect(files[1]).toMatchObject({ path: "new name.ts", oldPath: "old name.ts" });
        expect(files[2]).toMatchObject({ path: "docs/new.md", oldPath: null, binary: false });
        expect(files[0]?.oldPath).toBe("src/cart.ts");
    });

    it("names a deleted file by where it was", () => {
        expect(files[3]).toMatchObject({ path: "gone.txt", oldPath: "gone.txt" });
    });

    it("tells a binary file, named by its header alone", () => {
        expect(files[4]).toMatchObject({
            path: "logo with space.png",
            binary: true,
            oldPath: null,
        });
    });

    it("reads a quoted name's bytes", () => {
        expect(files[5]?.path).toBe("Zürich.txt");
        expect(unquoted('"tab\\there"')).toBe("tab\there");
        expect(unquoted("plain.txt")).toBe("plain.txt");
    });

    it("keeps a character outside the first plane whole, beside escapes and octal bytes", () => {
        expect(unquoted('"a🙂\\tb"')).toBe("a🙂\tb");
        expect(unquoted('"\\360\\237\\231\\202 and 🙂"')).toBe("🙂 and 🙂");
        const quoted = splitDiff(
            [
                'diff --git "a/notes/a🙂\\tb.md" "b/notes/a🙂\\tb.md"',
                "index 1..2 100644",
                '--- "a/notes/a🙂\\tb.md"',
                '+++ "b/notes/a🙂\\tb.md"',
                "@@ -1 +1 @@",
                "-old",
                "+new",
            ].join("\n"),
        );
        expect(quoted.map((file) => file.path)).toEqual(["notes/a🙂\tb.md"]);
    });

    it("finds nothing in nothing, and leaves out what comes before the first file", () => {
        expect(splitDiff("")).toEqual([]);
        expect(splitDiff("warning: something\n")).toEqual([]);
    });
});

describe("placeOf", () => {
    it("places a removed line in the old file and any other code line in the new one", () => {
        expect(placeOf({ kind: "removed", text: "x", oldLine: 4 })).toEqual({
            line: 4,
            side: "old",
        });
        expect(placeOf({ kind: "added", text: "x", newLine: 5 })).toEqual({ line: 5, side: "new" });
        expect(placeOf({ kind: "context", text: "x", oldLine: 3, newLine: 6 })).toEqual({
            line: 6,
            side: "new",
        });
        expect(placeOf({ kind: "hunk", text: "" })).toBeNull();
    });
});

describe("placesOf", () => {
    it("places a line that did not change in both files, any other line in one", () => {
        expect(placesOf({ kind: "context", text: "x", oldLine: 3, newLine: 6 })).toEqual([
            { line: 6, side: "new" },
            { line: 3, side: "old" },
        ]);
        expect(placesOf({ kind: "removed", text: "x", oldLine: 4 })).toEqual([
            { line: 4, side: "old" },
        ]);
        expect(placesOf({ kind: "note", text: "Binary files differ" })).toEqual([]);
    });
});

describe("splitDiff on the diff the core's guides are tested with", () => {
    it("names each file as the core does: renamed, new, deleted, binary and quoted", () => {
        const files = splitDiff(sharedFixture);
        expect(files.map((file) => [file.path, file.oldPath, file.binary])).toEqual([
            ["src/cart.rs", "src/cart.rs", false],
            ["src/basket.rs", "src/trolley.rs", false],
            ["src/totals.rs", null, false],
            ["src/legacy.rs", "src/legacy.rs", false],
            ["assets/logo.png", "assets/logo.png", true],
            ["docs/Zürich notes.md", "docs/Zürich notes.md", false],
            ["Cargo.lock", "Cargo.lock", false],
        ]);
    });

    it("is read as it is written, its context lines of a single space kept", () => {
        expect(sharedFixture.split("\n").filter((line) => line === " ")).toHaveLength(4);
    });

    it("gives each file its own part, which joined are the whole diff", () => {
        const files = splitDiff(sharedFixture);
        expect(files.map((file) => file.text).join("\n")).toBe(sharedFixture.replace(/\n+$/, ""));
    });
});
