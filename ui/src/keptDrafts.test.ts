import { describe, expect, it } from "vitest";
import {
    ASKED_WITHIN,
    canAskAfter,
    commentsText,
    hasRoom,
    type KeptMessage,
    type KeptNew,
    type KeptPlace,
    LIMITS,
    type Mark,
    messageText,
    newText,
    placeName,
    placeNamed,
    readComments,
    readMessage,
    readNew,
} from "./keptDrafts";
import type { ReviewComment } from "./review";

/** The recorded messages of the bridge that hold kept texts, which later pages have to read too. */
const recorded = Object.values(
    import.meta.glob<string>("../../crates/protocol/recorded/1/bridge/*draft*.json", {
        query: "?raw",
        import: "default",
        eager: true,
    }),
).flatMap((text) => {
    const says = JSON.parse(text) as { drafts?: Recorded[] } & Partial<Recorded>;
    return says.drafts ?? (says.place === undefined ? [] : [says as Recorded]);
});

interface Recorded {
    place: string;
    text?: string;
}

const PRESS: Mark = { command: "session_send", key: "5a".repeat(16), run: "9900", at: 1_000_000 };
const MESSAGE: KeptMessage = { text: "half", files: [], photos: 0, sent: [], leaving: [] };
const WORDS: KeptNew = {
    text: "Plant a hedge",
    files: [],
    photos: 0,
    issue: null,
    pull: null,
    start: null,
};
const COMMENT: ReviewComment = {
    path: "src/a b.ts",
    line: 3,
    side: "new",
    code: "\tlet x = 1;",
    text: "Why?",
};

describe("the recorded texts", () => {
    it("are read by this page, and are what it writes, to the letter", () => {
        const texts = recorded.filter((one) => one.text !== undefined);
        expect(texts.length).toBeGreaterThanOrEqual(3);
        for (const { place, text = "" } of texts) {
            const kind = placeNamed(place)?.kind;
            expect(kind).toMatch(/^(message|new-task)$/);
            const [message, words] = [readMessage(text), readNew(text)];
            const again =
                kind === "message" ? message && messageText(message) : words && newText(words);
            expect(again).toBe(text);
        }
    });

    it("have names this page gives", () => {
        expect(recorded.length).toBeGreaterThanOrEqual(4);
        for (const { place } of recorded) {
            const named = placeNamed(place);
            expect(named && placeName(named)).toBe(place);
        }
    });
});

describe("the name of a place", () => {
    it.each<[KeptPlace, string]>([
        [{ kind: "message", sessionId: 12 }, "1/message/12"],
        [{ kind: "new-task", project: "Garden shed" }, "1/new-task/Garden shed"],
        [{ kind: "new-task", project: "a/b\nc" }, "1/new-task/a/b\nc"],
        [{ kind: "new-session", taskId: 4 }, "1/new-session/4"],
        [{ kind: "comments", taskId: 4 }, "1/comments/4"],
    ])("of %o is %s, and says that again", (place, name) => {
        expect(placeName(place)).toBe(name);
        expect(placeNamed(name)).toEqual(place);
    });

    it.each([
        "2/message/12",
        "1/title/12",
        "1/message/",
        "1/message/0",
        "1/message/-1",
        "1/message/1.5",
        "1/message/012",
        "1/message/12 ",
        "1/message/99999999999999999999",
        "1/new-task/",
        "message/12",
        "",
    ])("is not %j, which is left alone", (name) => {
        expect(placeNamed(name)).toBeNull();
    });
});

