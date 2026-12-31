// The page of the tests on a device, in the place of a host's own. A test calls the functions here
// and in the files beside this one.
"use strict";

/** What the app said, in order, but for the pieces of an answer. */
const told = [];

/** What waits for an answer, by its number: what has come of it, and whom to give all of it. */
const asked = new Map();

/** How many layers are open, as the page says it to the app. Back closes the top one. */
let layers = 0;

/** Whether the page was hidden at any time. */
let wasHidden = false;

/** Takes the word for the next field for photos. */
let takesWord = null;
addEventListener("visibilitychange", () => {
    wasHidden ||= document.hidden;
});

function say(message) {
    swarmedApp.postMessage(JSON.stringify(message));
}

function openLayers(open) {
    layers = open;
    say({ type: "layers", open });
}

function hear(message) {
    if (message.type === "piece") {
        takePiece(message);
        return;
    }
    told.push(message);
    if (message.type === "hello") {
        // Before the layers, by which the app takes a page to have said all that it knows.
        say({ type: "shares" });
        openLayers(0);
    } else if (message.type === "back") {
        openLayers(layers - 1);
    } else if (message.type === "choose") {
        takesWord(message.word);
    }
}

function takePiece({ id, text, last }) {
    say({ type: "took", id, pieces: 1 });
    const ask = asked.get(id);
    ask.pieces.push(text);
    if (last) {
        asked.delete(id);
        ask.done(ask.pieces);
    }
}

let asks = 0;

/** Asks the host for `command`, and gives the pieces of its answer. */
function ask(command) {
    asks += 1;
    const id = asks;
    return new Promise((done) => {
        asked.set(id, { pieces: [], done });
        const path = `/api/call/${command}`;
        say({ type: "ask", id, method: "POST", path, headers: {}, pieces: 0 });
    });
}

/** What the last answer was that a test had the page ask for, as far as it looks at it. */
let answer = null;

/** Asks for `command` and shows the answer, as the host's page shows a conversation. */
async function show(command) {
    const text = (await ask(command)).join("");
    add("p", { textContent: text });
    document.title = text;
    answer = text;
}

/** Asks for `command` and keeps how long its answer is, and the SHA-256 of it as UTF-8. */
async function measure(command) {
    const pieces = await ask(command);
    answer = await measured(new TextEncoder().encode(pieces.join("")));
}

/** How many `bytes` there are, and their SHA-256. */
async function measured(bytes) {
    const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
    const hex = Array.from(hash, (byte) => byte.toString(16).padStart(2, "0")).join("");
    return `${bytes.byteLength} ${hex}`;
}

if (typeof swarmedApp !== "undefined") {
    swarmedApp.onmessage = (event) => hear(JSON.parse(event.data));
    say({ type: "hello", speaks: [1] });
}
