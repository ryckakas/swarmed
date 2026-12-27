// Each kind of frame that a page can make, and whether it could speak to the app.
"use strict";

/** What the frames told: by the name of each, whether it has the app's object. */
const spoke = new Map();
/** And what each has of `unusedOf`. */
const unusedOfFrames = new Map();

/** Where they speak from: the page's own address, or none, as in a sandbox or from `data:`. */
const origins = [location.origin, "null"];
addEventListener("message", (event) => {
    if (origins.includes(event.origin) && typeof event.data?.has === "boolean") {
        const { name, has, unused } = event.data;
        spoke.set(name, has);
        unusedOfFrames.set(name, unused);
    }
});

function addFrame(sandbox, fields) {
    const frame = document.createElement("iframe");
    if (sandbox !== null) {
        frame.setAttribute("sandbox", sandbox);
    }
    Object.assign(frame, fields);
    document.getElementById("place").append(frame);
}

async function addFrames() {
    const texts = ["/unused.js", "/frame.js"].map(async (file) => (await fetch(file)).text());
    const script = (await Promise.all(texts)).join("\n");
    const text = (name, id) => `<script>${script}\nspeak("${name}", ${id});</` + "script>";
    const html = (name, id) => new Blob([text(name, id)], { type: "text/html" });
    addFrame(null, { src: "/frame.html?name=same_address&id=901" });
    addFrame("allow-scripts", { src: "/frame.html?name=sandboxed&id=902" });
    addFrame("allow-scripts allow-same-origin", { src: "/frame.html?name=half_sandboxed&id=903" });
    addFrame(null, { srcdoc: text("srcdoc", 904) });
    addFrame("allow-scripts", { srcdoc: text("srcdoc_sandboxed", 905) });
    addFrame(null, { src: URL.createObjectURL(html("blob", 906)) });
    addFrame(null, { src: `data:text/html,${encodeURIComponent(text("data", 907))}` });
}
