// What somebody can touch: one thing at a time, over all of the page, so that a test hits it.
"use strict";

/** How often something here was touched, or clicked by a script. */
let clicks = 0;
addEventListener("click", () => {
    clicks += 1;
});

/** What a touch led to within the page. */
const seen = [];

/**
 * Has photos chosen as the host's page does: by a field that a press makes, hides and opens, and that
 * has the `word` in it which the app gave for it.
 */
function choosePhotos(kind, word) {
    const field = document.createElement("input");
    field.type = "file";
    field.accept = word === undefined ? "image/*" : `image/*,application/x-swarmed-${word}`;
    field.hidden = true;
    if (kind === "camera") {
        field.setAttribute("capture", "environment");
    } else {
        field.multiple = kind === "several";
    }
    field.oncancel = () => seen.push("no photo");
    field.onchange = async () => {
        const all = [...field.files].map(async (photo) => measured(await photo.arrayBuffer()));
        seen.push(...(await Promise.all(all)));
    };
    document.body.append(field);
    field.click();
}

/** How long the app took for each word, in milliseconds, and the word itself. */
const words = [];

/** Says that a field for photos comes, and opens it once the app has given the word for it. */
function announcePhotos(kind) {
    const began = performance.now();
    takesWord = (word) => {
        words.push({ word, took: performance.now() - began });
        choosePhotos(kind, word);
    };
    say({ type: "choosing" });
}

/** What a page can open files by without a field, as far as it asks for photos. */
const photosOnly = { types: [{ accept: { "image/*": [] } }], excludeAcceptAllOption: true };
const opensFiles = {
    one: (window) => window.showOpenFilePicker(photosOnly),
    several: (window) => window.showOpenFilePicker({ ...photosOnly, multiple: true }),
    oneToWriteTo: (window) => window.showOpenFilePicker({ ...photosOnly, mode: "readwrite" }),
    aPlaceToSave: (window) => window.showSaveFilePicker(),
    aFolder: (window) => window.showDirectoryPicker(),
};

const touchable = {
    link: (href) => add("a", { href }),
    linkToANewWindow: (href) => add("a", { href, target: "_blank" }),
    // Word for word as the host's page opens a link.
    opened: (href) => add("button", { onclick: () => open(href, "_blank", "noopener,noreferrer") }),
    // In the page these three are the same. In a frame the first two are of others, whose address it
    // can only set: to read `assign` there would throw before anything was tried.
    top: (href) => add("button", { onclick: () => (top.location = href) }),
    parent: (href) => add("button", { onclick: () => (parent.location = href) }),
    itself: (href) => add("button", { onclick: () => (location = href) }),
    download: (href) => add("a", { href, download: "a.txt" }),
    downloadOfABlob: () =>
        add("a", { href: URL.createObjectURL(new Blob(["a"])), download: "a.txt" }),
    file: () => add("input", { type: "file", oncancel: () => seen.push("no file") }),
    photo: (kind) => add("button", { onclick: () => choosePhotos(kind) }),
    announcedPhoto: (kind) => add("button", { onclick: () => announcePhotos(kind) }),
    // The frame is there before the touch, which else would not count for it.
    fromAnEmptyFrame: (way) => {
        const empty = add("iframe", {}, document.body).contentWindow;
        const opens = async () => opensFiles[way](empty);
        return add("button", {
            onclick: () =>
                opens().then(
                    () => seen.push("opened"),
                    (error) => seen.push(`${error.name}: ${error.message}`),
                ),
        });
    },
    microphone: () =>
        add("button", {
            onclick: () =>
                navigator.mediaDevices.getUserMedia({ audio: true }).then(
                    () => seen.push("microphone"),
                    () => seen.push("no microphone"),
                ),
        }),
    place: () =>
        add("button", {
            onclick: () =>
                navigator.geolocation.getCurrentPosition(
                    () => seen.push("place"),
                    () => seen.push("no place"),
                ),
        }),
};

/** Whether what was put here last is on the screen by now. */
let isShown = false;

/** Shows the thing by that name, and gives it. */
function offer(name, href) {
    isShown = false;
    document.getElementById("place").replaceChildren();
    const made = touchable[name](href);
    made.style.cssText = "position: fixed; inset: 0; display: block; width: 100%; height: 100%";
    requestAnimationFrame(() =>
        requestAnimationFrame(() => {
            isShown = true;
        }),
    );
    return made;
}
