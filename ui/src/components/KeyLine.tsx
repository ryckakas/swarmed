import { Fragment } from "react";
import type { KeyHint } from "../hotkeys";

/**
 * Which keys do what, on one quiet line: each part its keys, any one of which does it, then
 * what they do. The inbox's footer, a question card's, New task's and the settings' menu all
 * say their keys with it, so they read alike.
 */
export function KeyLine({ hints }: { hints: KeyHint[] }) {
    return (
        <p className="key-line">
            {hints.map((hint) => (
                <span key={hint.does} className="key-hint">
                    {hint.keys.map((key, place) => (
                        <Fragment key={key}>
                            {place > 0 && " or "}
                            <kbd>{key}</kbd>{" "}
                        </Fragment>
                    ))}
                    {hint.does}
                </span>
            ))}
        </p>
    );
}
