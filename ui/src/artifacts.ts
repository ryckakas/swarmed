// The claude.ai artifacts a session worked with, read from its events, for its header to offer
// to open (#614). Pure, so it can be tested.
//
// The core says each as an `artifact` event after the call that read, published or opened it
// (`agent/claude/artifacts.rs`), and records it, so a conversation read back offers what one
// watched live did. Each artifact is offered once, at the place of its latest use, the latest
// first: an artifact published again is the same one, under its newest title.

import type { AgentEvent } from "./api/types";

/** An artifact the session worked with. */
export interface ArtifactLink {
    /** Where it opens. */
    url: string;
    /** Its title, where the agent said one. */
    title: string | null;
}

/** The session's artifacts, the latest used first; none for a session that used none. */
export function artifactsOf(events: readonly AgentEvent[]): ArtifactLink[] {
    const byArtifact = new Map<string, ArtifactLink>();
    for (const event of events) {
        const used = usedIn(event);
        if (used === null) {
            continue;
        }
        const key = artifactKey(used.url);
        const before = byArtifact.get(key);
        // Taken out and put back, so that the map's order is the order of latest use.
        byArtifact.delete(key);
        byArtifact.set(key, before ? merged(before, used) : used);
    }
    return [...byArtifact.values()].reverse();
}

/** The artifact an event says the session used, its sub-agents included; `null` for none. */
function usedIn(event: AgentEvent): ArtifactLink | null {
    const own = event.type === "sub" ? event.event : event;
    return own.type === "artifact" ? { url: own.url, title: own.title } : null;
}

/**
 * What tells one artifact from another: its link without a query or a fragment, since a read
 * gives the link with the share key it was handed and a publish gives it without. The same
 * artifact under claude.ai's other form of link (`/code/artifact/` and its uuid) is another:
 * nothing in the events maps one onto the other.
 */
function artifactKey(url: string): string {
    return url.split(/[?#]/, 1)[0] ?? url;
}

/**
 * Two uses of one artifact as one: the newest title said, and a link with a share key kept
 * over one without, as the key opens it for whoever was given it.
 */
function merged(before: ArtifactLink, now: ArtifactLink): ArtifactLink {
    const shared = (link: ArtifactLink) => link.url.includes("?");
    return {
        url: shared(before) && !shared(now) ? before.url : now.url,
        title: now.title ?? before.title,
    };
}

/** What the header calls an artifact: its title, or where it opens if it has none. */
export function artifactName(artifact: ArtifactLink): string {
    return artifact.title ?? artifact.url;
}
