/**
 * A placeholder for words still being read, drawn where they will stand: a rounded bar `width`
 * wide, in the text's own line, so a row of them is as tall as the row it stands for and the
 * words take its place without moving anything. It breathes while the read runs, as running work
 * does, and stands still where motion is reduced; the region it fills says it is busy
 * (`aria-busy`) and, in words, what it waits for. Screen readers skip the bar itself. A
 * `className` sizes it as what it stands for instead, such as `issue-state-icon skeleton-dot`.
 */
export function Skeleton({ width, className }: { width?: string; className?: string }) {
    return (
        <span
            className={className === undefined ? "skeleton" : `skeleton ${className}`}
            style={width === undefined ? undefined : { width }}
            aria-hidden="true"
        />
    );
}
