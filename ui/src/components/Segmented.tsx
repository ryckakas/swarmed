import type { KeyboardEvent, ReactNode } from "react";
import { steppedChoice } from "../choices";

/** One choice of a group: its value, and what its button shows, which also names it. */
export type SegmentedOption = [value: string, label: ReactNode];

interface Props {
    /** What is chosen, read by screen readers as the group's name. */
    label: string;
    value: string;
    onChange(value: string): void;
    options: SegmentedOption[];
    /** Nothing can be chosen now, such as while what was chosen is being saved. */
    disabled?: boolean;
}

/**
 * A choice among a few, all in view, as a row of buttons on one track: the chosen one raised
 * from it. It is a group of radio buttons to a screen reader and to the keyboard: only the
 * chosen button is a Tab stop, and the arrows, Home and End choose another (`steppedChoice`).
 * Where the choices are many or long, `Picker` is the menu to use instead.
 */
export function Segmented({ label, value, onChange, options, disabled }: Props) {
    const values = options.map(([each]) => each);
    // With nothing chosen the first is the Tab stop, so the group can still be reached.
    const stop = values.includes(value) ? value : values[0];
    const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
        const next = steppedChoice(values, value, event.key);
        if (next === null || disabled) {
            return;
        }
        event.preventDefault();
        onChange(next);
        const group = event.currentTarget;
        group.querySelector<HTMLElement>(`[data-value="${CSS.escape(next)}"]`)?.focus();
    };
    return (
        <div className="segmented" role="radiogroup" aria-label={label} onKeyDown={onKeyDown}>
            {options.map(([each, shown]) => (
                // biome-ignore lint/a11y/useSemanticElements: a radio drawn as a button on a track; a native one cannot be
                <button
                    key={each}
                    type="button"
                    role="radio"
                    className="segmented-option"
                    data-value={each}
                    aria-checked={each === value}
                    tabIndex={each === stop ? 0 : -1}
                    disabled={disabled}
                    onClick={() => onChange(each)}
                >
                    {shown}
                </button>
            ))}
        </div>
    );
}
