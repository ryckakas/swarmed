// What the Waiting tab lists, and how it stays put. Pure, so it can be tested.
//
// The rule above all: Allow never comes under a finger. So nothing on the tab moves by itself. The
// list is laid out once, in the inbox's order, and what is on it then keeps its place and its height
// whatever becomes of its session (`followed`): answered, closed or snoozed, it only says so. What
// begins to wait later joins at the very end. The list is put in order again only where the user
// asks for it or cannot have a finger on its way: as the tab is shown, as the page comes back into
// view, as they press "1 new", and while nothing is on it. It is drawn anew then (`List.round`), so
// that a request that stands where another stood takes no press in its first moment (`Request`).
//
// One exception, which moves nothing either: a request an architect decides in the user's place is
// put to it a moment after it was asked (`deciding.ts`), and was never the user's. Listed in that
// moment, it leaves again while nothing stands under it (`withoutPut`).

import type { AgentEvent, Project, Session } from "../api/types";
import { inSidebarOrder } from "../chats";
import { standing } from "../deciding";
import { errorSaid, type InboxItem, type InboxKind, inbox, type PlacedSession } from "../inbox";
import { openRequests, type RequestItem } from "../pending";
import { doneTasks, openTasks } from "../putAway";
import { snoozed } from "../snooze";
import { PLAN_TOOL, toItems } from "../transcript";
import { nestedSessions } from "../tree";
import type { Words } from "../wording";

/** One place in the list: a session, as it is now, or as it was last known once it is gone. */
export interface Entry extends PlacedSession {
    /**
     * What it was listed as, which it stays: a card that is answered in place, a card of a session
     * that failed, or a row. It alone decides how high the entry is (`Rooms`).
     */
    shape: InboxKind;
    /** Whether it came after the list was laid out, and so stands at its end, under "New". */
    joined: boolean;
    /** The `status_since` of its session as it was listed, which tells one wait from the next. */
    since: number | null;
    /** Whether its session is there to be answered, or was snoozed, closed or removed since. */
    there: "here" | "snoozed" | "gone";
}

/** The list as it stands on the screen. */
export interface List {
    /** How often it was laid out: a new number has it drawn anew. */
    round: number;
    entries: readonly Entry[];
}

/** The list laid out anew: what waits at `now`, in the inbox's order. */
export function laidOut(projects: Project[], now: number, round: number): List {
    return { round, entries: inbox(projects, now).map((item) => entryOf(item, false)) };
}

function entryOf({ session, project, task, kind }: InboxItem, joined: boolean): Entry {
    const since = session.status_since;
    return { session, project, task, shape: kind, joined, since, there: "here" };
}

/**
 * The list once the sessions are as `projects` has them at `now`: every entry where it was, saying
 * what became of its session, and what waits since at the end. The same list if nothing changed.
 * One with nothing on it is laid out anew, as there is nothing it could move.
 */
export function followed(list: List, projects: Project[], now: number): List {
    const waits = inbox(projects, now);
    if (list.entries.length === 0) {
        return waits.length === 0 ? list : laidOut(projects, now, list.round + 1);
    }
    const placed = placedSessions(projects);
    const kept = withoutPut(list.entries.map((entry) => asItIsNow(entry, placed, now)));
    const joining = waits.filter((item) => joins(list.entries, item));
    const same = kept.length === list.entries.length && kept.every(isAt(list.entries));
    if (joining.length === 0 && same) {
        return list;
    }
    return { ...list, entries: [...kept, ...joining.map((item) => entryOf(item, true))] };
}

/** Whether an entry is the very one that stands at its place in `entries`. */
function isAt(entries: readonly Entry[]) {
    return (entry: Entry, at: number) => entry === entries[at];
}

/** `entries` without those at the end whose request went to an architect as they were listed. */
function withoutPut(entries: Entry[]): Entry[] {
    const last = entries.findLastIndex((entry) => !wasPut(entry));
    return entries.slice(0, last + 1);
}

/** Whether `entry` was listed for the very request that its session's architect has now. */
function wasPut({ shape, since, session }: Entry): boolean {
    const put = session.status === "waiting" && standing(session) !== "waiting";
    return shape === "waiting" && put && session.status_since === since;
}

/**
 * Whether `item` gets an entry of its own beside those there are. A session that asks needs a card
 * with room for a request, which its row, or the card of its failure, does not have.
 */
function joins(entries: readonly Entry[], { session, kind }: InboxItem): boolean {
    const own = entries.filter((entry) => entry.session.id === session.id);
    return kind === "waiting" ? own.every((entry) => entry.shape !== kind) : own.length === 0;
}

