// Each place where a page can keep something for the next page of its address.
"use strict";

/** The database that has the only entry here, made if there is none. */
const database = () =>
    new Promise((resolve, reject) => {
        const opening = indexedDB.open("kept");
        opening.onupgradeneeded = () => opening.result.createObjectStore("kept");
        opening.onsuccess = () => resolve(opening.result);
        opening.onerror = () => reject(opening.error);
    });

/** What becomes of `ask`, which reads or writes in that database. */
async function inDatabase(ask) {
    const open = await database();
    const asked = ask(open.transaction("kept", "readwrite").objectStore("kept"));
    await new Promise((resolve, reject) => {
        asked.transaction.oncomplete = resolve;
        asked.transaction.onerror = () => reject(asked.error);
    });
    open.close();
    return asked.result;
}

const file = async (create) =>
    (await navigator.storage.getDirectory()).getFileHandle("kept", { create });

/** For each place how something is put there, and how it is found. */
const places = {
    localStorage: {
        put: (mark) => localStorage.setItem("kept", mark),
        find: () => localStorage.getItem("kept"),
    },
    indexedDB: {
        put: (mark) => inDatabase((store) => store.put(mark, "kept")),
        find: () => inDatabase((store) => store.get("kept")),
    },
    caches: {
        put: async (mark) => (await caches.open("kept")).put("/kept", new Response(mark)),
        find: async () => (await caches.match("/kept"))?.text(),
    },
    files: {
        put: async (mark) => {
            const writing = await (await file(true)).createWritable();
            await writing.write(mark);
            await writing.close();
        },
        find: async () => (await (await file(false)).getFile()).text(),
    },
    cookie: {
        put: (mark) => {
            document.cookie = `kept=${mark}; max-age=600; secure`;
        },
        find: () => /kept=(\w+)/.exec(document.cookie)?.[1],
    },
    serviceWorker: {
        put: (mark) => navigator.serviceWorker.register(`/service.js?${mark}`),
        find: async () => {
            const one = await navigator.serviceWorker.getRegistration();
            const worker = one?.active ?? one?.waiting ?? one?.installing;
            return worker?.scriptURL.split("?")[1];
        },
    },
};

/** Which places took it, once all were asked. */
let took = null;

async function keep(mark) {
    took = null;
    const names = Object.keys(places);
    const done = await Promise.allSettled(names.map(async (name) => places[name].put(mark)));
    took = names.filter((_, at) => done[at].status === "fulfilled");
}

/** For each place what is in it, or null, once all were looked at. */
let found = null;

async function find() {
    // Asked once more, it is not to say what it found before.
    found = null;
    const looks = Object.entries(places).map(async ([name, { find }]) => {
        const there = await Promise.resolve()
            .then(find)
            .catch(() => null);
        return [name, there ?? null];
    });
    found = Object.fromEntries(await Promise.all(looks));
}
