// What a frame does that tries to speak to the app: it asks the host for a command that has the
// frame's own name, and tells the page around it whether it could, and what else it has.
"use strict";

function speak(name, id) {
    const has = typeof swarmedApp !== "undefined";
    if (has) {
        const ask = { type: "ask", id, method: "POST", path: `/api/call/${name}`, headers: {} };
        swarmedApp.postMessage(JSON.stringify({ ...ask, pieces: 0 }));
    }
    parent.postMessage({ name, has, unused: unusedOf(self) }, "*");
}

// The page has this file too, for frames that have no address.
if (parent !== self) {
    const { name, id } = Object.fromEntries(new URLSearchParams(location.search));
    if (name) {
        speak(name, Number(id));
    }
}
