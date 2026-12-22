import { useId, useState } from "react";
import { api } from "../api";
import type { ExportFormat, ExportParts, Session } from "../api/types";
import { problemOf } from "../branchPrefix";
import {
    EXPORT_FORMATS,
    EXPORT_PARTS,
    type ExportChoice,
    exportFileName,
    NO_PARTS,
} from "../exportFile";
import { Dialog } from "./Dialog";
import { macOnly } from "./OnTheMac";

/** What the control says to the pointer resting on it, and to a screen reader. */
const EXPORT_LABEL = "Export: save this conversation as a Markdown or HTML file";

/**
 * The control in a session's header that exports its conversation: a plain button among the
 * header's menus, drawn as they are, that opens the export dialog.
 */
export function ExportButton({ session }: { session: Session }) {
    const [asking, setAsking] = useState(false);
    return (
        <>
            <button
                type="button"
                className="picker picker-plain"
                title={EXPORT_LABEL}
                onClick={() => setAsking(true)}
                {...macOnly("session_export")}
            >
                Export…
            </button>
            {asking && <ExportDialog session={session} onClose={() => setAsking(false)} />}
        </>
    );
}

/**
 * Exports a session's conversation as a file the user saves: what was said always, and the
 * parts asked for, each off until asked. Save… asks where through the system's save dialog,
 * offering the session's title as the name (`exportFileName`); cancelled there, this stays
 * open with the choices as they were. The core writes the file (`session_export`).
 */
function ExportDialog({ session, onClose }: { session: Session; onClose(): void }) {
    const [format, setFormat] = useState<ExportFormat>("markdown");
    const [parts, setParts] = useState<ExportParts>(NO_PARTS);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const name = useId();
    const save = async () => {
        setBusy(true);
        setProblem(null);
        try {
            const path = await api.pickSavePath(exportFileName(session.title, format), format);
            if (path === null) {
                return;
            }
            await api.sessionExport(session.id, format, parts, path);
            onClose();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Dialog
            title="Export the conversation"
            subtitle={session.title}
            size="medium"
            onClose={onClose}
            dismiss="Cancel"
            busy={busy}
            problem={problem}
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    title="Choose where to save it"
                    onClick={() => void save()}
                >
                    Save…
                </button>
            }
        >
            <div className="export-form">
                <fieldset className="export-choices">
                    <legend>Format</legend>
                    {EXPORT_FORMATS.map((choice) => (
                        <Choice
                            key={choice.value}
                            choice={choice}
                            type="radio"
                            name={name}
                            checked={format === choice.value}
                            onChange={() => setFormat(choice.value)}
                        />
                    ))}
                </fieldset>
                <fieldset className="export-choices">
                    <legend>What goes in</legend>
                    <Choice choice={SAID} type="checkbox" checked={true} />
                    {EXPORT_PARTS.map((choice) => (
                        <Choice
                            key={choice.value}
                            choice={choice}
                            type="checkbox"
                            checked={parts[choice.value]}
                            onChange={(on) => setParts({ ...parts, [choice.value]: on })}
                        />
                    ))}
                </fieldset>
            </div>
            <p className="export-note">
                A view or an app shows as a line saying it was shown, and never runs. What a rewind
                took back stays out.
            </p>
        </Dialog>
    );
}

/** What always goes in, listed first among the parts, ticked and not to be unticked. */
const SAID: ExportChoice<string> = { value: "said", label: "What was said, yours and the agent's" };

interface ChoiceProps {
    choice: ExportChoice<string>;
    type: "radio" | "checkbox";
    checked: boolean;
    /** The group a radio button is one of. */
    name?: string;
    /** Called with whether it is on once changed. Without it, it cannot be changed. */
    onChange?(on: boolean): void;
}

/** A choice on a row of its own: its box or button, what it is, and what it means under it. */
function Choice({ choice, type, checked, name, onChange }: ChoiceProps) {
    return (
        <label className="export-choice">
            <input
                type={type}
                name={name}
                value={choice.value}
                checked={checked}
                disabled={onChange === undefined}
                onChange={(event) => onChange?.(event.target.checked)}
            />
            <span className="export-choice-said">
                {choice.label}
                {choice.hint !== undefined && <span className="settings-hint">{choice.hint}</span>}
            </span>
        </label>
    );
}
