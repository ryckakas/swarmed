import { describe, expect, it } from "vitest";
import {
    allAnswered,
    allSkipped,
    answersOf,
    askedSaid,
    begun,
    cardTakesKey,
    choose,
    commandAnswersOf,
    enterSends,
    isSkipped,
    keyed,
    keyHints,
    moveRow,
    QUESTION_TOOL,
    questionsOf,
    SKIP_KEY,
    SKIPPED_ONE,
    sendsAtOnce,
    settledOthers,
    skip,
    stepState,
    typeOwn,
    unanswered,
} from "./questions";

const option = (label: string) => ({ label, description: `About ${label}` });
const input = {
    questions: [
        { question: "Which format?", header: "Format", options: [option("Short"), option("Long")] },
        {
            question: "Which parts?",
            header: "Parts",
            multiSelect: true,
            options: [option("Intro"), option("Body"), option("End")],
        },
    ],
};

function asked() {
    const questions = questionsOf(QUESTION_TOOL, input);
    if (!questions) {
        throw new Error("the sample questions are well formed");
    }
    return questions;
}

describe("questionsOf", () => {
    it("reads the question tool's input, and nothing it cannot show whole", () => {
        const questions = asked();
        expect(questions.map((one) => [one.header, one.multi, one.options.length])).toEqual([
            ["Format", false, 2],
            ["Parts", true, 3],
        ]);
        expect(questionsOf("Bash", input)).toBeNull();
        expect(questionsOf(QUESTION_TOOL, { questions: [] })).toBeNull();
        expect(questionsOf(QUESTION_TOOL, null)).toBeNull();
        const broken = { questions: [...input.questions, { question: "No options?" }] };
        expect(questionsOf(QUESTION_TOOL, broken)).toBeNull();
    });
});

describe("choosing", () => {
    it("takes one answer and moves on, and switches several on and off", () => {
        const questions = asked();
        let asking = choose(questions, unanswered(questions), 1);
        expect(asking.at).toBe(1);
        asking = choose(questions, asking, 2);
        asking = choose(questions, asking, 0);
        asking = choose(questions, asking, 2);
        asking = choose(questions, asking, 1);
        expect(asking.at).toBe(1);
        expect(answersOf(questions, asking)).toEqual({
            "Which format?": "Long",
            "Which parts?": "Intro, Body",
        });
        expect(allAnswered(questions, asking)).toBe(true);
        // A place that is no option changes nothing.
        expect(choose(questions, asking, 7)).toBe(asking);
    });

    it("lets words of the user's own stand in for an option, or beside several", () => {
        const questions = asked();
        let asking = choose(questions, unanswered(questions), 0);
        asking = typeOwn(questions, { ...asking, at: 0 }, " Medium ");
        asking = typeOwn(questions, choose(questions, { ...asking, at: 1 }, 1), "and a summary");
        expect(answersOf(questions, asking)).toEqual({
            "Which format?": "Medium",
            "Which parts?": "Body, and a summary",
        });
        // Choosing an option again drops the words, where one answer is wanted.
        asking = choose(questions, { ...asking, at: 0 }, 0);
        expect(answersOf(questions, asking)["Which format?"]).toBe("Short");
    });
});

describe("keys", () => {
    const questions = asked();
    const press = (asking: ReturnType<typeof unanswered>, ...keys: string[]) =>
        keys.reduce((now, key) => {
            const done = keyed(questions, now, key);
            return done.kind === "state" ? done.asking : now;
        }, asking);

    it("chooses by number, moves with the arrows and goes round", () => {
        const first = press(unanswered(questions), "2");
        expect([first.at, answersOf(questions, first)["Which format?"]]).toEqual([1, "Long"]);
        const rows = press(unanswered(questions), "ArrowUp");
        expect(rows.row).toBe(2);
        expect(press(rows, "ArrowDown").row).toBe(0);
        expect(press(unanswered(questions), "ArrowRight", "ArrowRight", "ArrowLeft").at).toBe(0);
        expect(keyed(questions, unanswered(questions), "x")).toEqual({ kind: "none" });
    });

    it("has Enter choose one, be done with several, and open the user's own answer", () => {
        const one = press(unanswered(questions), "ArrowDown", "Enter");
        expect(answersOf(questions, one)["Which format?"]).toBe("Long");
        // On the second question now: the space bar switches, Enter is done.
        const several = press(one, " ", "ArrowDown", " ");
        expect(answersOf(questions, several)["Which parts?"]).toBe("Intro, Body");
        expect(keyed(questions, several, "Enter")).toEqual({ kind: "send" });
        const own = press(unanswered(questions), "ArrowUp");
        expect(keyed(questions, own, "Enter")).toEqual({ kind: "type" });
        expect(keyed(questions, own, " ")).toEqual({ kind: "type" });
    });
});

