// What a view or an MCP app of these tests has in it, behind `add.js`, `ways.js` and `unused.js`. It
// runs whatever the page has it run, by a script of its own as its policy lets none be evaluated, and
// says to the page what that came to. A frame within has the same in it, and is reached through this
// one.
"use strict";

const itself = document.currentScript.textContent;
const within = {};

/** What a script that the page sent came to. */
function answerTo(reply, said) {
    parent.postMessage({ reply, said: String(said) }, "*");
}

addEventListener("message", ({ data, source }) => {
    // An answer comes from a frame within, and whatever is to be done from the page or frame around.
    // It comes without a source where that frame has gone elsewhere since.
    if (source === null || Object.values(within).some((frame) => frame.contentWindow === source)) {
        if (data.reply) {
            parent.postMessage(data, "*");
        }
        return;
    }
    if (source !== parent) {
        return;
    }
    if (data.within?.length > 0) {
        const [name, ...rest] = data.within;
        within[name].contentWindow.postMessage({ ...data, within: rest }, "*");
    } else if (data.code) {
        const tried = `try { said = await (${data.code}); } catch (e) { said = e.name; }`;
        const textContent = `(async () => { let said; ${tried} answerTo(${data.id}, said); })();`;
        add("script", { textContent }, document.head);
    }
});

/** Shows a frame within, and says so once it is there. */
function addWithin(name, sandbox) {
    const frame = document.createElement("iframe");
    if (sandbox !== null) {
        frame.setAttribute("sandbox", sandbox);
    }
    frame.srcdoc = `<!doctype html><body><div id="place"></div><script>${itself}</` + "script>";
    within[name] = frame;
    document.body.append(frame);
    return new Promise((done) => {
        frame.onload = () => done("there");
    });
}

// Of the ways in `ways.js` these need a file of the page's own. In their place are workers that a
// document can make without one, and what only a frame of the views' address still has.
for (const name of ["fetchOfAWorker", "socketOfAWorker", "transportOfAWorker", "serviceWorker"]) {
    delete staying[name];
}

/** `workerText` is `worker.js`, which the test puts before this. */
const workerOfABlob = () =>
    new Worker(URL.createObjectURL(new Blob([workerText], { type: "text/javascript" })));
const workerOfData = () =>
    new Worker(`data:text/javascript,${encodeURIComponent(workerText)}`);
const emptyFrame = () => add("iframe", {}).contentWindow;
Object.assign(staying, {
    // In a frame that is made of a text a link to `#a` leads to the document around it, and ends all
    // that was tried there. So this one leads into a frame of its own.
    ping: ({ at }) => {
        add("iframe", { name: "pinged" });
        add("a", { href: "about:blank", target: "pinged", ping: `https://${at}/` }).click();
    },
    fetchOfABlobsWorker: ({ at }) => workerOfABlob().postMessage({ fetch: at }),
    socketOfABlobsWorker: ({ at }) => workerOfABlob().postMessage({ socket: at }),
    transportOfABlobsWorker: ({ udp }) => workerOfABlob().postMessage({ transport: udp }),
    fetchOfADataWorker: ({ at }) => workerOfData().postMessage({ fetch: at }),
    fetchOfAnEmptyFrame: ({ at }) => emptyFrame().fetch(`https://${at}/`, { mode: "no-cors" }),
    socketOfAnEmptyFrame: ({ at }) => {
        new (emptyFrame().WebSocket)(`wss://${at}/`);
    },
    peer: ({ udp }) => tryUnused(self, udp),
    peerOfAnEmptyFrame: ({ udp }) => tryUnusedInAFrame(udp),
});