describe("a message as it is kept", () => {
    const back = (message: KeptMessage) => readMessage(messageText(message) ?? "");

    it("comes back as it was, with all that was on its way", () => {
        const whole: KeptMessage = {
            text: "one\n\ntwo 🌹",
            files: ["/a b"],
            photos: 2,
            sent: [
                {
                    text: "one",
                    files: ["/c"],
                    press: PRESS,
                    before: 0,
                    shown: true,
                    inBox: false,
                },
                { text: "two 🌹", files: [], press: null, before: null, shown: false, inBox: true },
            ],
            leaving: [{ id: 7, text: "two 🌹" }],
        };
        expect(back(whole)).toEqual(whole);
        expect(back(MESSAGE)).toEqual(MESSAGE);
    });

    it("says no more than there is, and the words of one that is all of the box once", () => {
        expect(messageText(MESSAGE)).toBe('{"text":"half"}');
        const sent = { text: "half", files: [], press: PRESS, before: 0, shown: true, inBox: true };
        const text = messageText({ ...MESSAGE, sent: [sent] }) ?? "";
        expect(text.match(/half/g)).toHaveLength(1);
        expect(readMessage(text)?.sent).toEqual([sent]);
    });

    it("is nothing for an empty box, nor for its pictures alone, but for one that was sent", () => {
        expect(messageText({ ...MESSAGE, text: " \n" })).toBeNull();
        expect(messageText({ ...MESSAGE, text: "", photos: 3 })).toBeNull();
        expect(messageText({ ...MESSAGE, text: "", files: ["/a"] })).not.toBeNull();
        const sent = {
            text: "hi",
            files: [],
            press: PRESS,
            before: 0,
            shown: true,
            inBox: false,
        };
        expect(messageText({ ...MESSAGE, text: "", sent: [sent] })).not.toBeNull();
    });
});

describe("New's words as they are kept", () => {
    it("come back as they were, with what they were written for and a start", () => {
        const whole: KeptNew = {
            ...WORDS,
            photos: 1,
            issue: {
                number: 7,
                tracker_issue: { tracker: "linear", key: "A-7" },
                title: "t",
                prompt: "p",
            },
            pull: { number: 8, title: "t", head: "fix", fork: true, prompt: "p" },
            start: {
                press: { ...PRESS, command: "task_start" },
                name: "plant-hedge",
                before: [1, 2],
                words: { text: "Plant", files: ["/a"] },
            },
        };
        expect(readNew(newText(whole) ?? "")).toEqual(whole);
        const same = {
            press: PRESS,
            name: null,
            before: [],
            words: { text: WORDS.text, files: [] },
        };
        expect(readNew(newText({ ...WORDS, start: same }) ?? "")?.start).toEqual(same);
    });

    it("are nothing where none are left", () => {
        expect(newText({ ...WORDS, text: "" })).toBeNull();
    });
});

describe("comments as they are kept", () => {
    it("come back as they were, those on their way with their press", () => {
        const maybe = { ...COMMENT, line: 9, maybeSent: true };
        const whole = {
            comments: [COMMENT, maybe],
            sent: [{ press: PRESS, comments: [{ ...COMMENT, side: "old" as const }] }],
        };
        expect(readComments(commentsText(whole) ?? "")).toEqual(whole);
        expect(commentsText({ comments: [], sent: [] })).toBeNull();
    });

    it("are without the line of a file that git ignores, which may be a secret", () => {
        const secret = { ...COMMENT, code: "TOKEN=hunter2", unquoted: true };
        const text =
            commentsText({ comments: [secret], sent: [{ press: PRESS, comments: [secret] }] }) ??
            "";
        expect(text).not.toContain("hunter2");
        expect(readComments(text)?.comments).toEqual([{ ...secret, code: "" }]);
    });
});

