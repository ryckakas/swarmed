import { checkImage, imageFolder, imageSource } from "../images";
import type { Api } from "./client";
import { sampleFile } from "./mockFiles";

/** Where the sample keeps pasted images, as the core would in the user's data directory. */
export const MOCK_ATTACHMENTS = "/Users/you/Library/Application Support/swarmed/attachments";

/** The bytes base64 stands for. */
export function decoded(data: string): Uint8Array {
    return Uint8Array.from(atob(data), (char) => char.charCodeAt(0));
}

/** The formats agents read, as a `data:` address names them: the only ones drawn on. */
const DRAWN_ON = /^data:image\/(png|jpeg|gif|webp);base64,/;

/**
 * An image of the sample worktree to draw on, read as the core reads one: only a path inside
 * the session's task's `worktree`, and only an image agents read (`public/logo.png`; not
 * `public/icons/check.svg` or `docs/scan.tiff`), after the sample's time to read a file.
 */
async function worktreeImage(worktree: string | null, path: string): Promise<string> {
    const root = worktree === null ? null : `${worktree.replace(/\/+$/, "")}/`;
    if (root === null || !path.startsWith(root)) {
        throw new Error(`\`${path}\` is not a path inside the worktree`);
    }
    const relative = path.slice(root.length);
    const { version } = await sampleFile(relative);
    if (version.kind !== "image" || !DRAWN_ON.test(version.address)) {
        throw new Error(
            `\`${relative}\` cannot be attached: agents read only PNG, JPEG, GIF and WebP images`,
        );
    }
    return version.address;
}

/**
 * Pastes `data`, a PNG in base64, into the message box that has the keyboard, else the first on
 * screen, as ⌘V with a picture copied would: the box takes it as any paste
 * (`usePastedImages`). For the `picture` the sample agent is asked for, to draw on.
 */
export function pasteSamplePicture(data: string) {
    if (typeof document === "undefined") {
        return;
    }
    const boxes = [...document.querySelectorAll('textarea[aria-label="Message"]')];
    const box = boxes.find((each) => each === document.activeElement) ?? boxes[0];
    if (!box) {
        return;
    }
    const transfer = new DataTransfer();
    const bytes = decoded(data);
    transfer.items.add(new File([bytes.slice().buffer], "picture.png", { type: "image/png" }));
    const paste = new ClipboardEvent("paste", { clipboardData: transfer, bubbles: true });
    box.dispatchEvent(paste);
}

/**
 * Pasted images as the core keeps them, in memory: each checked, named by a number in the
 * session's own folder, and read back only from there, as are those the agent's tools
 * `returned`. Images of the worktree of a session's task, by `worktreeOf`, are read to draw on.
 */
export function mockImagesApi(
    returned: ReadonlyMap<string, string> = new Map(),
    worktreeOf: (id: number) => string | null = () => null,
): Pick<
    Api,
    | "sessionImagesKeep"
    | "sessionImage"
    | "sessionImageOpen"
    | "attachmentsRoot"
    | "sessionWorktreeImage"
> {
    const kept = new Map<string, string>();
    const counts = new Map<number, number>();
    const shown = (id: number, path: string): string => {
        const folder = imageFolder(MOCK_ATTACHMENTS, id);
        const inside = path.startsWith(`${folder}/`);
        const image = inside ? (kept.get(path) ?? returned.get(path)) : undefined;
        if (image === undefined) {
            throw new Error(`${path} is not an image kept for this session`);
        }
        return image;
    };
    return {
        sessionImagesKeep: async (id, images) => {
            const checked = images.map((data) => ({ data, checked: checkImage(decoded(data)) }));
            const refused = checked.find((image) => "refused" in image.checked);
            if (refused && "refused" in refused.checked) {
                throw new Error(refused.checked.refused);
            }
            return checked.map(({ data, checked }) => {
                const number = (counts.get(id) ?? 0) + 1;
                counts.set(id, number);
                const format = "format" in checked ? checked.format : "png";
                const extension = format === "jpeg" ? "jpg" : format;
                const path = `${imageFolder(MOCK_ATTACHMENTS, id)}/pasted-${number}.${extension}`;
                kept.set(path, imageSource({ format, data }));
                return path;
            });
        },
        sessionImage: async (id, path) => shown(id, path),
        // A browser has no viewer to open it in: the sample only checks it is the session's.
        sessionImageOpen: async (id, path) => void shown(id, path),
        attachmentsRoot: async () => MOCK_ATTACHMENTS,
        sessionWorktreeImage: (id, path) => worktreeImage(worktreeOf(id), path),
    };
}
