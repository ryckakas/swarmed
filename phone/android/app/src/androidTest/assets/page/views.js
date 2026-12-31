// The frames of the page that show what is at the views' address: an agent's view or an MCP app. Each
// document of these tests has `view.js` in it, and runs there what the page has it run.
"use strict";

/** The frames, by the name that a test gave each. */
const views = {};

/** What the documents in them answered, by the number of each question. */
const answers = new Map();

/** What each of them said last by itself, by the name of its frame. */
const viewSaid = {};
addEventListener("message", ({ data, source }) => {
    const from = Object.keys(views).find((name) => views[name].contentWindow === source);
    // What a document said right before its frame went elsewhere comes with none.
    if (from === undefined && source !== null) {
        return;
    }
    if (data?.reply) {
        answers.set(data.reply, data.said);
    } else if (from !== undefined) {
        viewSaid[from] = JSON.stringify(data);
    }
});

/** Shows the document with this `id`. Without a `sandbox` of the frame's the app's own has to do. */
function addView(name, id, sandbox = "allow-scripts") {
    views[name]?.remove();
    const frame = document.createElement("iframe");
    if (sandbox !== null) {
        frame.setAttribute("sandbox", sandbox);
    }
    frame.src = `https://views.swarmed.invalid/${id}`;
    frame.onload = () => {
        frame.isThere = true;
    };
    views[name] = frame;
    document.getElementById("place").append(frame);
}

/** Runs `code` in the frame at `path`: its name, and behind a slash that of a frame within. */
function askIn(path, id, code) {
    const [name, ...within] = path.split("/");
    views[name].contentWindow.postMessage({ within, id, code }, "*");
}