describe("a text that this page cannot read", () => {
    const sent = { files: [], press: PRESS, before: 0, shown: true, inBox: true };

    it.each<[string, unknown]>([
        ["no JSON", undefined],
        ["a list", []],
        ["nothing", null],
        ["without words", { files: [] }],
        ["with words of another kind", { text: 3 }],
        ["with a file that is none", { text: "a", files: [3] }],
        ["with less than no photos", { text: "a", photos: -1 }],
        ["with a press that lacks its key", { text: "a", sent: [{ ...sent, press: { run: "" } }] }],
        [
            "with a press without its time",
            { text: "a", sent: [{ ...sent, press: { ...PRESS, at: "" } }] },
        ],
        [
            "with one sent that is not back and has no words",
            { text: "a", sent: [{ ...sent, inBox: false }] },
        ],
        ["with one leaving that has no id", { text: "a", leaving: [{ text: "a" }] }],
    ])("is one that is %s: it is said to be none, and nothing is thrown", (_, value) => {
        expect(
            readMessage(value === undefined ? '{"text":"half' : JSON.stringify(value)),
        ).toBeNull();
    });

    it("is one of New's or of comments with a part that is not as it should be", () => {
        const start = { press: { ...PRESS, key: null } };
        expect(readNew(JSON.stringify({ text: "a", start }))).toBeNull();
        expect(readNew(JSON.stringify({ text: "a", issue: { number: "7" } }))).toBeNull();
        expect(readNew(JSON.stringify({ text: "a", pull: { number: 7 } }))).toBeNull();
        expect(readComments(JSON.stringify({ comments: [{ ...COMMENT, side: "up" }] }))).toBeNull();
        expect(readComments(JSON.stringify({ comments: [{ ...COMMENT, code: null }] }))).toBeNull();
        expect(readComments(JSON.stringify({ sent: [{ comments: [COMMENT] }] }))).toBeNull();
    });

    it("is not one with a field that a newer page added", () => {
        const more = { mood: "sunny", sent: [{ ...sent, mood: 1 }] };
        expect(readMessage(JSON.stringify({ text: "a", ...more }))).toMatchObject({
            text: "a",
            sent: [{ text: "a" }],
        });
        expect(readNew(JSON.stringify({ text: "a", mood: 1 }))).toMatchObject({ text: "a" });
        const comments = [{ ...COMMENT, mood: 1 }];
        expect(readComments(JSON.stringify({ comments, mood: 1 }))?.comments).toEqual([COMMENT]);
    });
});

describe("the room that the app has", () => {
    const FULL = "x".repeat(LIMITS.text);
    const some = (count: number, text = "a") =>
        new Map(Array.from({ length: count }, (_, at) => [`1/message/${at + 1}`, text]));

    it("ends at the length of a name and of a text, in UTF-16 units", () => {
        const none = new Map<string, string>();
        expect(hasRoom(none, "n".repeat(LIMITS.place), "a")).toBe(true);
        expect(hasRoom(none, "n".repeat(LIMITS.place + 1), "a")).toBe(false);
        expect(hasRoom(none, "n", FULL)).toBe(true);
        expect(hasRoom(none, "n", `${FULL}x`)).toBe(false);
        expect(hasRoom(none, "n", "🌹".repeat(LIMITS.text / 2 + 1))).toBe(false);
    });

    it("ends at the number of places, but for one that is there already", () => {
        const kept = some(LIMITS.places);
        expect(hasRoom(kept, "1/message/1", "b")).toBe(true);
        expect(hasRoom(kept, "1/new-task/shop", "b")).toBe(false);
        // What this page cannot read takes room all the same.
        kept.delete("1/message/1");
        kept.set("7/song/1", "la");
        expect(hasRoom(kept, "1/new-task/shop", "b")).toBe(false);
    });

    it("ends at the length of all of them together, the old text of a place not counted", () => {
        const kept = some(LIMITS.all / LIMITS.text, FULL);
        expect(hasRoom(kept, "1/message/1", FULL)).toBe(true);
        expect(hasRoom(kept, "1/message/9", "a")).toBe(false);
    });
});

describe("a press of a page before", () => {
    it("is asked after for 20 hours, by a clock that did not go back", () => {
        const { at } = PRESS;
        expect(canAskAfter(PRESS, at)).toBe(true);
        expect(canAskAfter(PRESS, at + ASKED_WITHIN)).toBe(true);
        expect(canAskAfter(PRESS, at + ASKED_WITHIN + 1)).toBe(false);
        expect(canAskAfter(PRESS, at - 1)).toBe(false);
        expect(canAskAfter(null, at)).toBe(false);
        // Well before the host forgets it.
        expect(ASKED_WITHIN).toBeLessThan(24 * 60 * 60 * 1000);
    });
});
