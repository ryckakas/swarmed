import { useState } from "react";

interface JsonEditorProps {
    /** What the editor is, for screen readers. */
    label: string;
    /** Which fields there are. */
    hint: string;
    /** What is kept now. */
    kept: object;
    saveLabel: string;
    /** Keeps the text; resolves to what is wrong with it, or to nothing. */
    onSave(text: string): Promise<string | null>;
}

/** A piece of configuration as the JSON it is. The core checks it on saving and says what is wrong. */
export function JsonEditor({ label, hint, kept, saveLabel, onSave }: JsonEditorProps) {
    const [text, setText] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const written = JSON.stringify(kept, null, 2);
    const shown = text ?? written;
    const keep = async () => {
        const wrong = await onSave(shown);
        setProblem(wrong);
        // Once kept, the editor shows it as the core wrote it down.
        setText(wrong === null ? null : shown);
    };
    const revert = () => {
        setText(null);
        setProblem(null);
    };
    return (
        <div className="layout-editor">
            <p className="settings-hint">{hint}</p>
            <textarea
                className="layout-json"
                aria-label={label}
                spellCheck={false}
                value={shown}
                onChange={(event) => setText(event.target.value)}
            />
            <div className="layout-foot">
                <p className="layout-problem" role="alert">
                    {problem}
                </p>
                <button
                    type="button"
                    className="button"
                    disabled={shown === written}
                    onClick={revert}
                >
                    Revert
                </button>
                <button
                    type="button"
                    className="button button-primary"
                    disabled={shown === written}
                    onClick={keep}
                >
                    {saveLabel}
                </button>
            </div>
        </div>
    );
}
