// What a window reads once, as it connects: the settings, the user's layout and stylesheet, the
// kept prompts and the like. Everything else is read again with each link to the Mac (`reloaded` in
// `store.ts`), and these are not, since the Mac says when they change. So a window elsewhere whose
// link was lost in the middle of them would stay without the rest for as long as it is open.
//
// - Each is known by a name and stands by itself: under way, failed or read. As the link comes up
//   the ones that failed go again, and no other: one that is under way still has its answer coming.
// - An answer can also fail to come long after the link is back, where the ask went out over the one
//   that was lost. That one goes again at once, as nothing else would bring it. It does so only where
//   the link came up since it was asked, so that a read which always fails does not go round.
// - A read asked for again, as the Mac said that it changed, stands as the last ask of it does: an
//   answer to an older one may hold what was there before the change.

/** One ask of a read. */
interface Ask {
    /** Whether the link came up since it was asked. */
    upSince: boolean;
}

/** The reads a window makes once, by their names, for as long as it is connected. */
export class FirstReads<Name extends string> {
    /** The last ask of each read that is under way. */
    private readonly underWay = new Map<Name, Ask>();
    private readonly failed = new Set<Name>();

    constructor(
        /** Reads and keeps what goes by each name. Rejects where that failed. */
        private readonly reads: Readonly<Record<Name, () => Promise<void>>>,
        /** Told why a read failed that does not go again at once. */
        private readonly report: (why: unknown) => void,
    ) {}

    /** Reads what goes by `names`, also where it was read before. */
    begin(names: Iterable<Name>) {
        for (const name of names) {
            void this.ask(name);
        }
    }

    /** The link to the Mac is up again: what failed goes again. */
    linkCameUp() {
        for (const ask of this.underWay.values()) {
            ask.upSince = true;
        }
        this.begin([...this.failed]);
    }

    private async ask(name: Name): Promise<void> {
        const ask: Ask = { upSince: false };
        this.underWay.set(name, ask);
        this.failed.delete(name);
        try {
            await this.reads[name]();
            this.isOver(name, ask);
        } catch (why) {
            this.failedWith(name, ask, why);
        }
    }

    /** Whether `ask`, which is over, was the last one of its read. */
    private isOver(name: Name, ask: Ask): boolean {
        return this.underWay.get(name) === ask && this.underWay.delete(name);
    }

    private failedWith(name: Name, ask: Ask, why: unknown) {
        if (!this.isOver(name, ask)) {
            return;
        }
        if (ask.upSince) {
            void this.ask(name);
        } else {
            this.failed.add(name);
            this.report(why);
        }
    }
}
