import type { AppShare, AppShares, SharedContent } from "./client";

// What another app shared, in the sample inside the phone app (`mockApp.ts`): a text and two images,
// which this browser draws. `shareAgain()` in the console has it wait again, as a share does that was
// put off or that may be somewhere already, and `shareLeft()` says what became of it.

const TEXT = "The checkout counts the tax twice, see https://shop.example/orders/1042?tab=tax#sum";

/** What waits here: the last image is one that nobody can read where it is `broken`. */
const ADDRESSES = ["/share/sample1", "/share/sample2"];

/** A picture as wide as a phone's screen, in one colour with a lighter stripe. */
function picture(hue: number): Promise<Blob | null> {
    const canvas = document.createElement("canvas");
    canvas.width = 1080;
    canvas.height = 720;
    const pen = canvas.getContext("2d");
    if (pen !== null) {
        pen.fillStyle = `hsl(${hue} 45% 40%)`;
        pen.fillRect(0, 0, canvas.width, canvas.height);
        pen.fillStyle = `hsl(${hue} 55% 70%)`;
        pen.fillRect(120, 120, 840, 160);
    }
    return new Promise((done) => canvas.toBlob(done, "image/jpeg", 0.85));
}

export class MockShares implements AppShares {
    private waits: AppShare | null;
    private left = "waits";
    private readonly listeners = new Set<(share: AppShare | null) => void>();

    /** With nothing shared, or with one share, of which an image may be `broken`. */
    constructor(
        shared = false,
        private readonly broken = false,
    ) {
        this.waits = shared ? { id: 1, hasText: true, images: 2, again: false } : null;
    }

    onShare = (listener: (share: AppShare | null) => void) => {
        this.listeners.add(listener);
        if (this.waits !== null) {
            listener(this.waits);
        }
        return () => void this.listeners.delete(listener);
    };

    take = async (): Promise<SharedContent | null> => ({ text: TEXT, images: ADDRESSES });

    image = (address: string): Promise<Blob | null> => {
        const at = ADDRESSES.indexOf(address);
        return this.broken && at > 0 ? Promise.resolve(null) : picture(190 + 90 * at);
    };

    placed = () => this.became("placed");

    dropped = () => this.became("dropped");

    later = () => this.became("waits");

    shareAgain = () => {
        this.waits = { id: (this.waits?.id ?? 1) + 1, hasText: true, images: 2, again: true };
        for (const listener of this.listeners) {
            listener(this.waits);
        }
    };

    shareLeft = () => this.left;

    private became(left: string) {
        this.left = left;
    }
}
