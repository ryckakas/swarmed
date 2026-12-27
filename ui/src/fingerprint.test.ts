import { describe, expect, it } from "vitest";
import { type BuiltFile, fileList, fingerprint } from "./fingerprint";

const file = (name: string, content: string): BuiltFile => ({
    name,
    content: new TextEncoder().encode(content),
});

const PAGE = file("index.html", "<!doctype html>");
const SCRIPT = file("assets/index.js", "export {};");
const STYLE = file("assets/index.css", "body {}");
const FILES = [PAGE, SCRIPT, STYLE];

describe("fingerprint", () => {
    it("is 64 lowercase hex characters, the same each time", async () => {
        const value = await fingerprint(FILES);
        expect(value).toMatch(/^[0-9a-f]{64}$/);
        expect(await fingerprint(FILES)).toBe(value);
    });

    it("is the SHA-256 of each name and content behind its length, by code unit", async () => {
        const length = (bytes: number) => `${"\0".repeat(7)}${String.fromCharCode(bytes)}`;
        // A locale would put "a" before "B".
        const { content } = file("", `${length(1)}B${length(0)}${length(1)}a${length(2)}bc`);
        const digest = await crypto.subtle.digest("SHA-256", new Uint8Array(content));
        const hex = Array.from(new Uint8Array(digest), (byte) =>
            byte.toString(16).padStart(2, "0"),
        );
        expect(await fingerprint([file("a", "bc"), file("B", "")])).toBe(hex.join(""));
    });

    it("does not depend on the order the files come in", async () => {
        const value = await fingerprint(FILES);
        expect(await fingerprint([STYLE, PAGE, SCRIPT])).toBe(value);
        expect(await fingerprint([SCRIPT, STYLE, PAGE])).toBe(value);
    });

    const others: [string, BuiltFile[]][] = [
        ["a changed byte", [PAGE, SCRIPT, file(STYLE.name, "body { }")]],
        ["a changed name", [PAGE, SCRIPT, file("assets/index2.css", "body {}")]],
        ["a file added", [...FILES, file("assets/empty.js", "")]],
        ["a file removed", [PAGE, SCRIPT]],
        ["no file at all", []],
        [
            "two contents swapped",
            [PAGE, file(SCRIPT.name, "body {}"), file(STYLE.name, "export {};")],
        ],
    ];
    it.each(others)("is another for %s", async (_, files) => {
        expect(await fingerprint(files)).not.toBe(await fingerprint(FILES));
    });

    it("is another once bytes move between a name and its content", async () => {
        const value = await fingerprint([file("ab", "c")]);
        expect(await fingerprint([file("a", "bc")])).not.toBe(value);
        expect(await fingerprint([file("abc", "")])).not.toBe(value);
    });

    it("is another once bytes move from one file to the next", async () => {
        const value = await fingerprint([file("a", "xy"), file("b", "z")]);
        expect(await fingerprint([file("a", "x"), file("b", "yz")])).not.toBe(value);
        expect(await fingerprint([file("a", "xybz")])).not.toBe(value);
    });
});

describe("fileList", () => {
    // The digests of "abc" and of nothing, as the standard gives them (FIPS 180-2).
    const ABC = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const NOTHING = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    it("has a line for each file, by code unit, each ended by a line feed", async () => {
        // A locale would put "a" before "B".
        const list = await fileList([file("assets/a.js", "abc"), file("assets/B.css", "")]);
        expect(list).toBe(`${NOTHING} assets/B.css\n${ABC} assets/a.js\n`);
    });

    it("does not depend on the order the files come in", async () => {
        const list = await fileList(FILES);
        expect(await fileList([STYLE, PAGE, SCRIPT])).toBe(list);
        expect(await fileList([SCRIPT, STYLE, PAGE])).toBe(list);
    });

    it("leaves out the page itself, and no other page", async () => {
        const other = file("assets/index.html", "abc");
        expect(await fileList([PAGE, other])).toBe(`${ABC} assets/index.html\n`);
        expect(await fileList([PAGE])).toBe("");
    });

    it("has other lines for changed files alone", async () => {
        const before = (await fileList(FILES)).split("\n");
        const after = (await fileList([PAGE, SCRIPT, file(STYLE.name, "body { }")])).split("\n");
        expect(after).toHaveLength(before.length);
        expect(after.filter((line) => !before.includes(line))).toEqual([
            expect.stringMatching(/^[0-9a-f]{64} assets\/index\.css$/),
        ]);
    });
});
