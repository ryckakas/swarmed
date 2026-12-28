// What a page has no use for, and whether it can be had here. A frame that has no address gets this
// file as a text.
"use strict";

/** All of it, though an older WebView has not each of these anyway. */
const unused = [
    "RTCPeerConnection",
    "webkitRTCPeerConnection",
    "showOpenFilePicker",
    "showSaveFilePicker",
    "showDirectoryPicker",
];

/** The names of all of it that a window has: this one, or that of a frame. */
const unusedOf = (window) => unused.filter((name) => window[name] !== undefined);

/** Kept, since one that nobody holds any more ends. */
const tried = [];

/** Tries it with what `window` has, on a listener at `udp`, and says what came of making it. */
function tryUnused(window, udp) {
    try {
        const made = new window.RTCPeerConnection({ iceServers: [{ urls: `stun:${udp}` }] });
        tried.push(made);
        made.createDataChannel("a");
        made.createOffer().then((offer) => made.setLocalDescription(offer));
        return "made";
    } catch (error) {
        return `${error.name}: ${error.message}`;
    }
}

/** As `tryUnused`, with a new frame that has nothing in it, in this document or in that of a frame. */
const tryUnusedInAFrame = (udp, document = self.document) =>
    tryUnused(add("iframe", {}, document.body).contentWindow, udp);

/** Documents of the page's own address that it can have in a frame, by where each comes from. */
const ownDocuments = {
    file: { src: "/frame.html" },
    page: { src: "/" },
    pageByItsName: { src: "/index.html" },
    fileThatIsNotThere: { src: "/none.html" },
    text: { srcdoc: "<p>a</p>" },
};

/** Their windows, once all of them are there. */
let own = null;

async function addOwnDocuments() {
    const windows = Object.entries(ownDocuments).map(async ([name, fields]) => {
        const frame = document.createElement("iframe");
        Object.assign(frame, fields);
        const there = new Promise((resolve) => {
            frame.onload = resolve;
        });
        document.getElementById("place").append(frame);
        await there;
        return [name, frame.contentWindow];
    });
    own = Object.fromEntries(await Promise.all(windows));
}
