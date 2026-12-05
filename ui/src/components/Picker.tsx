import type { ReactNode } from "react";

interface PickerProps {
    label: string;
    value: string;
    onChange(value: string): void;
    options: [value: string, label: string][];
    /**
     * Whether what it shows is no choice yet, such as "No role" or "Also run on…": drawn
     * dashed and quieter, so what was chosen stands out from what was not.
     */
    unset?: boolean;
    /** An icon before what it shows: the paths of a 16 by 16 drawing, as `IconButton`'s are. */
    icon?: ReactNode;
    /** A class for what kind of choice it is, which the stylesheet may draw apart. */
    className?: string;
}

/** A native menu dressed as a chip, so it behaves the way every other menu on the system does. */
export function Picker({ label, value, onChange, options, unset, icon, className }: PickerProps) {
    const select = (
        <select
            className={className ? `picker ${className}` : "picker"}
            aria-label={label}
            value={value}
            data-unset={unset || undefined}
            onChange={(event) => onChange(event.target.value)}
        >
            {options.map(([optionValue, optionLabel]) => (
                <option key={optionValue} value={optionValue}>
                    {optionLabel}
                </option>
            ))}
        </select>
    );
    if (!icon) {
        return select;
    }
    // The icon lies over the menu's start, which leaves it room; a click on it opens the menu.
    return (
        <span className="picker-icon-holder">
            <svg className="picker-icon" viewBox="0 0 16 16" aria-hidden="true">
                {icon}
            </svg>
            {select}
        </span>
    );
}
