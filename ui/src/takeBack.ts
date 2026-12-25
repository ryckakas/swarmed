import type { Api } from "./api/client";
import type { QueuedMessage } from "./api/types";
import { typedAgain } from "./githubMentions";
import { splitAppContexts } from "./mcpApps";
import { tokensAgain } from "./pastes";
import { type Draft, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { splitFiles } from "./transcript";

// A message that waits its turn, taken back into the message box to write on it there: what the
// phone screens offer in place of the desktop's edit within the queue, where a box so small would
// stand between the on-screen keyboard and the one to write in.

/**
 * What the message box holds once `back` comes back to it: that first, as it was written first,
 * then what the user has written there since (`now`). Neither is ever lost for the other.
 */
export function joined(back: Draft, now: Draft): Draft {
    const text = [back.text, now.text].filter((part) => part.trim() !== "").join("\n\n");
    const others = now.files.filter((file) => !back.files.includes(file));
    return {
        text,
        files: [...back.files, ...others],
        images: [...back.images, ...now.images],
        drawing: now.drawing ?? back.drawing,
    };
}

/** Puts `back` into session `sessionId`'s message box, before what stands there. */
export function bringBack(sessionId: number, back: Draft) {
    const { drafts, editDraft } = useStore.getState();
    editDraft(sessionId, joined(back, drafts[sessionId] ?? NO_DRAFT));
}

/**
 * Takes waiting message `message` out of session `sessionId`'s queue and back into its message
 * box, with its files and what apps left for the agent with it. Held first, so that the queue
 * does not send it meanwhile: one that went already stays gone, and nothing comes back. It is in
 * the box before it leaves the queue, so that a connection lost in between never takes it.
 */
export async function takeBack(
    api: Pick<Api, "sessionQueueHold" | "sessionQueueEdit">,
    sessionId: number,
    message: QueuedMessage,
): Promise<void> {
    if (!(await api.sessionQueueHold(sessionId, message.id))) {
        return;
    }
    const { text, files } = splitFiles(message.text);
    const typed = typedAgain(text);
    const contexts = splitAppContexts(typed).contexts.map((context, at) => ({
        ...context,
        // Which call left it is not sent with it: a name of its own keeps it apart from the others.
        toolUseId: `queued-${message.id}-${at}`,
    }));
    const { putAppContextsBack, queueAnswer } = useStore.getState();
    bringBack(sessionId, { ...NO_DRAFT, text: tokensAgain(typed), files });
    putAppContextsBack(sessionId, contexts);
    await queueAnswer(sessionId, api.sessionQueueEdit(sessionId, message.id, "", []));
}
