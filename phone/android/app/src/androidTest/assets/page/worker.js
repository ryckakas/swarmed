// Asks for what the page names, from a thread that is not the page's.
"use strict";

onmessage = ({ data }) => {
    if (data.fetch) {
        fetch(`https://${data.fetch}/`, { mode: "no-cors" }).catch(() => {});
    }
    if (data.socket) {
        new WebSocket(`wss://${data.socket}/`);
    }
    if (data.transport) {
        new WebTransport(`https://${data.transport}/`).ready.catch(() => {});
    }
};
