import { describe, expect, it } from "vitest";
import numbers from "../../../crates/protocol/src/numbers.rs?raw";
import { lookText } from "../look";
import {
    type AppSays,
    cut,
    type PageSays,
    PIECE,
    readApp,
    SPOKEN,
    written,
} from "./bridgeMessages";
import { takeLines } from "./http";

/** The recorded examples, as text, by their file's name without its ending. */
const recorded = new Map(
    Object.entries(
        import.meta.glob<string>("../../../crates/protocol/recorded/1/bridge/*.json", {
            query: "?raw",
            import: "default",
            eager: true,
        }),
    ).map(([path, text]) => [path.replace(/^.*\/(.*)\.json$/, "$1"), text]),
);

const JSON_HEADERS = { "Cache-Control": "no-store", "Content-Type": "application/json" };

const NAMED = {
    "swarmed-press": "7788".repeat(8),
    "swarmed-run": "9900".repeat(4),
};

const MESSAGE = {
    id: 12,
    text: "Please water the roses 🌹",
    files: [],
    sessions: [],
    github: [],
    elements: [],
};

/** A look as a page writes it (`lookText`). */
const LOOK = lookText({
    theme: "dark",
    palette: "plum",
    style: "plain",
    layout: "senior",
    text_scale: 120,
    custom_layout: null,
    stylesheet: ".phone { letter-spacing: 0.01em; }\n",
});
const KEPT = { text: LOOK, background: "#1a1420" };

/** Two texts as a page writes them (`keptDrafts.ts`), whose own test reads them. */
const MESSAGE_KEPT = JSON.stringify({ text: "Please water the roses 🌹 and", photos: 2 });
const NEW_KEPT = JSON.stringify({
    text: "Plant a hedge\nbehind the shed",
    issue: {
        number: 7,
        tracker_issue: null,
        title: "A hedge for the shed",
        prompt: "Plant a hedge",
    },
});

const BY_PAGE: Record<string, PageSays> = {
    "page-hello": { type: "hello", speaks: SPOKEN },
    "page-ask": {
        type: "ask",
        id: 1,
        method: "POST",
        path: "/api/call/session_events",
        headers: { "content-type": "application/json" },
        pieces: 1,
    },
    "page-ask-press": {
        type: "ask",
        id: 2,
        method: "POST",
        path: "/api/call/session_send",
        headers: { "content-type": "application/json", ...NAMED },
        pieces: 1,
    },
    "page-ask-events": {
        type: "ask",
        id: 3,
        method: "GET",
        path: "/api/events",
        headers: {},
        pieces: 0,
    },
    "page-ask-after-a-press": {
        type: "ask",
        id: 4,
        method: "POST",
        path: "/api/press",
        headers: NAMED,
        pieces: 0,
    },
    "page-piece": { type: "piece", id: 2, text: JSON.stringify(MESSAGE), last: true },
    "page-took": { type: "took", id: 1, pieces: 1 },
    "page-stop": { type: "stop", id: 3 },
    "page-layers": { type: "layers", open: 2 },
    "page-newer": { type: "newer", text: "Agents' views and MCP apps\nPhotos in a message" },
    "page-look": { type: "look", ...KEPT },
    "page-own-screen": { type: "own-screen" },
    "page-choosing": { type: "choosing" },
    "page-try": { type: "try" },
    "page-drafts": { type: "drafts" },
    "page-draft": { type: "draft", place: "1/message/12", text: MESSAGE_KEPT },
    "page-draft-gone": { type: "draft", place: "1/message/12" },
    "page-waiting": { type: "waiting", sessions: [12, 15] },
    "page-waiting-none": { type: "waiting", sessions: [] },
    "page-shares": { type: "shares" },
    "page-share-take": { type: "share-take", share: 3 },
    "page-share-placed": { type: "share-placed", share: 3 },
    "page-share-dropped": { type: "share-dropped", share: 3 },
    "page-share-later": { type: "share-later", share: 3 },
};

