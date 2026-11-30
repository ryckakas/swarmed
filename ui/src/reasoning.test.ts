import { describe, expect, it } from "vitest";
import { splitReasoning, thoughtLine } from "./reasoning";

describe("splitReasoning", () => {
    it("leaves a reply without reasoning as it is", () => {
        expect(splitReasoning("Done.\n")).toEqual({ thinking: null, reply: "Done.\n" });
    });

    it("takes out a block of reasoning at the start, whichever tag it is in", () => {
        for (const tag of ["think", "thinking", "thought", "reasoning", "contemplator"]) {
            expect(splitReasoning(`\n<${tag}>\nWhy.\n</${tag}>\n\nBecause.`)).toEqual({
                thinking: "Why.",
                reply: "\n\nBecause.",
            });
        }
        expect(splitReasoning("<THINK>Why.</Think>Because.")).toEqual({
            thinking: "Why.",
            reply: "Because.",
        });
    });

    it("cuts the reply where the closing tag stands, whatever the reasoning's letters", () => {
        // Lowercased, `İ` is two characters: places in a lowercased copy are not the text's.
        expect(splitReasoning("<think>İstanbul İİ why.</think>Because it is.")).toEqual({
            thinking: "İstanbul İİ why.",
            reply: "Because it is.",
        });
        expect(splitReasoning("<THINK>Why.</th", true)).toEqual({ thinking: "Why.", reply: "" });
    });

    it("takes the reply out of the answer tag it is wrapped in", () => {
        expect(
            splitReasoning("<think>Why.</think>\n<final_answer>\nBecause.\n</final_answer>\n"),
        ).toEqual({
            thinking: "Why.",
            reply: "Because.",
        });
        expect(splitReasoning("<final_answer>Because.</final_answer>\nP.S. Done.")).toEqual({
            thinking: null,
            reply: "Because.\nP.S. Done.",
        });
        expect(splitReasoning("<answer>Because.</answer>")).toEqual({
            thinking: null,
            reply: "Because.",
        });
    });

    it("leaves tags that do not open the reply as the reply's own", () => {
        const text = "Use `<think>` to wrap it:\n\n<think>this</think>";
        expect(splitReasoning(text)).toEqual({ thinking: null, reply: text });
    });

    it("counts a block not closed yet as all reasoning", () => {
        expect(splitReasoning("<think>Which file", true)).toEqual({
            thinking: "Which file",
            reply: "",
        });
        expect(splitReasoning("<think>Which file")).toEqual({ thinking: "Which file", reply: "" });
    });

    it("never shows a tag only partly written while it streams", () => {
        expect(splitReasoning("<contem", true)).toEqual({ thinking: null, reply: "" });
        expect(splitReasoning("<think>Why.</th", true)).toEqual({ thinking: "Why.", reply: "" });
        expect(splitReasoning("<think>Why.</think>\n<final_an", true)).toEqual({
            thinking: "Why.",
            reply: "",
        });
        expect(splitReasoning("<final_answer>Because.</final_", true)).toEqual({
            thinking: null,
            reply: "Because.",
        });
        // Finished, what looks like the start of a tag is the reply's own.
        expect(splitReasoning("<contem")).toEqual({ thinking: null, reply: "<contem" });
        // Streaming, so is the start of any other tag.
        expect(splitReasoning("<div", true)).toEqual({ thinking: null, reply: "<div" });
    });
});

describe("thoughtLine", () => {
    it("is the first line that is not blank, without the stars of a heading", () => {
        expect(thoughtLine("\n\n**Reading the tests**\n\nThey cover it.")).toBe(
            "Reading the tests",
        );
        expect(thoughtLine("  Which file?\nauth.rs")).toBe("Which file?");
        expect(thoughtLine("")).toBe("");
    });
});
