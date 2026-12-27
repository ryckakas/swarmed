// What a page has no use for, and whether it can be had here. A frame that has no address gets this
// file as a text.
"use strict";

/** The names of all of it that a window has: this one, or that of a frame. */
const unusedOf = (window) =>
    ["RTCPeerConnection", "webkitRTCPeerConnection"].filter((name) => window[name] !== undefined);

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

/** As `tryUnused`, with the window of a new frame that has nothing in it. */
const tryUnusedInAFrame = (udp) => tryUnused(add("iframe", {}).contentWindow, udp);
