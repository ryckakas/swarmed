import type { SideAnswer, SideTurn } from "./api/types";

// A side chat on a session (`/btw`, ⌘;): questions about the session asked of its agent beside
// the conversation, never in it (`side.rs` in the core). What the pane holds, by session, in
// memory only: closing it throws it away, and Keep makes it a fork. Pure, so it can be tested;
// the store keeps the chats and asks the core.

/** A question answered on the side, and who answered it: an agent, on a model (`null`: its default). */
export interface SideAnswered extends SideTurn {
    agent: string;
    model: string | null;
}

/** A session's side chat, as the pane beside its conversation shows it. */
export interface SideChat {
    /** The questions answered, oldest first. */
    turns: SideAnswered[];
    /** The question being answered now; one at a time. */
    asking: string | null;
    /** Why the last question had no answer, shown where its answer would be. */
    problem: string | null;
    /** What the pane's box holds and has not asked. */
    draft: string;
    /**
     * Whether Keep is making a fork of it now: nothing more is asked or kept meanwhile, as the
     * chat closes once the fork is made.
     */
    keeping: boolean;
    /**
     * Which opening of the pane this is: an answer is taken only by the chat it was asked in,
     * never by one opened again after that was closed.
     */
    opened: number;
}

/** The side chats by session. */
export type SideChats = Record<number, SideChat>;

/** A side chat opened now, with nothing asked yet. */
export function sideChatNew(opened: number): SideChat {
    return { turns: [], asking: null, problem: null, draft: "", opened, keeping: false };
}

/** `chats` with session `id`'s as `chat`. */
function withChat(chats: SideChats, id: number, chat: SideChat): SideChats {
    return { ...chats, [id]: chat };
}

/** `chats` with session `id`'s open: as it was if it is, else a new one, opened as `opened`. */
export function sideOpened(chats: SideChats, id: number, opened: number): SideChats {
    return chats[id] ? chats : withChat(chats, id, sideChatNew(opened));
}

/**
 * `chats` with `question` being asked in session `id`'s, which empties its box; unchanged when
 * there is none, it is asking already, it is being kept, or the question has no words.
 */
export function sideAsked(chats: SideChats, id: number, question: string): SideChats {
    const chat = chats[id];
    const words = question.trim();
    if (!chat || chat.asking !== null || chat.keeping || words === "") {
        return chats;
    }
    return withChat(chats, id, { ...chat, asking: words, problem: null, draft: "" });
}

/**
 * The chat an answer to what session `id`'s chat asks belongs in: only the one it was asked
 * in (`opened`), still asking. A chat closed meanwhile, or opened again, takes nothing.
 */
function askingIn(chats: SideChats, id: number, opened: number) {
    const chat = chats[id];
    const asking = chat?.opened === opened ? chat.asking : null;
    return chat && asking !== null ? { chat, asking } : null;
}

/** `chats` with the question session `id`'s chat `opened` asks answered as `said`. */
export function sideAnswered(
    chats: SideChats,
    id: number,
    opened: number,
    said: SideAnswer,
): SideChats {
    const held = askingIn(chats, id, opened);
    if (!held) {
        return chats;
    }
    const { answer, agent, model } = said;
    const turns = [...held.chat.turns, { question: held.asking, answer, agent, model }];
    return withChat(chats, id, { ...held.chat, turns, asking: null });
}

/**
 * `chats` with the question session `id`'s chat `opened` asks refused for `problem`: said where
 * its answer would be, and the question back in the box to ask again, unless something else
 * was typed there meanwhile.
 */
export function sideRefused(
    chats: SideChats,
    id: number,
    opened: number,
    problem: string,
): SideChats {
    const held = askingIn(chats, id, opened);
    if (!held) {
        return chats;
    }
    const draft = held.chat.draft === "" ? held.asking : held.chat.draft;
    return withChat(chats, id, { ...held.chat, asking: null, problem, draft });
}

/** `chats` with what session `id`'s box holds now `draft`; unchanged with no chat open. */
export function sideDrafted(chats: SideChats, id: number, draft: string): SideChats {
    const chat = chats[id];
    return chat ? withChat(chats, id, { ...chat, draft }) : chats;
}

/**
 * `chats` with session `id`'s chat `opened` being kept as a fork, or no longer when `keeping` is
 * false, as when making the fork failed; unchanged for a chat closed or opened again meanwhile.
 */
export function sideKeeping(
    chats: SideChats,
    id: number,
    opened: number,
    keeping: boolean,
): SideChats {
    const chat = chats[id];
    return chat?.opened === opened ? withChat(chats, id, { ...chat, keeping }) : chats;
}

/**
 * Whether a side chat can be kept as a fork: something was answered, nothing is asked, and it
 * is not being kept already, which would make a second fork.
 */
export function sideKeepable(chat: SideChat): boolean {
    return chat.turns.length > 0 && chat.asking === null && !chat.keeping;
}

/** The side chat's turns as the core takes them: what was asked and answered, and no more. */
export function sideTurnsSaid(turns: SideAnswered[]): SideTurn[] {
    return turns.map(({ question, answer }) => ({ question, answer }));
}

/** Whether closing a side chat would throw something away: an answer, a question, or words. */
export function sideLoses(chat: SideChat): boolean {
    return chat.turns.length > 0 || chat.asking !== null || chat.draft.trim() !== "";
}
