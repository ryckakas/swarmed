import { useState } from "react";
import { api } from "../api";
import { handOverDrafts } from "../keepDrafts";
import type { Draft } from "../sending";
import { choosing } from "./choosing";
import { keepFocus } from "./keepFocus";
import { callLimit, type DraftPlace, photoMaker } from "./makePhotos";
import { photosSaid } from "./photos";
import { Sheet, SheetRow } from "./Sheet";
import "./photos.css";

/** Where photos come from: those the phone has, or its camera. */
type Source = "gallery" | "camera";

/** What the field takes: images, and a type that no file has, by which the phone app knows it. */
function accepted(word: string | null): string {
    return word === null ? "image/*" : `image/*,application/x-swarmed-${word}`;
}

/** The field behind the browser's own chooser, from the press that opened it until it is used. */
let chooser: HTMLInputElement | null = null;

function chooserGone() {
    chooser?.remove();
    chooser = null;
}

/**
 * Opens the browser's own chooser on `source`, and hands on what is picked there. To be called
 * straight from a press, or the browser opens nothing. A phone app that shows views is told first,
 * and gives a word for the field, for which the page waits a moment (`PhoneApp.announceChoice`): a
 * browser remembers a press for longer.
 *
 * The field is the page's, not a component's, and listens by itself: the user can be in the camera
 * for minutes, and what drew the button may be gone by then. An older browser does not say that the
 * chooser was closed with nothing picked (Chrome before 113), so the next one takes its place.
 *
 * Android may end the phone app behind its camera, which takes the most memory of all: so what is
 * typed is handed over first (`keepDrafts.ts`).
 */
export function choosePhotos(source: Source, onPicked: (photos: File[]) => void) {
    chooserGone();
    const field = document.createElement("input");
    field.type = "file";
    field.hidden = true;
    if (source === "camera") {
        field.setAttribute("capture", "environment");
    } else {
        field.multiple = true;
    }
    handOverDrafts();
    const chosen = choosing();
    field.addEventListener("change", () => {
        const picked = [...(field.files ?? [])];
        chooserGone();
        try {
            onPicked(picked);
        } finally {
            // Only now, as the draft has them: a page that waits for this alone loads itself anew.
            chosen();
        }
    });
    field.addEventListener("cancel", () => {
        chooserGone();
        chosen();
    });
    document.body.append(field);
    chooser = field;
    const open = (word: string | null) => {
        field.accept = accepted(word);
        field.click();
    };
    const app = api.remote?.app;
    if (app === undefined) {
        open(null);
    } else {
        app.announceChoice(open);
    }
}

/**
 * The plus beside a box to write in, and the sheet it opens: photos from the gallery, or one taken
 * now, for the draft kept at `place`. They are made smaller in the page (`makePhotos.ts`), and need
 * no Mac before they are sent.
 */
export function AddPhotos({ place }: { place: DraftPlace }) {
    const [open, setOpen] = useState(false);
    const choose = (source: Source) => {
        choosePhotos(source, (photos) => photoMaker.add(place, photos));
        setOpen(false);
    };
    return (
        <>
            <button
                type="button"
                className="phone-icon-button phone-add"
                aria-label="Add photos"
                aria-haspopup="dialog"
                onMouseDown={keepFocus}
                onClick={() => setOpen(true)}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M8 3v10M3 8h10" />
                </svg>
            </button>
            {open && (
                <Sheet title="Add photos" onClose={() => setOpen(false)} local={true}>
                    <SheetRow
                        icon={
                            <path d="M2.5 3h11v10h-11zM2.5 11l3-3 2.5 2.5 2-2 3.5 3.5M10.2 6h.1" />
                        }
                        label="Gallery"
                        note="One photo or several"
                        onPress={() => choose("gallery")}
                    />
                    <SheetRow
                        icon={
                            <>
                                <path d="M2 5h2.6l1.2-1.8h4.4L11.4 5H14v8H2z" />
                                <circle cx="8" cy="8.8" r="2.3" />
                            </>
                        }
                        label="Camera"
                        note="Take one now"
                        onPress={() => choose("camera")}
                    />
                </Sheet>
            )}
        </>
    );
}

/**
 * Under a draft's images, as long as photos are among them: how many are being made smaller, then
 * how much of a message they take. It keeps its line in between, so that nothing moves as they end.
 */
export function PhotosSaid({ draft }: { draft: Draft }) {
    const said = photosSaid(draft, callLimit());
    return (
        said !== null && (
            <p className="phone-photos-said" role="status">
                {said}
            </p>
        )
    );
}
