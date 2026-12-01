/**
 * A thin bar that says work goes on: filled as far as it has come (`share`, from 0 to 1), or
 * moving to and fro while there is no telling how far it is (`null`). Filled, it moves only as
 * the share does: what stands beside it says the work goes on meanwhile.
 */
export function ProgressBar({ label, share }: { label: string; share: number | null }) {
    const measured = share !== null;
    return (
        <div
            className="usage-refresh"
            role="progressbar"
            aria-label={label}
            aria-valuemin={measured ? 0 : undefined}
            aria-valuemax={measured ? 100 : undefined}
            aria-valuenow={measured ? Math.round(share * 100) : undefined}
            data-measured={measured}
        >
            <span
                className="usage-refresh-fill"
                style={measured ? { width: `${share * 100}%` } : undefined}
            />
        </div>
    );
}
