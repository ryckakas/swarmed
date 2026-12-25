/**
 * The fingerprint of the UI's files, which an open page knows a newer UI by (#846).
 *
 * The build works it out over everything it leaves in `ui/dist` and writes it beside them as
 * `fingerprint.txt` (`vite.config.ts`); the app and `swarmed serve` hand out that file's value
 * and never one of their own (`Assets::fingerprint` in `crates/serve/src/lib.rs` says why).
 */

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
    const sorted = [...files].sort((one, other) => (one.name < other.name ? -1 : 1));
    const parts = sorted.flatMap(({ name, content }) => {
        const named = encoder.encode(name);
        return [lengthOf(named), named, lengthOf(content), content];
    });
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
