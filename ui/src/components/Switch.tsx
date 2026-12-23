interface Props {
    /** What it turns on, read by screen readers; the words beside it say the same for the eye. */
    label: string;
    checked: boolean;
    onChange(checked: boolean): void;
    disabled?: boolean;
    /** Said under the pointer, as why it cannot be flipped while disabled. */
    title?: string | undefined;
}

/**
 * Something that is either on or off and takes effect at once, as a switch: a track with a knob
 * at the end of the state it is in. A button to the keyboard, so Space and Enter flip it, and a
 * switch to a screen reader. A choice that is only saved with a form's button stays a tick box.
 */
export function Switch({ label, checked, onChange, disabled, title }: Props) {
    return (
        <button
            type="button"
            role="switch"
            className="switch"
            aria-label={label}
            aria-checked={checked}
            disabled={disabled}
            title={title}
            onClick={() => onChange(!checked)}
        >
            <span className="switch-knob" aria-hidden="true" />
        </button>
    );
}
