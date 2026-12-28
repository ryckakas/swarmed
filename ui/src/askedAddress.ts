// The address that a view or an app asks to have opened, as the user is asked about it and as it is
// opened. Pure, so it can be tested.
//
// Whoever wrote the view or the app chose the address, and it can be written to look like another
// one: by what stands before an `@`, or by a start so long that nobody sees where it goes. So the
// host is told apart from the rest, by the browser's own reading and never by one of ours, and what
// is shown is what is opened: the address as it was read, not as it was written.
//
// The page round a view opened in the browser reads one the same way (`views/opened.html` in the
// core). It is a file of its own and can import nothing, so one table of cases holds the two
// together (`askedAddressCases.ts`): a rule that changes here changes there too.

/** An address to ask the user about. */
export interface AskedAddress {
    /** Whose it is, with the port if it names one; empty for mail, which goes to no host. */
    host: string;
    /** The whole of it. */
    whole: string;
}

/** No name that can be looked up is longer, and one without end would leave no room for the rest. */
const LONGEST_HOST = 253;

/**
 * `address` as the browser reads it, if it is a web or mail address. Anything else is not opened, a
 * file or another program's own scheme as little as what is no address: it was written by an agent
 * or a third party and may be anything.
 */
export function askedAddress(address: unknown): AskedAddress | null {
    if (typeof address !== "string" || !/^(?:https?:\/\/|mailto:)\S/i.test(address)) {
        return null;
    }
    try {
        const url = new URL(address);
        // Mail goes to none, whatever is written where one would stand.
        const host = url.protocol === "mailto:" ? "" : url.host;
        return url.hostname.length > LONGEST_HOST ? null : { host, whole: url.href };
    } catch {
        return null;
    }
}
