/**
 * A placeholder for words still being read, drawn where they will stand: a rounded bar `width`
 * wide, in the text's own line, so a row of them is as tall as the row it stands for and the
 * words take its place without moving anything. It breathes while the read runs, as running work
 * does, and stands still where motion is reduced; the region it fills says it is busy
 * (`aria-busy`) and, in words, what it waits for. Screen readers skip the bar itself. A
 * `className` sizes it as what it stands for instead, such as `issue-state-icon skeleton-dot`.
 * `words` sizes it as words known before the read ends, unseen: a bar along each line they take
 * at whatever width, so text of as many lines takes its room exactly.
 */
export function Skeleton(props: { width?: string; className?: string; words?: string }) {
    const { width, className, words } = props;
    if (words !== undefined) {
        return (
            <span className="skeleton skeleton-words" aria-hidden="true">
                {words}
            </span>
        );
    }
    return (
        <span
            className={className === undefined ? "skeleton" : `skeleton ${className}`}
            style={width === undefined ? undefined : { width }}
            aria-hidden="true"
        />
    );
}
