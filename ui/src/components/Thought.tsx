import { useState } from "react";
import { thoughtLine } from "../reasoning";
import { Markdown } from "./Markdown";

interface Props {
    text: string;
    /** Whether the model is still thinking it: the reply after it has not started yet. */
    thinking?: boolean;
}

/**
 * What the model thought, folded under one line that starts it, until somebody opens it to
 * read the rest. Laid out only once opened. While it is still being thought, the line says so,
 * moving, as running work is drawn.
 */
export function Thought({ text, thinking = false }: Props) {
    const [opened, setOpened] = useState(false);
    const line = thoughtLine(text);
    return (
        <details
            className={`tool thought${thinking ? " tool-running" : ""}`}
            onToggle={(event) => {
                const open = event.currentTarget.open;
                setOpened((before) => before || open);
            }}
        >
            <summary>
                <span className="thought-label">Thought</span>
                {line !== "" && <span className="tool-summary">{line}</span>}
                {thinking && <span className="tool-state">thinking</span>}
            </summary>
            {opened && (
                <div className="thought-text">
                    <Markdown text={text} streaming={thinking} />
                </div>
            )}
        </details>
    );
}
