// How much room the numbers of an ordered list in what an agent or anyone wrote need. A list's
// numbers stand outside its items, so a number wider than the room left for it would be cut at
// the reply's edge ("l9." for 19). Pure, so it can be tested; `Markdown.tsx` draws the list.

/**
 * How many characters the widest number of an ordered list takes: its last number's, or its
 * first's where that is wider, as a negative start can be; 1 at least, for an empty list.
 */
export function markerDigits(start: number, count: number): number {
    const last = start + Math.max(count, 1) - 1;
    return Math.max(String(start).length, String(last).length, 1);
}