describe("sendsAtOnce", () => {
    it("is for one question with one answer, once it is chosen", () => {
        const [one] = asked();
        const single = one ? [one] : [];
        expect(sendsAtOnce(single, unanswered(single))).toBe(false);
        expect(sendsAtOnce(single, choose(single, unanswered(single), 0))).toBe(true);
        const both = asked();
        expect(sendsAtOnce(both, choose(both, unanswered(both), 0))).toBe(false);
    });
});

describe("skipping one question", () => {
    it("settles it, and choosing or typing an answer un-skips it", () => {
        const questions = asked();
        const skipped = skip(questions, unanswered(questions));
        expect(isSkipped(skipped, 0)).toBe(true);
        // The next open question comes up, as after an answer.
        expect(skipped.at).toBe(1);
        const back = { ...skipped, at: 0 };
        expect(isSkipped(choose(questions, back, 1), 0)).toBe(false);
        expect(isSkipped(typeOwn(questions, back, "Medium"), 0)).toBe(false);
        expect(isSkipped(typeOwn(questions, back, ""), 0)).toBe(true);
    });

    it("counts as settled when the answers can be sent", () => {
        const questions = asked();
        const first = skip(questions, unanswered(questions));
        expect(allAnswered(questions, first)).toBe(false);
        const both = choose(questions, first, 0);
        expect(allAnswered(questions, both)).toBe(true);
    });

    it("is sent to an agent in words it cannot take for a choice, and left out for a command", () => {
        const questions = asked();
        const answered = choose(questions, skip(questions, unanswered(questions)), 1);
        expect(answersOf(questions, answered)).toEqual({
            "Which format?": SKIPPED_ONE,
            "Which parts?": "Body",
        });
        expect(commandAnswersOf(questions, answered)).toEqual({ "Which parts?": "Body" });
    });

    it("is the same as skipping them all once every question is skipped", () => {
        const questions = asked();
        const once = skip(questions, unanswered(questions));
        expect(allSkipped(once)).toBe(false);
        expect(allSkipped(skip(questions, once))).toBe(true);
    });

    it("has a key that skips the question on screen only", () => {
        const questions = asked();
        const second = { ...unanswered(questions), at: 1 };
        const keyedOnce = keyed(questions, second, SKIP_KEY);
        if (keyedOnce.kind !== "state") {
            throw new Error("the key skips");
        }
        expect([isSkipped(keyedOnce.asking, 0), isSkipped(keyedOnce.asking, 1)]).toEqual([
            false,
            true,
        ]);
        // As the hint writes it, and as Caps Lock sends it.
        expect(keyed(questions, second, SKIP_KEY.toUpperCase())).toEqual(keyedOnce);
    });

    it("of the only question, sends at once, as skipping it all", () => {
        const one = questionsOf(QUESTION_TOOL, { questions: [input.questions[0]] }) ?? [];
        const skipped = skip(one, unanswered(one));
        expect(sendsAtOnce(one, skipped)).toBe(true);
        expect(allSkipped(skipped)).toBe(true);
    });
});