/** Every session of a task that is not removed, by its id. */
function placedSessions(projects: Project[]): Map<number, PlacedSession> {
    const placed = projects.flatMap((project) =>
        project.tasks
            .filter((task) => !task.archived)
            .flatMap((task) =>
                task.sessions.map((session): [number, PlacedSession] => [
                    session.id,
                    { session, project: project.name, task: task.name },
                ]),
            ),
    );
    return new Map(placed);
}

/** `entry` with its session as it is now; the same entry if that changes nothing. */
function asItIsNow(entry: Entry, placed: Map<number, PlacedSession>, now: number): Entry {
    const found = placed.get(entry.session.id);
    const { session, project, task } = found ?? entry;
    const there = found === undefined ? "gone" : snoozed(session, now) ? "snoozed" : "here";
    const same =
        there === entry.there &&
        session === entry.session &&
        project === entry.project &&
        task === entry.task;
    return same ? entry : { ...entry, session, project, task, there };
}

/** How many of those that joined ask for something: what the head offers to put in order. */
export function askedSince(list: List): number {
    return list.entries.filter((entry) => entry.joined && asksOnItsCard(entry)).length;
}

/** Whether `entry` is the card its session's requests are answered on, and there are some. */
function asksOnItsCard({ shape, there, session }: Entry): boolean {
    return shape === "waiting" && there === "here" && standing(session) === "waiting";
}

/** How high an entry of each shape is, in pixels, whatever it holds. */
export type Rooms = Record<InboxKind, number>;

/**
 * The rooms, in lines as high as the text is large. A request's shows what is asked and its buttons
 * under it, which come to some 280 px at the usual size; a failure is said in a few lines; a row has
 * two.
 */
const ROOMS: Rooms = { waiting: 17.5, errored: 9.5, unread: 3.6 };

/** The least a row takes: a thumb's height, and what stands round its words. */
const ROW_LEAST = 56;

/**
 * The rooms for text `text` pixels large on a screen that shows `shown` pixels of the list: they
 * grow with the text, but none is higher than what shows of it, or its buttons and what they allow
 * could never be seen together.
 */
export function roomsFor(text: number, shown: number): Rooms {
    const room = (lines: number) => Math.round(Math.min(lines * text, shown));
    return {
        waiting: room(ROOMS.waiting),
        errored: room(ROOMS.errored),
        unread: Math.max(room(ROOMS.unread), ROW_LEAST),
    };
}

/** A list as it stands: how wide it is, how large its text, and how many pixels of it show. */
export interface Stands {
    width: number;
    text: number;
    shown: number;
}

/** The rooms of a list, with how it stood as they were worked out. */
export interface Fitted {
    by: Stands;
    rooms: Rooms;
}

/**
 * The rooms of a list that stands as `now` says: those it `had`, unless it got wider or narrower or
 * its text another size since. One that only shows less keeps them.
 */
export function fitted(had: Fitted | null, now: Stands): Fitted {
    if (had?.by.width === now.width && had.by.text === now.text) {
        return had;
    }
    return { by: now, rooms: roomsFor(now.text, now.shown) };
}

/** What is known of a session's conversation (`useAsked`). */
export type Asked =
    | { state: "reading" }
    /** It could not be read. */
    | { state: "failed" }
    | { state: "read"; events: AgentEvent[] };

/**
 * When a card needs its session's conversation: `first` for one that asks, `later` for one that
 * says how its session stopped, and `null` for any that says all it has to without.
 */
export function readsWhen(entry: Entry): "first" | "later" | null {
    if (entry.shape === "unread" || entry.there !== "here") {
        return null;
    }
    if (entry.session.status === "errored") {
        return "later";
    }
    return asksOnItsCard(entry) && !entry.session.interactive ? "first" : null;
}

/**
 * What a card shows in its room. `also` names what else is open in the conversation and answered
 * there alone. A proposed change can be past answering, as after Swarmed was started again, so
 * nothing says that the session waits for it.
 */