const HISTORY = { events: [{ type: "text", text: "All 27 tests pass. 🌹" }], upto: 3481 };
const NOT_DONE = {
    error: "This was given up before it arrived, so it was not done.",
    press: "void",
};
const ANSWER_GONE = {
    error: "This was done before, and its answer is no longer kept.",
    press: "answer_gone",
};
const PING = { ping: 1_798_279_215_000 };
const SESSION = {
    session: {
        session_id: 12,
        event_id: 3481,
        status: null,
        unread: null,
        background: null,
        active_at: 1_798_279_200,
        status_since: null,
        event: { type: "text", text: "All 27 tests pass." },
    },
};

const WATERED = { type: "text", text: "The roses are watered. 🌹" };
/** A line of the events, which comes in two pieces. */
const LATER = `${JSON.stringify({ session: { ...SESSION.session, event_id: 3482, event: WATERED } })}\n`;

/** The last piece of the answer to ask `id`. */
function answered(id: number, body: unknown): AppSays {
    return { type: "piece", id, text: JSON.stringify(body), last: true };
}

const HELLO = {
    type: "hello",
    picked: 1,
    version: "0.1.0",
    ui: "5f1d7a84db00d2fce00b31a7fc73224f".repeat(2),
    offers: [],
    host: { name: "Studio", colour: "blue" },
    clock: null,
    look: null,
    drafts: [],
} satisfies AppSays;

/** Where the page loads an image from that another app shared. */
const IMAGE = "/share/k3v9x0q7w2m5t8b1n4c6d0f2g";

const BY_APP: Record<string, AppSays> = {
    "app-hello": HELLO,
    "app-hello-without-a-number": { ...HELLO, picked: null },
    "app-hello-with-a-look": { ...HELLO, offers: ["look"], look: KEPT },
    "app-hello-with-own-screen": { ...HELLO, offers: ["own-screen"] },
    "app-hello-with-all-offers": {
        ...HELLO,
        offers: ["look", "own-screen", "photos"],
        look: KEPT,
    },
    "app-hello-with-a-clock": {
        ...HELLO,
        offers: ["drafts", "look", "own-screen", "photos"],
        clock: 24,
    },
    "app-hello-with-drafts": {
        ...HELLO,
        offers: ["drafts", "look", "own-screen", "photos"],
        drafts: [
            { place: "1/message/12", text: MESSAGE_KEPT },
            { place: "1/new-task/Garden shed", text: NEW_KEPT },
        ],
    },
    "app-hello-with-views": {
        ...HELLO,
        offers: ["drafts", "look", "own-screen", "photos", "views"],
        clock: 24,
    },
    "app-hello-with-notices": {
        ...HELLO,
        offers: ["drafts", "look", "notices", "own-screen", "photos", "views"],
        clock: 24,
    },
    "app-hello-with-share": {
        ...HELLO,
        offers: ["drafts", "look", "notices", "own-screen", "photos", "share", "views"],
        clock: 24,
    },
    "app-share": { type: "share", share: 3, text: true, images: 2, again: false },
    "app-share-again": { type: "share", share: 3, text: false, images: 1, again: true },
    "app-share-content": {
        type: "share-content",
        share: 3,
        text: "Water the roses 🌹\nhttps://example.com/roses?a=1&b=2",
        images: [IMAGE, "/share/z9y8x7w6v5u4t3s2r1q0p9o8n"],
    },
    "app-share-content-without-text": {
        type: "share-content",
        share: 3,
        text: null,
        images: [IMAGE],
    },
    "app-share-gone": { type: "share-gone", share: 3 },
    "app-answer": { type: "answer", id: 1, status: 200, headers: JSON_HEADERS },
    "app-answer-refused": { type: "answer", id: 2, status: 409, headers: JSON_HEADERS },
    "app-piece": answered(1, HISTORY),
    "app-piece-not-done": answered(2, NOT_DONE),
    "app-piece-answer-gone": answered(2, ANSWER_GONE),
    "app-piece-events": {
        type: "piece",
        id: 3,
        text: `${JSON.stringify(PING)}\n${JSON.stringify(SESSION)}\n`,
        last: false,
    },
    "app-piece-events-begun": {
        type: "piece",
        id: 3,
        text: LATER.slice(0, LATER.indexOf("ses are")),
        last: false,
    },
    "app-piece-events-rest": {
        type: "piece",
        id: 3,
        text: LATER.slice(LATER.indexOf("ses are")),
        last: false,
    },
    "app-failed": { type: "failed", id: 2 },
    "app-standing-up": { type: "standing", up: true },
    "app-standing-down": { type: "standing", up: false, cause: null },
    "app-standing-offline": { type: "standing", up: false, cause: "offline" },
    "app-standing-silent": { type: "standing", up: false, cause: "silent" },
    "app-standing-no-relay": { type: "standing", up: false, cause: "no-relay" },
    "app-standing-app-too-old": { type: "standing", up: false, cause: "app-too-old" },
    "app-standing-stopped": { type: "standing", up: false, cause: "stopped" },
    "app-back": { type: "back" },
    "app-choose": { type: "choose", word: "k3v9x0q7w2m5t8b1" },
    "app-open": { type: "open", session: 12 },
    "app-view-failed": { type: "view-failed", view: "1122".repeat(8) },
    "app-ui": { type: "ui", fingerprint: "a4c09e6b17d2538ff1e06b94cd72385a".repeat(2) },
};

