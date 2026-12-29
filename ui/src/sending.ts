import type { Api, NamedPress } from "./api/client";
import type { SessionStatus } from "./api/types";
import type { Drawing } from "./drawing";
import type { PastedImage, PhotoInMaking } from "./images";

// How a message reaches a session, and what becomes of one that did not. Pure, so it can be
// tested: the app's own `Api` is handed in.

/**
 * Whether a message for a session in this state waits its turn. Sent straight to an agent
 * that is at work or waiting for an answer, it would interrupt the turn and take the open
 * request away with it.
 */
export function waitsItsTurn(status: SessionStatus | undefined): boolean {
    return status === "working" || status === "waiting";
}

/**
 * What a message points the agent at besides its words: files, sessions to read, pull requests
 * and issues of the session's repository, and elements picked in its task's browser, by number.
 */
export interface Attached {
    files: string[];
    sessions: number[];
    github: number[];
    elements: number[];
}

/** A message that points at nothing. */
export const NOTHING_ATTACHED: Attached = { files: [], sessions: [], github: [], elements: [] };

/**
 * Has the core read the pull requests and issues `github` of `project`, unless it did a moment
 * ago, so that the message naming them waits on nothing: the core lists them from what it read.
 * Nothing is asked for none.
 */
export async function githubRead(
    api: Pick<Api, "projectGithubRead">,
    project: string | undefined,
    github: number[],
): Promise<void> {
    if (github.length > 0 && project !== undefined) {
        await api.projectGithubRead(project, github);
    }
}

/** How a message goes, where not in its turn. */
export interface Goes {
    /**
     * It is handed over whatever the agent is doing: one of the agent's own commands that Swarmed
     * does itself, which starts no turn and so interrupts none.
     */
    atOnce?: boolean;
    /** A busy agent's turn is stopped, and it goes ahead of what waits. */
    now?: boolean;
    /** Called once the Mac's answer was lost, and is being asked for (`RemoteLink.whenSought`). */
    sought?: () => void;
    /** Called with the name it goes out by, right before it does (`RemoteLink.whenNamed`). */
    named?: (press: NamedPress) => void;
}

/** Sends a message to a session, or puts it in the session's queue while its agent is busy. */
export async function delivered(
    api: Pick<Api, "sessionSend" | "sessionEnqueue" | "sessionMessageNow" | "remote">,
    status: SessionStatus | undefined,
    id: number,
    text: string,
    attached: Attached = NOTHING_ATTACHED,
    { atOnce = false, now = false, sought, named }: Goes = {},
): Promise<void> {
    const { files, sessions, github, elements } = attached;
    const says = [id, text, files, sessions, github, elements] as const;
    let call: Promise<unknown>;
    if (!waitsItsTurn(status) || atOnce) {
        call = api.sessionSend(...says);
    } else if (now) {
        call = api.sessionMessageNow(...says);
    } else {
        call = api.sessionEnqueue(...says);
    }
    if (sought) {
        api.remote?.whenSought(call, sought);
    }
    if (named) {
        api.remote?.whenNamed(call, named);
    }
    await call;
}

/**
 * The files a message goes with: those attached, then the images pasted into it once the core
 * has kept them as files of the session's own. Nothing is kept for a message with none.
 */
export async function filesWith(
    api: Pick<Api, "sessionImagesKeep">,
    id: number,
    draft: Pick<Draft, "files" | "images">,
): Promise<string[]> {
    if (draft.images.length === 0) {
        return draft.files;
    }
    const kept = await api.sessionImagesKeep(
        id,
        draft.images.map((image) => image.data),
    );
    return [...draft.files, ...kept];
}

/**
 * What stands in the message box: the text, the files attached to it, and the images pasted
 * into it, which are only in the window's memory until the message goes.
 */
export interface Draft {
    text: string;
    files: string[];
    images: PastedImage[];
    /**
     * A drawing open on one of its images (`drawing.ts`), so that it is kept, put back and
     * forgotten as the rest of the draft is.
     */
    drawing?: Drawing | undefined;
    /**
     * The photos being made smaller for it (`phone/makePhotos.ts`), in the order they come: it is
     * not sent while there are any. One taken out of here is not added once it is made.
     */
    making?: PhotoInMaking[] | undefined;
}

/**
 * An empty message box; one object, so that reading it twice gives the same thing. A change to
 * `NO_DRAFT` empties a draft, an open drawing and the photos being made too.
 */
export const NO_DRAFT: Draft = {
    text: "",
    files: [],
    images: [],
    drawing: undefined,
    making: undefined,
};

/** Whether photos are being made for a draft, so that it cannot be sent yet. */
export function isMaking({ making }: Pick<Draft, "making">): boolean {
    return making !== undefined && making.length > 0;
}

/** Whether a draft holds nothing at all. */
export function isEmpty(draft: Draft): boolean {
    const { text, files, images, drawing } = draft;
    const pictures = images.length > 0 || drawing !== undefined || isMaking(draft);
    return text === "" && files.length === 0 && !pictures;
}

/** `drafts` with the one under `key` changed by `change`; one emptied is dropped. */
export function withDraft<K extends string | number>(
    drafts: Record<K, Draft>,
    key: K,
    change: Partial<Draft>,
): Record<K, Draft> {
    const draft: Draft = { ...(drafts[key] ?? NO_DRAFT), ...change };
    const kept = { ...drafts };
    if (isEmpty(draft)) {
        delete kept[key];
    } else {
        kept[key] = draft;
    }
    return kept;
}

/**
 * What the message box holds after a message could not be sent: the message again, unless the
 * user has written something else in the meantime, which is theirs to keep.
 */
export function putBack(now: Draft, unsent: Draft): Draft {
    return isEmpty(now) ? unsent : now;
}

/**
 * What a box holds once `back` comes to it, back to the message box it was written in or along to
 * another of New's places (`phoneNew.ts`): that first, then what stands there (`now`). Neither is
 * ever lost for the other.
 */
export function joined(back: Draft, now: Draft): Draft {
    const text = [back.text, now.text].filter((part) => part.trim() !== "").join("\n\n");
    const others = now.files.filter((file) => !back.files.includes(file));
    const { images, drawing } = keyedAfter(back.images, now);
    const making = [...(back.making ?? []), ...(now.making ?? [])];
    return {
        text,
        files: [...back.files, ...others],
        images: [...back.images, ...images],
        drawing: drawing ?? back.drawing,
        making: making.length > 0 ? making : undefined,
    };
}

/**
 * The images of `now`, and the drawing open on one of them, with keys none of `images` has: each
 * box counted its own from one. Those of `images` stay the very same, by which what came back to a
 * box is known again (`draftWithout`).
 */
function keyedAfter(images: PastedImage[], now: Draft): Pick<Draft, "images" | "drawing"> {
    const taken = new Set(images.map(({ key }) => key));
    if (!now.images.some(({ key }) => taken.has(key))) {
        return now;
    }
    const by = Math.max(...taken);
    const { drawing } = now;
    const moved =
        drawing && "pasted" in drawing.source
            ? { ...drawing, source: { pasted: drawing.source.pasted + by } }
            : drawing;
    return { images: now.images.map((one) => ({ ...one, key: one.key + by })), drawing: moved };
}