export type CardShows =
    /** What is answered on the card itself. */
    | { kind: "requests"; requests: RequestItem[]; also: string[] }
    /** A plan, whose text only the conversation has: approving it takes having read it. */
    | { kind: "plan"; also: string[] }
    /** It asks for something that what was read of its conversation does not have. */
    | { kind: "conversation"; also: string[] }
    /** An interactive helper, which waits in its terminal. */
    | { kind: "terminal" }
    /** How the session stopped; `null` where its conversation does not say. */
    | { kind: "stopped"; said: string | null }
    | { kind: "reading" }
    | { kind: "unreadable" }
    /** It asks for nothing any more, and did as this card was made. */
    | { kind: "answered" }
    /** It failed as this card was made, and does something else now. */
    | { kind: "went-on" }
    /** It failed as this card was made, and asks now, on a card of its own further down. */
    | { kind: "asks-below" }
    | { kind: "snoozed" }
    | { kind: "gone" };

/** What the card of `entry` shows, by what is known of its session's conversation. */
export function cardShows(entry: Entry, asked: Asked): CardShows {
    if (entry.there !== "here") {
        return { kind: entry.there };
    }
    const status = standing(entry.session);
    if (status === "errored") {
        return known(asked, (events) => ({
            kind: "stopped",
            said: errorSaid(events)?.all ?? null,
        }));
    }
    if (status !== "waiting") {
        return { kind: entry.shape === "errored" ? "went-on" : "answered" };
    }
    if (entry.shape !== "waiting") {
        return { kind: "asks-below" };
    }
    return entry.session.interactive ? { kind: "terminal" } : known(asked, requestsIn);
}

/** What `shown` makes of the conversation, once it is read. */
function known(asked: Asked, shown: (events: AgentEvent[]) => CardShows): CardShows {
    switch (asked.state) {
        case "reading":
            return { kind: "reading" };
        case "failed":
            return { kind: "unreadable" };
        case "read":
            return shown(asked.events);
    }
}

/** What of a conversation's open requests a card shows. */
function requestsIn(events: AgentEvent[]): CardShows {
    const open = openRequests(toItems(events));
    const requests = open.filter(answeredOnCard);
    if (requests.length > 0) {
        return { kind: "requests", requests, also: open.flatMap(inConversation) };
    }
    const also = open.filter((item) => !isPlan(item)).flatMap(inConversation);
    return { kind: open.some(isPlan) ? "plan" : "conversation", also };
}

/** What an open request is called on a card that does not have it. */
function inConversation(item: RequestItem): string[] {
    switch (item.kind) {
        case "proposal":
            return ["a proposed change"];
        case "asked":
            return [`the choices of /${item.command}`];
        default:
            return isPlan(item) ? ["a plan"] : [];
    }
}

/**
 * Whether a request is answered on a card: a tool's permission, an agent's questions and a new
 * site. Never a plan. A proposed change of the settings and a command's choices belong to the
 * conversation they came up in, and leave no session waiting.
 */
function answeredOnCard(item: RequestItem): boolean {
    return item.kind === "site" || (item.kind === "permission" && !isPlan(item));
}

function isPlan(item: RequestItem): boolean {
    return item.kind === "permission" && item.toolName === PLAN_TOOL;
}

/**
 * What a card says in words in place of what it asked, once there is nothing to do on it; `null`
 * while there is.
 */
export function settledSaid(shows: CardShows, words: Words, until: string): string | null {
    switch (shows.kind) {
        case "answered":
            return "It no longer waits for you.";
        case "went-on":
            return "It went on.";
        case "asks-below":
            return "It asks something now, on a card further down.";
        case "snoozed":
            return `Snoozed until ${until}.`;
        case "gone":
            return `This ${words.session} is no longer open.`;
        default:
            return null;
    }
}

/** How many sessions ask for something at `now`: the number on the tab. Snoozed ones do not. */
export function askCount(projects: Project[], now: number): number {
    return inbox(projects, now).filter((item) => item.kind === "waiting").length;
}

/** The session a conversation leads to next, and how many wait beside its own. */
export interface NextWaiting {
    session: Session;
    waiting: number;
}

/**
 * The next session that asks for something after session `from`, in the order the sidebar lists them
 * and round to the first; `null` while no other does.
 */
export function nextWaiting(projects: Project[], now: number, from: number): NextWaiting | null {
    const waits = new Set(
        inbox(projects, now)
            .filter((item) => item.kind === "waiting" && item.session.id !== from)
            .map((item) => item.session.id),
    );
    const listed = inSidebarOrder(projects)
        .flatMap((place) => [...openTasks(place), ...doneTasks(place)])
        .flatMap((task) => nestedSessions(task.sessions).map(({ session }) => session));
    const after = listed.findIndex((session) => session.id === from) + 1;
    const round = [...listed.slice(after), ...listed.slice(0, after)];
    const session = round.find((one) => waits.has(one.id));
    return session === undefined ? null : { session, waiting: waits.size };
}