describe("the card's parts", () => {
    it("tells each step's state and the settled questions apart from the one on screen", () => {
        const questions = asked();
        const first = choose(questions, unanswered(questions), 1);
        expect(stepState(questions, first, 0)).toBe("answered");
        expect(stepState(questions, first, 1)).toBe("open");
        expect(settledOthers(questions, first)).toEqual([
            { at: 0, name: "Format", answer: "Long" },
        ]);
        // The one on screen is not listed above itself, answered or not.
        const back = { ...first, at: 0 };
        expect(settledOthers(questions, back)).toEqual([]);
        const skipped = skip(questions, unanswered(questions));
        expect(stepState(questions, skipped, 0)).toBe("skipped");
        expect(settledOthers(questions, skipped)).toEqual([
            { at: 0, name: "Format", answer: null },
        ]);
    });

    it("names a question without a header by its place", () => {
        const [one] = asked();
        const nameless = one ? [{ ...one, header: "" }, one] : [];
        const answered = choose(nameless, unanswered(nameless), 0);
        expect(settledOthers(nameless, answered)[0]?.name).toBe("Question 1");
    });

    it("says how many questions come from whom", () => {
        expect(askedSaid(2, "spawn")).toBe("2 questions from the spawn");
        expect(askedSaid(1, "session")).toBe("A question from the session");
    });

    it("shows Enter on the send button only when Enter sends", () => {
        const questions = asked();
        const none = unanswered(questions);
        expect(enterSends(questions, none, false)).toBe(false);
        const both = choose(questions, choose(questions, none, 0), 1);
        expect(enterSends(questions, both, false)).toBe(true);
        // On the user's own answer, Enter sends only while it is typed in.
        const own = { ...both, row: 3 };
        expect(enterSends(questions, own, false)).toBe(false);
        expect(enterSends(questions, own, true)).toBe(true);
        expect(enterSends(questions, none, true)).toBe(false);
    });

    it("hints the keys of one answer, of several, and of changing the question", () => {
        const questions = asked();
        const [one] = questions;
        const single = one ? [one] : [];
        expect(keyHints(single, unanswered(single))).toEqual([
            { keys: [], does: "A number or Enter chooses and sends" },
            { keys: ["S"], does: "skips" },
        ]);
        expect(keyHints(questions, unanswered(questions))[0]).toEqual({
            keys: [],
            does: "A number or Enter chooses",
        });
        const onSeveral = { ...unanswered(questions), at: 1 };
        expect(keyHints(questions, onSeveral)).toEqual([
            { keys: [], does: "Space chooses, Enter is done" },
            { keys: ["S"], does: "skips this one" },
            { keys: ["← →"], does: "change question" },
        ]);
    });
});

describe("cardTakesKey", () => {
    it("leaves Enter and the space bar on a button to that button", () => {
        expect(cardTakesKey("Enter", true)).toBe(false);
        expect(cardTakesKey(" ", true)).toBe(false);
    });

    it("takes every other key, on a button or on the card itself", () => {
        expect(cardTakesKey("2", true)).toBe(true);
        expect(cardTakesKey("ArrowDown", true)).toBe(true);
        expect(cardTakesKey("s", true)).toBe(true);
        expect(cardTakesKey("Enter", false)).toBe(true);
        expect(cardTakesKey(" ", false)).toBe(true);
    });
});

describe("begun", () => {
    const asked = [
        { question: "Which?", header: "", options: [{ label: "A", description: "" }], multi: true },
    ];
    const fresh = unanswered(asked);

    it("is so once something is chosen, typed or skipped", () => {
        expect(begun(choose(asked, fresh, 0))).toBe(true);
        expect(begun(typeOwn(asked, fresh, "mine"))).toBe(true);
        expect(begun(skip(asked, fresh))).toBe(true);
    });

    it("is not so by moving about, nor once what was given is taken back", () => {
        expect(begun(fresh)).toBe(false);
        expect(begun(moveRow(asked, fresh, 1))).toBe(false);
        expect(begun(typeOwn(asked, typeOwn(asked, fresh, "mine"), " "))).toBe(false);
        expect(begun(choose(asked, choose(asked, fresh, 0), 0))).toBe(false);
    });
});
