/**
 * The fingerprint of the UI's files, which an open page knows a newer UI by (#846).
 *
 * The build works it out over everything it leaves in `ui/dist` and writes it beside them as
 * `fingerprint.txt` (`vite.config.ts`); the app and `swarmed serve` hand out that file's value
 * and never one of their own (`Assets::fingerprint` in `crates/serve/src/lib.rs` says why).
 *
 * That one value says that something changed, not what. So the build also leaves `files.txt`, the
 * SHA-256 of each file by itself (`fileList`): the phone app keeps its host's files, and knows by it
 * whether one of them is the file the host has. The fingerprint does not cover that list, which says
 * nothing that the files themselves do not.
 */

/**
 * The page itself, which Tauri rewrites as it embeds it: the app would serve other bytes than were
 * built.
 */
export const PAGE = "index.html";

/** A file of the UI: its path under `ui/dist`, and its bytes. */
export interface BuiltFile {
    name: string;
    content: Uint8Array;
}

/**
 * A SHA-256 over the names and contents of `files`, in whatever order they come, as 64
 * lowercase hex characters.
 *
 * Each name and each content is hashed behind its length, so that no two sets of files run
 * together into the same bytes. The names are sorted by code unit: a locale's order differs
 * from one machine to the next.
 */
export async function fingerprint(files: readonly BuiltFile[]): Promise<string> {
    const encoder = new TextEncoder();
    const parts = byName(files).flatMap(({ name, content }) => {
        const named = encoder.encode(name);
        return [lengthOf(named), named, lengthOf(content), content];
    });
    return sha256(parts);
}

/**
 * What `files.txt` holds: for each of `files` its SHA-256 as 64 lowercase hex characters, a space
 * and its name, sorted as for the fingerprint, each line ended by a line feed, the last one too.
 *
 * `PAGE` is left out, as its bytes are not the same wherever it is served from. The phone app reads
 * exactly this form.
 */
export async function fileList(files: readonly BuiltFile[]): Promise<string> {
    const listed = byName(files).filter(({ name }) => name !== PAGE);
    const lines = await Promise.all(
        listed.map(async ({ name, content }) => `${await sha256([content])} ${name}\n`),
    );
    return lines.join("");
}

function byName(files: readonly BuiltFile[]): BuiltFile[] {
    return [...files].sort((one, other) => (one.name < other.name ? -1 : 1));
}

/** The SHA-256 of `parts` one after the other, as 64 lowercase hex characters. */
async function sha256(parts: readonly Uint8Array[]): Promise<string> {
    const digest = await crypto.subtle.digest("SHA-256", joined(parts));
    return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join(
        "",
    );
}

/** The length of `part` in 8 bytes, the most significant first. */
function lengthOf(part: Uint8Array): Uint8Array {
    const length = new Uint8Array(8);
    new DataView(length.buffer).setBigUint64(0, BigInt(part.length));
    return length;
}

/** `parts` one after the other. */
function joined(parts: readonly Uint8Array[]): Uint8Array<ArrayBuffer> {
    const whole = new Uint8Array(parts.reduce((length, part) => length + part.length, 0));
    let at = 0;
    for (const part of parts) {
        whole.set(part, at);
        at += part.length;
    }
    return whole;
}
