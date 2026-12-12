import type { SideTurn } from "./api/types";

// A side chat on a session (`/btw`, ⌘;): questions about the session asked of its agent beside
// the conversation, never in it (`side.rs` in the core). What the pane holds, by session, in
// memory only: closing it throws it away, and Keep makes it a fork. Pure, so it can be tested;
// the store keeps the chats and asks the core.

/** A session's side chat, as the pane beside its conversation shows it. */
export interface SideChat {
    /** The questions answered, oldest first. */
    turns: SideTurn[];
    /** The question being answered now; one at a time. */
    asking: string | null;
    /** Why the last question had no answer, shown where its answer would be. */
    problem: string | null;
    /** What the pane's box holds and has not asked. */
    draft: string;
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
    return { turns: [], asking: null, problem: null, draft: "", opened };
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
 * there is none, it is asking already, or the question has no words.
 */
export function sideAsked(chats: SideChats, id: number, question: string): SideChats {
    const chat = chats[id];
    const words = question.trim();
    if (!chat || chat.asking !== null || words === "") {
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

/** `chats` with the question session `id`'s chat `opened` asks answered with `answer`. */
export function sideAnswered(
    chats: SideChats,
    id: number,
    opened: number,
    answer: string,
): SideChats {
    const held = askingIn(chats, id, opened);
    if (!held) {
        return chats;
    }
    const turns = [...held.chat.turns, { question: held.asking, answer }];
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

/** Whether a side chat can be kept as a fork: something was answered, and nothing is asked. */
export function sideKeepable(chat: SideChat): boolean {
    return chat.turns.length > 0 && chat.asking === null;
}

/** Whether closing a side chat would throw something away: an answer, a question, or words. */
export function sideLoses(chat: SideChat): boolean {
    return chat.turns.length > 0 || chat.asking !== null || chat.draft.trim() !== "";
}
