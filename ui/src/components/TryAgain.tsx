interface Props {
    /** Whether a try is under way. */
    trying: boolean;
    onTry(): void;
}

/** Tries once more what did not get through, and says so while it does, as wide as before. */
export function TryAgain({ trying, onTry }: Props) {
    return (
        <button type="button" className="button try-again" data-trying={trying} onClick={onTry}>
            <span>Try again</span>
            <span>Trying…</span>
        </button>
    );
}
