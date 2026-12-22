import { type ReactNode, useState } from "react";

/** One setting: its name and what it does, beside the control that changes it. */
export function Row({
    label,
    hint,
    children,
}: {
    label: string;
    hint?: string;
    children: ReactNode;
}) {
    return (
        <div className="settings-row">
            <div>
                <p className="settings-label">{label}</p>
                {hint && <p className="settings-hint">{hint}</p>}
            </div>
            {children}
        </div>
    );
}

/**
 * A setting that trades one thing for another: what it does, then what it changes, listed under
 * its name, so that each side is said beside its control; then whatever is left to say.
 */
export function ChangesRow({
    label,
    said,
    changes,
    after,
    children,
}: {
    label: string;
    said: string;
    changes: string[];
    after?: string;
    children: ReactNode;
}) {
    return (
        <div className="settings-row">
            <div>
                <p className="settings-label">{label}</p>
                <p className="settings-hint">{said} What this changes:</p>
                <ul className="settings-hint settings-changes">
                    {changes.map((change) => (
                        <li key={change}>{change}</li>
                    ))}
                </ul>
                {after && <p className="settings-hint">{after}</p>}
            </div>
            {children}
        </div>
    );
}

/** What a count typed into the settings is, and how it is kept. */
interface CountProps {
    label: string;
    value: number;
    min: number;
    max: number;
    /** What the arrows add: 1 unless said. */
    step?: number;
    /** The count typed, within what the core takes. */
    within(typed: string): number;
    keep(count: number): void;
}

/**
 * A count typed into the settings, kept once typed: on leaving the field, or with Enter, held
 * within what the core takes and shown as kept. Only a count that changed is kept.
 */
export function CountInput({ label, value, min, max, step = 1, within, keep }: CountProps) {
    const [typed, setTyped] = useState(String(value));
    const kept = () => {
        const count = within(typed);
        setTyped(String(count));
        if (count !== value) {
            keep(count);
        }
    };
    return (
        <input
            className="key-input mono rule-days-count"
            aria-label={label}
            type="number"
            inputMode="numeric"
            min={min}
            max={max}
            step={step}
            value={typed}
            onChange={(event) => setTyped(event.target.value)}
            onBlur={kept}
            onKeyDown={(event) => event.key === "Enter" && kept()}
        />
    );
}

/** A count alone in its row, with its unit after it. */
export function CountField({ unit, ...count }: CountProps & { unit: string }) {
    return (
        <span className="rule-days">
            <CountInput {...count} />
            <span className="rule-days-unit">{unit}</span>
        </span>
    );
}