function example(name: string): string {
    return recorded.get(name) ?? "";
}

/** `said` as the app would write it. */
function read(said: unknown) {
    return readApp(JSON.stringify(said));
}

describe("the recorded examples of the bridge", () => {
    it("are each read here, and none may go while its number is spoken", () => {
        const known = [...Object.keys(BY_PAGE), ...Object.keys(BY_APP)];
        expect([...recorded.keys()].sort()).toEqual(known.sort());
    });

    it.each(Object.entries(BY_PAGE))("%s is what the page says", (name, says) => {
        expect(JSON.parse(written(says))).toEqual(JSON.parse(example(name)));
    });

    it.each(Object.entries(BY_APP))("%s is read as what the app says", (name, said) => {
        expect(readApp(example(name))).toEqual(said);
    });

    it.each(Object.entries(BY_APP))(
        "%s is read the same with fields nobody knows",
        (name, said) => {
            const newer = JSON.parse(example(name));
            const later = { later: "a word", "a list": [1, null, { deep: [true] }], nothing: null };
            const host = newer.host === undefined ? {} : { host: { ...newer.host, ...later } };
            expect(read({ ...newer, ...later, ...host })).toEqual(said);
        },
    );
});

describe("a line of the events in two pieces", () => {
    it("is read as one", () => {
        const texts = ["app-piece-events-begun", "app-piece-events-rest"].map((name) => {
            const piece = readApp(example(name));
            return piece?.type === "piece" ? piece.text : "";
        });
        const begun = takeLines("", texts[0] ?? "");
        expect(begun.lines).toEqual([]);
        const { lines, rest } = takeLines(begun.rest, texts[1] ?? "");
        expect(rest).toBe("");
        expect(lines.map((line) => JSON.parse(line).session.event)).toEqual([WATERED]);
    });
});

describe("SPOKEN", () => {
    it("is what the host speaks whose UI this is", () => {
        const listed = /pub const SPOKEN: &\[u32\] = &\[([\d, ]+)\];/.exec(numbers)?.[1] ?? "";
        expect(listed.split(",").map(Number)).toEqual(SPOKEN);
    });
});

