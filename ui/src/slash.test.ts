import { describe, expect, it } from "vitest";
import type { SlashCommand } from "./api/types";
import {
    calledCommand,
    firstPlaceholder,
    goesAtOnce,
    kindLabel,
    opensChoice,
    SUGGESTION_LIMIT,
    sentOn,
    sideQuestionOf,
    slashMatches,
    slashQuery,
    stepActive,
    takenBySwarmed,
    withCommand,
} from "./slash";

describe("slashQuery", () => {
    it("is the name typed so far while a command is being named", () => {
        expect(slashQuery("/")).toBe("");
        expect(slashQuery("/rev")).toBe("rev");
    });

    it("is null once the name is finished, and for any other text", () => {
        expect(slashQuery("/review ")).toBeNull();
        expect(slashQuery("/review the diff")).toBeNull();
        expect(slashQuery("see /review")).toBeNull();
        expect(slashQuery("")).toBeNull();
    });
});

describe("slashMatches", () => {
    const commands = ["security-review", "review", "context", "code-review", "review"];

    it("puts names starting with the query before names containing it", () => {
        expect(slashMatches("rev", commands)).toEqual(["review", "code-review", "security-review"]);
        expect(slashMatches("REV", commands)[0]).toBe("review");
    });

    it("lists everything, sorted and without duplicates, for an empty query", () => {
        expect(slashMatches("", commands)).toEqual([
            "code-review",
            "context",
            "review",
            "security-review",
        ]);
    });

    it("shows a limited number at once", () => {
        const many = Array.from({ length: 30 }, (_, index) => `command-${index}`);
        expect(slashMatches("", many)).toHaveLength(SUGGESTION_LIMIT);
    });
});

describe("firstPlaceholder", () => {
    it("finds the first place to fill in", () => {
        expect(firstPlaceholder("Review {{file}} for {{what}}.")).toEqual([7, 15]);
        expect(firstPlaceholder("{{}}")).toEqual([0, 4]);
    });

    it("finds none in a prompt without one, or with braces that are code", () => {
        expect(firstPlaceholder("Explain this.")).toBeNull();
        expect(firstPlaceholder("const a = { b: {} };")).toBeNull();
        expect(firstPlaceholder("{{open\nclose}}")).toBeNull();
    });
});

describe("choosing", () => {
    it("leaves the name ready for arguments", () => {
        expect(withCommand("review")).toBe("/review ");
    });

    it("wraps round the list in both directions", () => {
        expect(stepActive(2, 1, 3)).toBe(0);
        expect(stepActive(0, -1, 3)).toBe(2);
        expect(stepActive(0, 1, 0)).toBe(0);
    });
});

describe("what becomes of a command", () => {
    const commands: SlashCommand[] = [
        { name: "usage", kind: "screen", note: "" },
        { name: "model", kind: "setting", note: "" },
        { name: "review", kind: "prompt", note: "" },
        { name: "rename", kind: "terminal", note: "A session is renamed by pressing its title." },
        { name: "vim", kind: "terminal", note: "" },
        { name: "rewind", kind: "choice", note: "Use Edit from here." },
    ];

    it("is said beside it in the list, unless it is simply sent", () => {
        expect(kindLabel(commands[0])).toBe("shown here");
        expect(kindLabel(commands[1])).toBe("asks here");
        expect(kindLabel(commands[2])).toBeNull();
        expect(kindLabel(commands[3])).toBe(
            "not sent. A session is renamed by pressing its title.",
        );
        expect(kindLabel(commands[4])).toBe("not sent");
        expect(kindLabel(commands[5])).toBe("opens here");
        expect(kindLabel(undefined)).toBeNull();
    });

    it("opens a choice of Swarmed's own only when typed alone", () => {
        expect(opensChoice("/rewind", commands)).toBe(true);
        expect(opensChoice("  /rewind  ", commands)).toBe(true);
        expect(opensChoice("/rewind to before the bug", commands)).toBe(false);
        expect(opensChoice("/usage", commands)).toBe(false);
        expect(opensChoice("rewind", commands)).toBe(false);
    });

    it("is found by the message's first word", () => {
        expect(calledCommand("/usage", commands)?.name).toBe("usage");
        expect(calledCommand("  /model opus", commands)?.name).toBe("model");
        expect(calledCommand("/usages", commands)).toBeNull();
        expect(calledCommand("see /usage", commands)).toBeNull();
        expect(calledCommand("", commands)).toBeNull();
    });

    it("is handed over at once when Swarmed does it, and waits its turn when the agent does", () => {
        expect(takenBySwarmed("/usage", commands)).toBe(true);
        expect(takenBySwarmed("/model opus", commands)).toBe(true);
        expect(takenBySwarmed("/rename x", commands)).toBe(true);
        expect(takenBySwarmed("/review this", commands)).toBe(false);
        expect(takenBySwarmed("/my-skill", commands)).toBe(false);
        expect(takenBySwarmed("hello", commands)).toBe(false);
    });

    it("waits its turn when it goes with files, images, sessions or pull requests, which only the agent takes", () => {
        const alone = { files: [], images: [], sessions: [], github: [] };
        expect(goesAtOnce("/usage", alone, commands)).toBe(true);
        expect(goesAtOnce("/usage", { ...alone, sessions: [4] }, commands)).toBe(false);
        expect(goesAtOnce("/usage", { ...alone, github: [142] }, commands)).toBe(false);
        expect(goesAtOnce("/usage", { ...alone, files: ["/a"] }, commands)).toBe(false);
        expect(goesAtOnce("hello", alone, commands)).toBe(false);
    });

    it("leaves a first message only what is sent to the agent", () => {
        expect(sentOn(commands).map((command) => command.name)).toEqual(["review"]);
    });
});

describe("sideQuestionOf", () => {
    it("takes what follows /btw as the question, trimmed", () => {
        expect(sideQuestionOf("/btw what did it decide about the cache?")).toBe(
            "what did it decide about the cache?",
        );
        expect(sideQuestionOf("  /btw   why?  ")).toBe("why?");
        expect(sideQuestionOf("/btw first line\nsecond line")).toBe("first line\nsecond line");
    });

    it("opens the side chat with nothing asked for /btw alone", () => {
        expect(sideQuestionOf("/btw")).toBe("");
        expect(sideQuestionOf("/btw   ")).toBe("");
        expect(sideQuestionOf(" /btw\n")).toBe("");
    });

    it("is nothing for any other message", () => {
        expect(sideQuestionOf("/btwx what")).toBeNull();
        expect(sideQuestionOf("by the way /btw")).toBeNull();
        expect(sideQuestionOf("/rewind")).toBeNull();
        expect(sideQuestionOf("btw what")).toBeNull();
        expect(sideQuestionOf("")).toBeNull();
    });
});
