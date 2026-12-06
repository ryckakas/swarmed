import { describe, expect, it } from "vitest";
import { messageParts } from "./pastes";
import { noticeState, noticesApart, type TaskNotice } from "./taskNotices";

// Every id, path, title, result and figure here is made up.

/** A notification as Claude Code writes one, with the fields given, one per line. */
function block(...fields: string[]): string {
    return ["<task-notification>", ...fields, "</task-notification>"].join("\n");
}

const FINISHED = block(
    "<task-id>demo-worker-42</task-id>",
    "<tool-use-id>toolu_demo_042</tool-use-id>",
    "<output-file>/tmp/swarmed-demo/tasks/demo-worker-42.output</output-file>",
    "<status>completed</status>",
    '<summary>Agent "Example documentation check" finished</summary>',
    "<note>A resumed demo task can report completion again under the same task ID.</note>",
    "<result>The example report was delivered in a separate message. This notification contains status metadata only.</result>",
    "<usage>",
    "<subagent_tokens>1200</subagent_tokens>",
    "<tool_uses>4</tool_uses>",
    "<duration_ms>9000</duration_ms>",
    "</usage>",
);

/** The one notice in `text`, which must hold exactly one. */
function onlyNotice(text: string): TaskNotice {
    const notices = noticesApart(text).flatMap((piece) =>
        piece.kind === "notice" ? [piece.notice] : [],
    );
    expect(notices).toHaveLength(1);
    const [notice] = notices;
    if (notice === undefined) {
        throw new Error("no notice");
    }
    return notice;
}

describe("a task notification", () => {
    it("is read into what its card shows first, its usage and its details as said", () => {
        expect(onlyNotice(FINISHED)).toEqual({
            raw: FINISHED,
            summary: 'Agent "Example documentation check" finished',
            status: "completed",
            taskId: "demo-worker-42",
            usage: [{ said: "1,200 tokens" }, { said: "4 tool uses" }, { said: "9s" }],
            details: [
                { label: "Task", text: "demo-worker-42", code: true },
                { label: "Tool call", text: "toolu_demo_042", code: true },
                {
                    label: "Output file",
                    text: "/tmp/swarmed-demo/tasks/demo-worker-42.output",
                    code: true,
                },
                {
                    label: "Note",
                    text: "A resumed demo task can report completion again under the same task ID.",
                    code: false,
                },
                // A report delivered elsewhere is said to be, and nothing more is made of it.
                {
                    label: "Result",
                    text: "The example report was delivered in a separate message. This notification contains status metadata only.",
                    code: false,
                },
            ],
        });
    });

    it("says its status in the Background list's words, or as said when not known", () => {
        expect(noticeState("completed")).toBe("completed");
        expect(noticeState("Failed")).toBe("failed");
        expect(noticeState("killed")).toBe("stopped");
        expect(noticeState("paused")).toBeNull();
        expect(noticeState("running")).toBeNull();
        expect(noticeState("constructor")).toBeNull();
        expect(noticeState(null)).toBeNull();
    });

    it("is a card with the fields it has, none of them required but one to show first", () => {
        const bare = onlyNotice(block("<status>failed</status>"));
        expect(bare).toMatchObject({ summary: null, status: "failed", taskId: null });
        expect(bare.usage).toEqual([]);
        expect(bare.details).toEqual([]);
        expect(onlyNotice(block("<task-id>demo-7</task-id>")).taskId).toBe("demo-7");
        // With nothing it could show first, it stays the text it was.
        const nothingFirst = block("<result>done</result>");
        expect(noticesApart(nothingFirst)).toEqual([{ kind: "text", text: nothingFirst }]);
        expect(noticesApart(block())).toEqual([{ kind: "text", text: block() }]);
    });

    it("keeps a tag not known here, by its own name, and shows it as said", () => {
        const notice = onlyNotice(
            block("<status>completed</status>", "<worktree>demo-tree</worktree>"),
        );
        expect(notice.details).toEqual([{ label: "worktree", text: "demo-tree", code: false }]);
        // A tag named after what every object has is a tag like any other.
        const odd = onlyNotice(
            block(
                "<status>completed</status>",
                "<constructor>x</constructor>",
                "<usage><toString>3</toString></usage>",
            ),
        );
        expect(odd.details).toEqual([
            { label: "constructor", text: "x", code: false },
            { label: "toString", text: "3", code: false },
        ]);
        expect(odd.usage).toEqual([]);
    });

    it("reads usage written in lines, and keeps what it cannot count as said", () => {
        const lines = onlyNotice(
            block(
                "<status>completed</status>",
                "<usage>total_tokens: 31000",
                "tool_uses: 1",
                "duration_ms: 125000",
                "cache: warm</usage>",
            ),
        );
        expect(lines.usage).toEqual([
            { said: "31,000 tokens" },
            { said: "1 tool use" },
            { said: "2m 05s" },
        ]);
        expect(lines.details).toEqual([{ label: "cache", text: "warm", code: false }]);
        const words = onlyNotice(block("<status>completed</status>", "<usage>a lot</usage>"));
        expect(words.details).toEqual([{ label: "Usage", text: "a lot", code: false }]);
        const notCounted = onlyNotice(
            block("<status>completed</status>", "<usage><tool_uses>four</tool_uses></usage>"),
        );
        expect(notCounted.details).toEqual([{ label: "tool_uses", text: "four", code: false }]);
    });

    it("stays the text it was when it cannot be read whole", () => {
        const unclosed = "<task-notification>\n<status>completed</status>\n";
        const openField = block("<status>completed", "<summary>x</summary>");
        const strayText = block("<status>completed</status>", "and some words");
        const otherClose = block("<status>completed</state>");
        for (const text of [unclosed, openField, strayText, otherClose]) {
            expect(noticesApart(text)).toEqual([{ kind: "text", text }]);
        }
    });

    it("is drawn apart from the words around it, without the line breaks that set it apart", () => {
        const text = `Look at this:\n${FINISHED}\nWhat does it mean?`;
        expect(noticesApart(text)).toEqual([
            { kind: "text", text: "Look at this:" },
            { kind: "notice", notice: onlyNotice(FINISHED) },
            { kind: "text", text: "What does it mean?" },
        ]);
        // One that cannot be read beside one that can: the first stays text.
        const broken = block("words");
        expect(noticesApart(`${broken}\n${FINISHED}`)).toEqual([
            { kind: "text", text: broken },
            { kind: "notice", notice: onlyNotice(FINISHED) },
        ]);
        // One never closed costs the one after it nothing.
        const unclosed = "<task-notification>\n<status>completed";
        expect(noticesApart(`${unclosed}\n${FINISHED}`)).toEqual([
            { kind: "text", text: unclosed },
            { kind: "notice", notice: onlyNotice(FINISHED) },
        ]);
    });

    it("is drawn each time its task is reported, the same id or not", () => {
        const again = block("<task-id>demo-worker-42</task-id>", "<status>failed</status>");
        // The blank line between them is only what sets them apart, as their cards are.
        const pieces = noticesApart(`${FINISHED}\n\n${again}\nand again`);
        expect(pieces.map((piece) => piece.kind)).toEqual(["notice", "notice", "text"]);
        const ids = pieces.flatMap((piece) =>
            piece.kind === "notice" ? [piece.notice.taskId] : [],
        );
        expect(ids).toEqual(["demo-worker-42", "demo-worker-42"]);
    });
});

