import { LINK_UP, type LinkStanding, type RemoteLink } from "./api/client";

// How the link to the Mac stands on screen (`state.link`): as the link says it (`linkStanding.ts`),
// but up only once the tree was read over it by a read begun since it came up. What can be pressed
// goes by it, and nothing is to be pressed on what was true before the link was lost.
//
// The window can be drawn anew while it waits for that tree: it is each time the Mac serves other
// commands (`RemoteGate`), which it hears right as a new link comes up. What is on screen outlives
// that, and what follows the link does not. So the next one goes on from what the screen says, and
// waits for a tree of its own: it cannot know over which link one still under way was asked for.

/** How long after a read of the tree that failed over a link that is up it is read again. */
export const READ_AGAIN = 2000;

/** The part of the link this goes by. */
type Followed = Pick<RemoteLink, "standing" | "onStanding" | "retry">;

/** The reads of the tree, numbered as they are begun. */
interface TreeReads {
    /** The number of the last one begun. */
    last(): number;
    begin(): void;
}

/** Follows the link of a window elsewhere, and hands `show` how it stands there. */
export class LinkShown {
    /**
     * While the window waits for the tree, the last read begun before the link came up, or before
     * this one followed it.
     */
    private before: number | null = null;
    private timer: ReturnType<typeof setTimeout> | undefined;
    private readonly unheard: () => void;

    constructor(
        private readonly link: Followed,
        private readonly tree: TreeReads,
        /** What the screen says of the link, at first from before this one followed it. */
        private shown: LinkStanding,
        private readonly show: (standing: LinkStanding) => void,
    ) {
        this.unheard = link.onStanding(() => this.changed());
        this.changed();
    }

    /** Whether tree read `read`, just answered, is what the window waited for: it is up with it. */
    answered(read: number): boolean {
        if (this.before === null || read <= this.before) {
            return false;
        }
        this.before = null;
        this.shown = LINK_UP;
        clearTimeout(this.timer);
        return true;
    }

    /** Tree read `read` failed. If the link did not go down with it, it is read again in a while. */
    failed(read: number) {
        if (this.before !== null && read > this.before) {
            clearTimeout(this.timer);
            this.timer = setTimeout(() => this.tree.begin(), READ_AGAIN);
        }
    }

    /** Tries at once whatever the window waits for: the tree if the link is up, else the link. */
    retry() {
        if (this.before === null) {
            this.link.retry();
            return;
        }
        clearTimeout(this.timer);
        this.tree.begin();
    }

    stop() {
        this.unheard();
        clearTimeout(this.timer);
    }

    private changed() {
        const standing = this.link.standing();
        clearTimeout(this.timer);
        if (!standing.up) {
            this.before = null;
            this.say(standing);
        } else if (!this.shown.up) {
            this.awaitTree(this.shown);
        }
    }

    /** The link is up: the window is once the tree is read. A new link has it read by itself. */
    private awaitTree(shown: LinkStanding & { up: false }) {
        const before = this.tree.last();
        this.before = before;
        this.say({ ...shown, trying: true });
        queueMicrotask(() => {
            if (this.before === before && this.tree.last() === before) {
                this.tree.begin();
            }
        });
    }

    private say(standing: LinkStanding) {
        this.shown = standing;
        this.show(standing);
    }
}