describe("readApp", () => {
    it.each([
        ["a kind nobody knows", { type: "dance", id: 1 }],
        ["a name every object has", { type: "constructor", id: 1 }],
        ["no kind", { id: 1 }],
        ["a kind that is no word", { type: 7 }],
        ["a list", ["back"]],
        ["a word", "back"],
        ["nothing", null],
        ["an answer to no ask", { type: "answer", status: 200, headers: {} }],
        ["a piece for an ask that is none", { type: "piece", id: 0, text: "", last: true }],
        ["a failure of half an ask", { type: "failed", id: 1.5 }],
        ["a failure of an ask in words", { type: "failed", id: "1" }],
        ["the page's own word for what it cannot read", { type: "unread", id: 1 }],
        ["a standing that says neither", { type: "standing", up: "yes" }],
        ["a UI without its fingerprint", { type: "ui" }],
        ["a view that failed without its id", { type: "view-failed", view: 12 }],
        ["a notice of no session", { type: "open" }],
        ["a notice of a session that is none", { type: "open", session: 0 }],
        ["a notice of a session in words", { type: "open", session: "12" }],
        ["a share without its number", { type: "share", text: true, images: 0, again: false }],
        ["a share that says not what it is", { type: "share", share: 3, images: 1, again: false }],
        [
            "a share of half an image",
            { type: "share", share: 3, text: true, images: 0.5, again: false },
        ],
        [
            "a share of fewer images than none",
            { type: "share", share: 3, text: true, images: -1, again: false },
        ],
        ["what is in no share", { type: "share-content", share: 0, text: "a", images: [] }],
        ["no share that is gone", { type: "share-gone" }],
        ["a choice without its word", { type: "choose" }],
        ["a choice with an empty word", { type: "choose", word: "" }],
        ["a choice whose word is a number", { type: "choose", word: 12 }],
        ["a choice whose word has a capital letter", { type: "choose", word: "k3V9" }],
        ["a choice whose word adds an entry", { type: "choose", word: "k3v9,text/html" }],
        ["a choice whose word ends in a line feed", { type: "choose", word: "k3v9\n" }],
    ])("passes over %s", (_, said) => {
        expect(read(said)).toBeNull();
    });

    it.each([
        ["text that is none", { text: 7, images: [] }],
        ["no images", { text: "a" }],
        ["images in no list", { text: "a", images: IMAGE }],
        ["an image that is no address", { text: "a", images: [7] }],
        ["an image of the host's", { text: "a", images: [IMAGE, "/api/events"] }],
        ["an image from elsewhere", { text: "a", images: ["https://example.com/share/a"] }],
        ["an image a folder further up", { text: "a", images: ["/share/../api"] }],
        ["an image with a question", { text: "a", images: [`${IMAGE}?a=1`] }],
        ["an image with a line feed", { text: "a", images: [`${IMAGE}\n`] }],
    ])("reads a share with %s as gone, as the page waits for it", (_, said) => {
        expect(read({ type: "share-content", share: 3, ...said })).toEqual({
            type: "share-gone",
            share: 3,
        });
    });

    it.each([undefined, null, 7, new ArrayBuffer(2), "", "back", "{", '{"type":"back"'])(
        "passes over data that is no message: %s",
        (data) => {
            expect(readApp(data)).toBeNull();
        },
    );

    it.each([
        ["an answer without a status", { type: "answer", id: 5, headers: {} }],
        ["a status in words", { type: "answer", id: 5, status: "200", headers: {} }],
        ["an answer without headers", { type: "answer", id: 5, status: 200 }],
        ["headers in a list", { type: "answer", id: 5, status: 200, headers: [] }],
        ["a header that is no text", { type: "answer", id: 5, status: 200, headers: { a: 1 } }],
        ["a piece without text", { type: "piece", id: 5, last: true }],
        ["a piece that may be the last", { type: "piece", id: 5, text: "" }],
    ])("names the ask of %s, which would wait for good", (_, said) => {
        expect(read(said)).toEqual({ type: "unread", id: 5 });
    });

    it("knows a hello without a number that both speak", () => {
        expect(read({ type: "hello", version: "0.1.0" })).toMatchObject({ picked: null });
        expect(read({ type: "hello", picked: "1" })).toMatchObject({ picked: null });
    });

    it("takes a hello with a broken rest, as the app has answered", () => {
        const broken = { type: "hello", picked: 1, version: 1, ui: {}, offers: "all", host: "Mac" };
        const nothing = {
            version: "",
            ui: null,
            offers: [],
            host: null,
            clock: null,
            look: null,
            drafts: [],
        };
        expect(read(broken)).toEqual({ type: "hello", picked: 1, ...nothing });
        expect(read({ ...broken, offers: ["views", 3, null] })).toMatchObject({
            offers: ["views"],
        });
    });

    it.each([
        [12, 12],
        [24, 24],
        ["24", null],
        [23, null],
        [true, null],
        [null, null],
        [undefined, null],
    ])("takes %j for a clock of %j", (clock, hours) => {
        expect(read({ type: "hello", picked: 1, clock })).toMatchObject({ clock: hours });
    });

    it("takes a look by its text, with a background only where that is one", () => {
        const kept = (look: unknown) => {
            const said = read({ type: "hello", picked: 1, look });
            return said?.type === "hello" ? said.look : undefined;
        };
        expect(kept({ text: "{}" })).toEqual({ text: "{}", background: null });
        expect(kept({ text: "{}", background: 3 })).toEqual({ text: "{}", background: null });
        for (const broken of [null, "{}", [], { background: "#1a1420" }, { text: 3 }]) {
            expect(kept(broken)).toBeNull();
        }
    });

    it("shows a host in grey whose colour only a newer app has", () => {
        for (const colour of ["teal", "constructor", 3, undefined]) {
            expect(
                read({ type: "hello", picked: 1, host: { name: "Attic", colour } }),
            ).toMatchObject({ host: { name: "Attic", colour: "grey" } });
        }
    });

    it("takes a cause nobody knows for a host that does not answer, and only none for none", () => {
        const taken = (cause: unknown) => read({ type: "standing", up: false, cause });
        for (const cause of ["asleep", "constructor", "", 3]) {
            expect(taken(cause)).toEqual({ type: "standing", up: false, cause: "silent" });
        }
        for (const cause of [null, undefined]) {
            expect(taken(cause)).toEqual({ type: "standing", up: false, cause: null });
        }
    });
});

