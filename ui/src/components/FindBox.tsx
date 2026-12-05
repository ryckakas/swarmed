import type { KeyboardEvent } from "react";
import { SearchIcon } from "./IconButton";

interface Props {
    /** What it finds, read by screen readers: "Find a check by name". */
    label: string;
    placeholder: string;
    value: string;
    onChange(value: string): void;
    onKeyDown?(event: KeyboardEvent<HTMLInputElement>): void;
    /** A smaller box, for a list inside a card, such as a pull request's checks. */
    small?: boolean;
}

/**
 * A box to find something by typing, with a magnifier in it: the checks', the issues' and the
 * settings' alike. Its border shows where the keyboard is, as its input draws no ring of its
 * own. What it finds, and when, is its caller's.
 */
export function FindBox({ label, placeholder, value, onChange, onKeyDown, small }: Props) {
    return (
        <label className="find-box" data-small={small || undefined}>
            <svg className="find-box-icon" viewBox="0 0 16 16" aria-hidden="true">
                <SearchIcon />
            </svg>
            <input
                type="search"
                className="find-box-input"
                aria-label={label}
                placeholder={placeholder}
                spellCheck={false}
                autoCapitalize="off"
                autoCorrect="off"
                value={value}
                onChange={(event) => onChange(event.target.value)}
                onKeyDown={onKeyDown}
            />
        </label>
    );
}
