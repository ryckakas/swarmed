// The page's stylesheets that could not be loaded. Vite, which adds the stylesheet of a part loaded
// on demand, takes one that failed for loaded from then on: a part loaded again would come without
// its styles. So they are loaded again here before the part is (`onDemand.ts`).
//
// One that failed is known by its `error` event alone: browsers differ in what its `sheet` then is,
// and Chrome gives it an empty one.

/** What is used of the page. */
export type StyledPage = Pick<Document, "addEventListener">;

/** Whether `target`, where something failed to load, is a stylesheet of the page. */
function isStylesheet(target: EventTarget | null): target is HTMLLinkElement {
    return target !== null && "rel" in target && target.rel === "stylesheet";
}

/** Puts a new link in the place of `failed`, and resolves once its stylesheet is loaded. */
function loadedAnew(failed: HTMLLinkElement): Promise<void> {
    return new Promise((done, fail) => {
        const link = failed.cloneNode() as HTMLLinkElement;
        link.addEventListener("load", () => done());
        link.addEventListener("error", () => fail(new Error(`${link.href} could not be loaded`)));
        // In its place, as a later stylesheet draws over an earlier one.
        failed.replaceWith(link);
    });
}

export class FailedStyles {
    private readonly failed = new Set<HTMLLinkElement>();
    private under: Promise<void> | null = null;

    constructor(page: StyledPage) {
        // On the way down to the link: the event does not come up from it.
        const note = ({ target }: Event) => {
            if (isStylesheet(target)) {
                this.failed.add(target);
            }
        };
        page.addEventListener("error", note, true);
    }

    /**
     * Loads every stylesheet that failed again. Rejects if one fails once more; it is then known as
     * failed as before. Whoever asks meanwhile waits for the same.
     */
    loadAgain(): Promise<void> {
        this.under ??= this.loadAll().finally(() => {
            this.under = null;
        });
        return this.under;
    }

    private async loadAll(): Promise<void> {
        // One that was taken out of the page meanwhile would never say that it is loaded.
        const links = [...this.failed].filter((link) => link.isConnected);
        this.failed.clear();
        await Promise.all(links.map(loadedAnew));
    }
}

/** Those of this page; none where there is no page, as in tests. */
export const failedStyles =
    typeof document === "undefined"
        ? { loadAgain: () => Promise.resolve() }
        : new FailedStyles(document);
