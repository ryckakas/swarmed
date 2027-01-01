import type { PageSays, ShareSaid } from "./bridgeMessages";
import type { AppShare, AppShares, SharedContent, Unsubscribe } from "./client";

// What other apps shared with the phone app, on the page's end of the bridge (`bridge.ts`). What the
// user is asked about it, and what is done with it, is `phone/share.ts`'s.
//
// - The app says `share` once, as the user sees the page, which may be before anybody listens here. So
//   what waits is kept until the page has answered it or the app says that it is gone.
// - Whoever takes a share hears of it in any case: its content, or nothing once it is gone, or once the
//   page itself put it off. A content that nobody waits for any more is passed over.
// - The images do not come over the bridge, which has room for text alone, but from an address at the
//   app's own door. Each is good once, and for this load of the page.

/** What the app answers for an image that nobody can read. Any other failure is of the door. */
const UNREAD = 422;

/** Who waits for what is in a share. */
interface Taking {
    id: number;
    done(content: SharedContent | null): void;
}

export class SharesOfApp implements AppShares {
    private waits: AppShare | null = null;
    private taking: Taking | null = null;
    private readonly listeners = new Set<(share: AppShare | null) => void>();

    constructor(
        private readonly say: (says: PageSays) => void,
        /** Loads an address of the page's own from the app. */
        private readonly load: (address: string) => Promise<Response>,
    ) {}

    heard(said: ShareSaid) {
        const { share: id } = said;
        switch (said.type) {
            case "share": {
                const { text: hasText, images, again } = said;
                this.now({ id, hasText, images, again });
                break;
            }
            case "share-content":
                this.answers(id, { text: said.text, images: said.images });
                break;
            case "share-gone":
                this.answers(id, null);
                if (this.waits?.id === id) {
                    this.now(null);
                }
                break;
        }
    }

    readonly onShare = (listener: (share: AppShare | null) => void): Unsubscribe => {
        this.listeners.add(listener);
        if (this.waits !== null) {
            listener(this.waits);
        }
        return () => void this.listeners.delete(listener);
    };

    readonly take = (id: number): Promise<SharedContent | null> =>
        new Promise((done) => {
            this.taking?.done(null);
            this.taking = { id, done };
            this.say({ type: "share-take", share: id });
        });

    readonly image = async (address: string): Promise<Blob | null> => {
        const answer = await this.load(address);
        if (answer.status === UNREAD) {
            return null;
        }
        if (!answer.ok) {
            throw new Error("The phone app gave no image.");
        }
        return answer.blob();
    };

    readonly placed = (id: number) => this.isOver("share-placed", id);

    readonly dropped = (id: number) => this.isOver("share-dropped", id);

    readonly later = (id: number) => this.isOver("share-later", id);

    private isOver(type: "share-placed" | "share-dropped" | "share-later", id: number) {
        this.answers(id, null);
        if (this.waits?.id === id) {
            this.waits = null;
        }
        this.say({ type, share: id });
    }

    private answers(id: number, content: SharedContent | null) {
        if (this.taking?.id === id) {
            this.taking.done(content);
            this.taking = null;
        }
    }

    private now(share: AppShare | null) {
        this.waits = share;
        for (const listener of this.listeners) {
            listener(share);
        }
    }
}
