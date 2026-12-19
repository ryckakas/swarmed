import type { FileVersion } from "../api/types";
import { useKeptRead } from "../useKeptRead";
import { type Versions, versionSaid } from "../versions";
import { HtmlView } from "./HtmlView";
import { UntrustedMarkdown } from "./Markdown";
import { Skeleton } from "./Skeleton";

interface Props {
    path: string;
    /** A page, shown as an agent's view is, or Markdown, drawn as text anyone wrote. */
    kind: "html" | "markdown";
    versions: Versions;
}

/**
 * A changed page or Markdown file as it is now. A page is the branch's content, never the
 * app's: it is shown as an agent's view is, in the sandboxed frame from an origin of its own,
 * and loads nothing, which it says when it links to anything. Markdown may be anyone's, so it
 * is drawn as an issue is, its images links and nothing in it run. What was read stays shown
 * while it is read again; a cut file says its preview shows only its start.
 */
export function FilePreview({ path, kind, versions }: Props) {
    const read = useKeptRead(`${versions.key}:new`, versions.version, () => versions.read("new"));
    if (read === null) {
        return (
            <div className="file-preview change-view" aria-busy={true}>
                <p className="unseen">Reading the file…</p>
                <p className="file-preview-skeleton" aria-hidden="true">
                    <Skeleton width="40%" />
                    <Skeleton width="85%" />
                    <Skeleton width="70%" />
                </p>
            </div>
        );
    }
    if (typeof read === "string") {
        return <p className="changes-note changes-error">{read}</p>;
    }
    if (read.kind !== "text") {
        return <p className="changes-note">{noPreview(read)}</p>;
    }
    return (
        <div className="file-preview change-view">
            {read.truncated && (
                <p className="file-preview-cut">
                    The file is longer than is read; the preview shows only its start.
                </p>
            )}
            {kind === "html" ? (
                <HtmlView html={read.text} label={`Preview of ${path}`} preview={true} />
            ) : (
                <div className="file-preview-text">
                    <UntrustedMarkdown text={read.text} />
                </div>
            )}
        </div>
    );
}

/** Why a file as it is has no preview: it is gone, or is no text. */
function noPreview(version: FileVersion): string {
    return version.kind === "absent"
        ? "The file is not there now: nothing to preview."
        : `No preview: ${versionSaid(version, null)}.`;
}