describe("a sent message with a task notification", () => {
    it("draws it as a card where it was typed, with the words around it", () => {
        expect(messageParts(`Done?\n${FINISHED}\nthanks`)).toEqual([
            { kind: "text", text: "Done?" },
            { kind: "notice", notice: onlyNotice(FINISHED), pasted: null },
            { kind: "text", text: "thanks" },
        ]);
    });

    it("draws it as a card that says which paste it was in", () => {
        const sent = `This came in:\n<pasted_text_7>\n${FINISHED}\n</pasted_text_7>\nWhy?`;
        expect(messageParts(sent)).toEqual([
            { kind: "text", text: "This came in:\n" },
            { kind: "notice", notice: onlyNotice(FINISHED), pasted: 7 },
            { kind: "text", text: "\nWhy?" },
        ]);
    });

    it("keeps what else was pasted with it a paste", () => {
        const trailer = "Full output is in the file above.";
        const sent = `<pasted_text_2>\n${FINISHED}\n${trailer}\n</pasted_text_2>`;
        expect(messageParts(sent)).toEqual([
            { kind: "notice", notice: onlyNotice(FINISHED), pasted: 2 },
            { kind: "paste", number: 2, text: trailer, lines: 1 },
        ]);
        // A paste with none in it, or one that cannot be read whole, is a paste as before.
        const broken = block("words");
        expect(messageParts(`<pasted_text_3>\n${broken}\n</pasted_text_3>`)).toEqual([
            { kind: "paste", number: 3, text: broken, lines: 3 },
        ]);
    });

    it("leaves a quote of one a quote", () => {
        const sent = `<quoted_reply_1>\n${FINISHED}\n</quoted_reply_1>\nThis one?`;
        expect(messageParts(sent)).toEqual([
            { kind: "quote", number: 1, text: FINISHED },
            { kind: "text", text: "This one?" },
        ]);
    });
});
