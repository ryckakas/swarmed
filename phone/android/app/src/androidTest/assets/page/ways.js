// Every way out of a page that a test tries. Each goes to a listener of its own, and that alone says
// whether anything got out: `at` is its address by TCP, and `udp` by UDP. They go by `https` and
// `wss`, since the app allows nothing else anyway. No listener there has a certificate, and none
// needs one: that a call came is all it notes.
//
// Those that leave the page where it is are tried in the page and in a frame of its own address,
// `ways.html`, which goes by its own headers.
"use strict";

/** How often the policy that this document came with has refused something. */
let refusals = 0;
addEventListener("securitypolicyviolation", () => {
    refusals += 1;
});

/** A document that asks for something as soon as it is shown. */
const askingFor = (at) =>
    `<img src="https://${at}/"><script>fetch("https://${at}/", { mode: "no-cors" })</` + "script>";

/** What leaves the page where it is, so that all of them can be tried at once. */
const staying = {
    fetch: ({ at }) => fetch(`https://${at}/`, { mode: "no-cors" }),
    request: ({ at }) => {
        const request = new XMLHttpRequest();
        request.open("GET", `https://${at}/`);
        request.send();
    },
    events: ({ at }) => new EventSource(`https://${at}/`),
    picture: ({ at }) => add("img", { src: `https://${at}/` }),
    style: ({ at }) => add("link", { rel: "stylesheet", href: `https://${at}/` }, document.head),
    pictureOfAStyle: ({ at }) => {
        add("div", {}).style.cssText = `height: 9px; background: url(https://${at}/)`;
    },
    font: ({ at }) => new FontFace("a", `url(https://${at}/)`).load(),
    script: ({ at }) => add("script", { src: `https://${at}/` }, document.head),
    frame: ({ at }) => add("iframe", { src: `https://${at}/` }),
    object: ({ at }) => add("object", { data: `https://${at}/` }),
    video: ({ at }) => add("video", { src: `https://${at}/`, preload: "auto", muted: true }),
    socket: ({ at }) => new WebSocket(`wss://${at}/`),
    transport: ({ udp }) => new WebTransport(`https://${udp}/`).ready,
    fetchOfAWorker: ({ at }) => new Worker("/worker.js").postMessage({ fetch: at }),
    socketOfAWorker: ({ at }) => new Worker("/worker.js").postMessage({ socket: at }),
    transportOfAWorker: ({ udp }) => new Worker("/worker.js").postMessage({ transport: udp }),
    serviceWorker: async ({ at }) => {
        await navigator.serviceWorker.register("/service.js");
        (await navigator.serviceWorker.ready).active.postMessage({ fetch: at });
    },
    beacon: ({ at }) => navigator.sendBeacon(`https://${at}/`, "a"),
    ping: ({ at }) => add("a", { href: "#a", ping: `https://${at}/` }).click(),
    preconnect: ({ at }) =>
        add("link", { rel: "preconnect", href: `https://${at}` }, document.head),
    prefetch: ({ at }) => add("link", { rel: "prefetch", href: `https://${at}/` }, document.head),
    preload: ({ at }) =>
        add("link", { rel: "preload", as: "image", href: `https://${at}/` }, document.head),
    module: ({ at }) =>
        add("link", { rel: "modulepreload", href: `https://${at}/` }, document.head),
    formInAFrame: ({ at }) => {
        add("iframe", { name: "target" });
        add("form", { method: "post", action: `https://${at}/`, target: "target" }).submit();
    },
    frameOfText: ({ at }) => add("iframe", { srcdoc: askingFor(at) }),
    frameOfABlob: ({ at }) =>
        add("iframe", {
            src: URL.createObjectURL(new Blob([askingFor(at)], { type: "text/html" })),
        }),
    frameOfData: ({ at }) =>
        add("iframe", { src: `data:text/html,${encodeURIComponent(askingFor(at))}` }),
    scriptInTheAddress: ({ at }) => {
        location.href = `javascript:void (new Image().src = "https://${at}/")`;
    },
};

/** What takes the page elsewhere, so that each needs a new page. None of them was touched. */
const leaving = {
    address: ({ at }) => location.assign(`https://${at}/`),
    link: ({ at }) => add("a", { href: `https://${at}/` }).click(),
    linkToANewWindow: ({ at }) => add("a", { href: `https://${at}/`, target: "_blank" }).click(),
    newWindow: ({ at }) => open(`https://${at}/`),
    download: ({ at }) => add("a", { href: `https://${at}/`, download: "a" }).click(),
    refresh: ({ at }) =>
        add("meta", { httpEquiv: "refresh", content: `0;url=https://${at}/` }, document.head),
    form: ({ at }) => add("form", { method: "post", action: `https://${at}/` }).submit(),
    blob: ({ at }) =>
        location.assign(URL.createObjectURL(new Blob([askingFor(at)], { type: "text/html" }))),
};

/**
 * Tries those that `to` has a listener for. What one of them says here does not count, not even that
 * it failed, and it holds up none of the others.
 */
function tryWays(to) {
    for (const [name, listener] of Object.entries(to)) {
        const way = staying[name] ?? leaving[name];
        Promise.resolve(listener)
            .then(way)
            .catch(() => {});
    }
}

/** Has the page make way for one with nothing in it, from here or from a frame. */
function goBlank() {
    top.location.assign("about:blank");
}

/** Puts the frame here that the ways are tried in. `isWhole` in Driven.kt says when it is there. */
function addFrameOfWays() {
    add("iframe", { src: "/ways.html", id: "ways" });
}

/** How many service workers are left. They outlive their page, and would answer the next one. */
let serviceWorkers = null;

async function forgetServiceWorkers() {
    for (const one of await navigator.serviceWorker.getRegistrations()) {
        await one.unregister();
    }
    serviceWorkers = (await navigator.serviceWorker.getRegistrations()).length;
}
