/**
 * Calls `moved` each time `box` stands elsewhere on the screen than it did a frame ago, until what
 * this gives is called. Nothing tells a page of that: a scroll can move a part, what grows above it,
 * or a frame in the page. So its place is looked at before each frame is drawn.
 */
export function whenMoved(box: Element, moved: () => void): () => void {
    const place = () => {
        const { x, y, width, height } = box.getBoundingClientRect();
        return [x, y, width, height].join(" ");
    };
    let before = place();
    const look = () => {
        const now = place();
        if (now !== before) {
            before = now;
            moved();
        }
        next = requestAnimationFrame(look);
    };
    let next = requestAnimationFrame(look);
    return () => cancelAnimationFrame(next);
}
