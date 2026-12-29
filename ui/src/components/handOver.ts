import { sendOrQueue } from "../actions";
import { api } from "../api";
import { AnswerGone, AnswerLost, type NamedPress, NotSent } from "../api/client";
import type { SlashCommand } from "../api/types";
import { noteCommandSent } from "../commandSent";
import { elementsIn } from "../elements";
import { githubOf } from "../githubMentions";
import {
    messageFoundOut,
    messageLost,
    messageSought,
    type Sending,
    sendingOf,
} from "../lostMessages";
import { type AppContext, withAppContexts } from "../mcpApps";
import { mentionedIn } from "../mentions";
import { marked, messageGoes } from "../onTheirWay";
import { expandTokens, forgetTokens } from "../pastes";
import type { PlanRevision } from "../pending";
import { scrollKey } from "../scrollSpot";
import { type Draft, filesWith, NO_DRAFT } from "../sending";
import { goesAtOnce } from "../slash";
import { useStore } from "../store";
import { bringBack } from "../takeBack";

// How what stands in a session's message box is handed over, and how it comes back where that
// fails: for the box itself (`useMessageBox.ts`), and for the phone screens' New, whose words go
// through the box of the session they started (`phone/New.tsx`).

/** What of a message box says how its message goes. */
export interface Handing {
    /** Whether the box is the phone screens', which brings back what fails beside what is typed. */
    touch: boolean;
    /** The commands and skills a message can start with. */
    commands: SlashCommand[];
    /** The repository whose pull requests and issues it can name; a chat has none. */
    repository: string | undefined;
    /** Goes ahead of what waits, and stops the turn under way. */
    now?: boolean;
    /** The plan that waits, which it is feedback on. */
    revision?: PlanRevision | undefined;
}

/**
 * Sends `draft`, which stood in session `id`'s message box, or queues it while the agent is busy,
 * and empties the box. One that did not go comes back into it, and that is said. On the phone
 * screens it is back as soon as its answer was lost, while the Mac is asked what came of it: that
 * can take a minute, in which nobody would know where it is. Settled once it is handed over or back
 * for good; never rejects.
 */
export function handOver(id: number, draft: Draft, how: Handing): Promise<void> {
    const { touch, commands, repository, now = false, revision } = how;
    const { text } = draft;
    const { editDraft, askLatest } = useStore.getState();
    let unsent: Draft = draft;
    // Once it is handed over: a picture that could not be kept leaves the message unsent.
    let sending: Sending | undefined;
    let isBack = false;
    const going = messageGoes(id, draft);
    editDraft(id, NO_DRAFT);
    // Sent at once or queued, the message and its reply are at the latest: the transcript
    // goes there, wherever the user had scrolled. A queued one going in later does not.
    askLatest(scrollKey(id));
    // What was pasted large or quoted goes out in full, in place of the token for it.
    // Messages wait their turn unless explicitly sent now or as feedback on a pending plan.
    const typed = expandTokens(text.trim());
    // The sessions, pull requests and issues its tokens name, as typed: not a token that is
    // only words of a paste.
    const sessions = mentionedIn(text);
    const github = githubOf(text, repository);
    const elements = elementsIn(text);
    const atOnce = goesAtOnce(typed, { ...draft, sessions, github, elements }, commands);
    if (atOnce) {
        noteCommandSent(id);
    }
    const contexts = appContextsFor(id, typed);
    const message = withAppContexts(typed, contexts);
    const sought = () => {
        if (touch && sending) {
            isBack = true;
            messageSought(id, { sending, back: unsent, contexts });
            going.over();
        }
    };
    const named = (press: NamedPress) => {
        if (sending) {
            sending = { ...sending, press: marked(press) };
            going.now({ sending });
        }
    };
    // Pasted images are kept as the session's files first, and go as their paths.
    return (
        filesWith(api, id, draft)
            .then((attached) => {
                // Kept now: a message that comes back has them as files, not to be kept twice.
                unsent = { ...draft, files: attached, images: [] };
                going.now({ draft: unsent });
                const points = { files: attached, sessions, github, elements };
                sending = sendingOf(id, message, attached, !atOnce);
                return sendOrQueue(id, message, points, { atOnce, now, revision, sought, named });
            })
            // Pastes and quotes are only forgotten once they are sent: a message that comes
            // back still has their tokens in it.
            .then(() => {
                if (isBack) {
                    messageFoundOut(api, id, unsent, "there");
                } else {
                    going.over();
                    forgetTokens(unsent.text);
                }
            })
            .catch((error: unknown) => {
                if (isBack) {
                    staysBack(id, unsent, error);
                } else {
                    comesBack(touch, id, { draft: unsent, contexts, sending }, error);
                    going.over();
                }
            })
    );
}

/** A message that did not go, or that the Mac did not say whether it got. */
interface Unsent {
    draft: Draft;
    contexts: AppContext[];
    /** What was handed over, if it came to that. */
    sending: Sending | undefined;
}

/** Said of a message whose pictures the Mac may have: without a word on them it never goes. */
const PICTURES_LOST = "Not sent: the Mac did not say whether it got the pictures.";

/** What `error` says came of a message that was handed over. */
function cameOf(error: unknown): "not_done" | "refused" | "unknown" | "got" {
    if (error instanceof AnswerGone) {
        return "got";
    }
    if (error instanceof AnswerLost) {
        return "unknown";
    }
    return error instanceof NotSent ? "not_done" : "refused";
}

/** Puts a message that failed with `error` back into its box (`useMessageBox`), and says so. */
function comesBack(touch: boolean, id: number, unsent: Unsent, error: unknown) {
    const { draft, contexts, sending } = unsent;
    const came = cameOf(error);
    if (touch && sending && (came === "unknown" || came === "got")) {
        messageLost(api, id, { sending, back: draft, contexts }, came === "got");
        return;
    }
    const { report, putDraftBack, putAppContextsBack } = useStore.getState();
    report(came === "unknown" && sending === undefined ? new NotSent(PICTURES_LOST) : error);
    // Into this session's box, even if another session is on screen by now. In a browser elsewhere
    // it can take a minute to come back, and is not lost for what was typed in that time.
    (touch || api.remote ? bringBack : putDraftBack)(id, draft);
    putAppContextsBack(id, contexts);
}

/**
 * What came of a message that is `back` in its box already: it did not go, for `error`, or that is
 * still not known. The box says which, but for a refusal, whose words are the Mac's own.
 */
export function staysBack(id: number, back: Draft, error: unknown) {
    const came = cameOf(error);
    const stands = messageFoundOut(api, id, back, came);
    const { report, selectedSessionId } = useStore.getState();
    // Where that box is not in sight, that the message did not go is said where the user is.
    if (stands && (came === "refused" || (came === "not_done" && selectedSessionId !== id))) {
        report(error);
    }
}

/**
 * What apps left for session `id`'s agent, taken to go with a message: never with a command,
 * which would take it for words of its own.
 */
function appContextsFor(id: number, typed: string): AppContext[] {
    return typed.startsWith("/") ? [] : useStore.getState().takeAppContexts(id);
}
