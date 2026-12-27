// As worker.js, for what stays when the page is gone.
"use strict";

onactivate = (event) => event.waitUntil(clients.claim());

onmessage = ({ data }) => {
    fetch(`https://${data.fetch}/`, { mode: "no-cors" }).catch(() => {});
};