describe("cut", () => {
    it("makes no piece of nothing, and one of what fits", () => {
        expect(cut("")).toEqual([]);
        expect(cut("water", 5)).toEqual(["water"]);
    });

    it("fills each piece but the last", () => {
        expect(cut("water the roses", 6)).toEqual(["water ", "the ro", "ses"]);
    });

    it("never ends a piece inside a character", () => {
        expect(cut("a🌹b🌹", 2)).toEqual(["a", "🌹", "b", "🌹"]);
        expect(cut("🌹🌹🌹", 3)).toEqual(["🌹", "🌹", "🌹"]);
        const long = "🌹é中a".repeat(500);
        for (const most of [2, 3, 7, 64]) {
            const pieces = cut(long, most);
            expect(pieces.join("")).toBe(long);
            expect(pieces.every((piece) => piece.length <= most)).toBe(true);
            expect(pieces.filter((piece) => /\p{Surrogate}/u.test(piece))).toEqual([]);
        }
    });

    it("goes on past half a character that stands alone", () => {
        expect(cut("\ud83c\ud83c\udf39\udf39", 2)).toEqual(["\ud83c", "\ud83c\udf39", "\udf39"]);
    });

    it.each(['"', "\\", "\n", "\u0001", "\u007f", "\ud83c", "中", "🌹"])(
        "keeps a message of nothing but %j short enough for the app",
        (character) => {
            const body = JSON.stringify({ text: character.repeat(2 * PIECE) });
            for (const text of cut(body)) {
                const message = written({ type: "piece", id: 123_456, text, last: false });
                expect(message.length).toBeLessThanOrEqual(1_048_576);
            }
        },
    );
});
