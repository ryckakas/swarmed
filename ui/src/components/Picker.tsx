import type { ReactNode } from "react";

export interface PickerProps {
    label: string;
    value: string;
    onChange(value: string): void;
    options: [value: string, label: string][];
    /** The values of options that cannot be chosen for now: listed, but not offered. */
    disabledOptions?: string[];
    /**
     * Whether what it shows is no choice yet, such as "No role" or "Also run on…": drawn
     * dashed and quieter, so what was chosen stands out from what was not.
     */
    unset?: boolean;
    /** An icon before what it shows: the paths of a 16 by 16 drawing, as `IconButton`'s are. */
    icon?: ReactNode;
    /** A class for what kind of choice it is, which the stylesheet may draw apart. */
    className?: string;
    /**
     * A quiet word shown before what is chosen, such as "Pool": the menu then lies unseen over
     * a face of its own (`PickerFace`). Its accessible name is still `label`, read with its value.
     */
    prefix?: string;
    /** With `prefix`: how wide the face draws what is chosen, whatever it is (`PickerFace`). */
    width?: string;
    /** Whether it cannot be opened for now: `title` then says why. */
    disabled?: boolean | undefined;
    /** What shows under the pointer, such as why it is off. */
    title?: string | undefined;
}

/** A native menu dressed as a chip, so it behaves the way every other menu on the system does. */
export function Picker(props: PickerProps) {
    if (props.prefix !== undefined) {
        return <FacedPicker {...props} prefix={props.prefix} />;
    }
    return <PlainPicker {...props} />;
}

function PlainPicker({
    label,
    value,
    onChange,
    options,
    disabledOptions,
    unset,
    icon,
    className,
    disabled,
    title,
}: PickerProps) {
    const select = (
        <select
            className={className ? `picker ${className}` : "picker"}
            aria-label={label}
            disabled={disabled}
            title={title}
            value={value}
            data-unset={unset || undefined}
            onChange={(event) => onChange(event.target.value)}
        >
            {options.map(([optionValue, optionLabel]) => (
                <option
                    key={optionValue}
                    value={optionValue}
                    disabled={disabledOptions?.includes(optionValue)}
                >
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

/**
 * A menu shown by a face of its own (an icon, a quiet word, what is chosen), with the native
 * menu laid unseen over it, so it opens and is operated as every other menu.
 */
function FacedPicker(props: PickerProps & { prefix: string }) {
    const shown = props.options.find(([value]) => value === props.value)?.[1] ?? "";
    const kind = props.className ? ` ${props.className}` : "";
    return (
        <span className={`picker picker-faced${kind}`} data-unset={props.unset || undefined}>
            <PickerFace icon={props.icon} prefix={props.prefix} shown={shown} width={props.width} />
            <select
                aria-label={props.label}
                disabled={props.disabled}
                title={props.title}
                value={props.value}
                onChange={(event) => props.onChange(event.target.value)}
            >
                {props.options.map(([optionValue, optionLabel]) => (
                    <option
                        key={optionValue}
                        value={optionValue}
                        disabled={props.disabledOptions?.includes(optionValue)}
                    >
                        {optionLabel}
                    </option>
                ))}
            </select>
        </span>
    );
}

interface FaceProps {
    /** The paths of a 16 by 16 drawing. */
    icon?: ReactNode;
    /** A quiet word for what is chosen, such as "New strain from". */
    prefix: string;
    /** What is chosen, or a `Skeleton` where it will be while it is read. */
    shown: ReactNode;
    /** Whether what is chosen is a name from the repository, such as a branch, set in mono. */
    mono?: boolean;
    /**
     * How wide what is chosen is drawn, whatever it is, in `ch` of its own font: the chip then
     * keeps its width as the choice arrives or changes, and a longer one is cut short with an
     * ellipsis. Unset, it is as wide as it is, in the room the chip has.
     */
    width?: string | undefined;
}

/**
 * What a menu shows while closed, apart from the native look: an icon, a quiet word for what is
 * chosen, and what is. Only seen: a screen reader hears the menu's own name and value.
 */
export function PickerFace({ icon, prefix, shown, mono, width }: FaceProps) {
    return (
        <span className="picker-face" aria-hidden="true">
            {icon && (
                <svg className="picker-face-icon" viewBox="0 0 16 16" aria-hidden="true">
                    {icon}
                </svg>
            )}
            <span className="picker-prefix">{prefix}</span>
            <span
                className="picker-shown"
                data-mono={mono || undefined}
                data-fixed={width !== undefined || undefined}
                style={width === undefined ? undefined : { width }}
            >
                {shown}
            </span>
        </span>
    );
}
