import react from "@vitejs/plugin-react";
import type { Plugin, Rolldown } from "vite";
import { defineConfig } from "vitest/config";
import { type BuiltFile, fileList, fingerprint, PAGE } from "./ui/src/fingerprint.ts";

/** Font files, which the window's policy loads only as files of the app's own. */
const FONT = /\.(woff2?|ttf)$/;

/**
 * KaTeX's stylesheet with its fonts named in `woff2` alone, which WebKit reads. The `woff` and
 * `ttf` copies it also names would be bundled with the app and never loaded.
 */
function katexWoff2Only(): Plugin {
    return {
        name: "katex-woff2-only",
        enforce: "pre",
        transform(code, id) {
            if (!/\/katex\/dist\/katex(\.min)?\.css$/.test(id.split("?")[0] ?? "")) {
                return null;
            }
            return code.replace(/,\s*url\([^)]*\.(woff|ttf)\)\s*format\("(woff|truetype)"\)/g, "");
        },
    };
}

/** The file that holds the fingerprint, as `crates/serve/src/lib.rs` asks for it. */
const FINGERPRINT = "fingerprint.txt";

/** The file that holds the SHA-256 of each file, as the phone app asks for it. */
const FILES = "files.txt";

/** `file` of the bundle as its bytes will be in `ui/dist`. */
function builtFile(file: Rolldown.OutputAsset | Rolldown.OutputChunk): BuiltFile {
    const content = file.type === "chunk" ? file.code : file.source;
    return {
        name: file.fileName,
        content: typeof content === "string" ? new TextEncoder().encode(content) : content,
    };
}

/**
 * Leaves the fingerprint of every file built beside them, for a page still open to know a newer
 * UI by, and the list of the files for the phone app (`ui/src/fingerprint.ts`). Both are of the same
 * bytes, and neither file is in the other nor in itself.
 *
 * The hook itself is ordered `post` too: Vite's own import analysis comes after a plugin that is
 * only enforced so, and writes the names of the parts loaded on demand into the chunks there.
 * Hashed before that, a chunk is not the file that lands in `ui/dist`.
 */
function fingerprinted(): Plugin {
    return {
        name: "ui-fingerprint",
        apply: "build",
        enforce: "post",
        generateBundle: {
            order: "post",
            async handler(_, bundle) {
                const files = Object.values(bundle).map(builtFile);
                if (!files.some(({ name }) => name === PAGE)) {
                    this.error(
                        `${PAGE} is not among the files built: ${FINGERPRINT} must cover it`,
                    );
                }
                const [source, list] = await Promise.all([fingerprint(files), fileList(files)]);
                this.emitFile({ type: "asset", fileName: FINGERPRINT, source });
                this.emitFile({ type: "asset", fileName: FILES, source: list });
            },
        },
    };
}

// The front end lives in ui/. Tauri loads the dev server in development and ui/dist in a build.
export default defineConfig({
    root: "ui",
    // Vite copies a public folder into ui/dist past the bundle, where the fingerprint would miss a
    // change of it (`fingerprinted`). With none, a file put there is not served in development
    // either, so whoever puts it there notices: import it, and it is one of the files built.
    publicDir: false,
    plugins: [react(), katexWoff2Only(), fingerprinted()],
    // Tauri reports Rust errors in the same terminal; do not let Vite clear them away.
    clearScreen: false,
    server: { port: 5173, strictPort: true },
    build: {
        outDir: "dist",
        emptyOutDir: true,
        // WebKit's for the app's own window on the oldest macOS it runs on, Chrome's for a phone's
        // browser or WebView, which shows the phone screens (`ui/src/phone`).
        target: ["safari16", "chrome111"],
        // A font is never inlined as a `data:` address, as Vite does with small files: the
        // window's policy refuses fonts from anywhere but the app (`default-src 'self'`).
        assetsInlineLimit: (file) => (FONT.test(file) ? false : undefined),
    },
    test: { include: ["src/**/*.test.ts"], environment: "node" },
});
