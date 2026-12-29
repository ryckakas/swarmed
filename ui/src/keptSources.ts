import {
    commentsText,
    holdsWords,
    type KeptPlace,
    type KeptSent,
    type KeptWords,
    messageText,
    newText,
    placeName,
} from "./keptDrafts";
import { photosGone, useKept } from "./keptNotes";
import { type Sending, stillLookedFor, useLostMessages } from "./lostMessages";
import { useOnTheirWay } from "./onTheirWay";
import { expandTokens } from "./pastes";
import { type NewPlace, placeKey, startHeld } from "./phoneNew";
import { onceSent, type ReviewComment, withCommentsBack } from "./review";
import { type Draft, joined, NO_DRAFT } from "./sending";
import { useStore } from "./store";
import { useLeaving } from "./takeBack";

// What the page holds of text that the phone app is to keep, place by place (`keptDrafts.ts` has the
// form): what stands in a box, and what left it and is not settled yet.

/** What is kept at one place. */
export interface Source {
    /** What the text is written from: as long as each is the same, so is the text. */
    from: readonly unknown[];
    /** The text; `null` where there is nothing to keep after all. */
    write(): string | null;
}

/** All there is to keep now, by the places' names. */
export function sourcesNow(): Map<string, Source> {
    return new Map([...messages(), ...newWords(), ...comments()]);
}

type Placed = [string, Source];

/** The keys of all `records`, each once. */
function keysOf(...records: object[]): string[] {
    return [...new Set(records.flatMap((record) => Object.keys(record)))];
}

/** How many pictures are in `draft`, those that are being made with them. */
function photosIn({ images, making }: Draft): number {
    return images.length + (making?.length ?? 0);
}

function wordsOf(draft: Draft, gone = 0): KeptWords {
    const { text, files } = draft;
    return { text: expandTokens(text), files, photos: photosIn(draft) + gone };
}

function messages(): Placed[] {
    const { drafts } = useStore.getState();
    const going = useOnTheirWay.getState().messages;
    const [lost, leaving] = [useLostMessages.getState(), useLeaving.getState()];
    return keysOf(drafts, going, lost, leaving).flatMap((key): Placed[] => {
        const id = Number(key);
        const name = placeName({ kind: "message", sessionId: id });
        const looked = stillLookedFor(lost[id]);
        const [box, sent, out] = [drafts[id], going[id] ?? [], leaving[id] ?? []];
        const none = [looked, sent, out].every((list) => list.length === 0);
        if (none && !(box && holdsWords(box))) {
            return [];
        }
        const write = () => {
            const gone = photosGone(useKept.getState(), name, box);
            const notYet = sent.filter(({ sending }) => sending?.press === undefined);
            const all = notYet.reduceRight((now, { draft }) => joined(draft, now), box ?? NO_DRAFT);
            return messageText({
                ...wordsOf(all, gone),
                sent: [
                    ...sent.flatMap(({ draft, sending }) =>
                        sending?.press === undefined ? [] : [sentAs(draft, sending, false)],
                    ),
                    ...looked.map(({ back, sending }) => sentAs(back, sending, true)),
                ],
                leaving: out.map(({ id: message, text }) => ({ id: message, text })),
            });
        };
        return [[name, { from: [box, going[id], lost[id], leaving[id]], write }]];
    });
}

function sentAs(draft: Draft, { files, press, before, shown }: Sending, inBox: boolean): KeptSent {
    return { text: expandTokens(draft.text), files, press: press ?? null, before, shown, inBox };
}

function newWords(): Placed[] {
    const { newTaskDrafts, newSessionDrafts } = useStore.getState();
    return [
        ...Object.entries(newTaskDrafts).flatMap(([home, draft]) =>
            newAt({ kind: "new-task", project: home }, { home }, draft),
        ),
        ...Object.entries(newSessionDrafts).flatMap(([id, draft]) => {
            const taskId = Number(id);
            // By its task alone: its repository does not tell it from another.
            return newAt({ kind: "new-session", taskId }, { home: "", task: taskId }, draft);
        }),
    ];
}

function newAt(kept: KeptPlace, place: NewPlace, draft: Draft): Placed[] {
    if (!holdsWords(draft)) {
        return [];
    }
    const state = useStore.getState();
    const own = place.task === undefined;
    const issue = (own && state.newTaskIssues[place.home]) || null;
    const pull = (own && state.newTaskPulls[place.home]) || null;
    // Once it is known to have come to nothing, its words are as unsent as before.
    const asked = startHeld(state, place) ? useOnTheirWay.getState().starts[placeKey(place)] : null;
    const name = placeName(kept);
    const write = () => {
        const { press, name: task, before, words } = asked ?? {};
        return newText({
            ...wordsOf(draft, photosGone(useKept.getState(), name, draft)),
            issue,
            pull,
            start:
                press && words
                    ? {
                          press,
                          name: task ?? null,
                          before: [...(before ?? [])],
                          words: { text: expandTokens(words.text), files: words.files },
                      }
                    : null,
        });
    };
    return [[name, { from: [draft, issue, pull, asked], write }]];
}

function comments(): Placed[] {
    const { reviews } = useStore.getState();
    const going = useOnTheirWay.getState().comments;
    return keysOf(reviews, going).flatMap((key): Placed[] => {
        const taskId = Number(key);
        const [made, sent] = [reviews[taskId] ?? [], going[taskId] ?? []];
        if (made.length === 0 && sent.length === 0) {
            return [];
        }
        const write = () => commentsText(commentsKept(made, sent));
        const name = placeName({ kind: "comments", taskId });
        return [[name, { from: [reviews[taskId], going[taskId]], write }]];
    });
}

/** The comments `made` and not sent, and those that are on their way, each of them once. */
function commentsKept(
    made: ReviewComment[],
    going: ReturnType<typeof useOnTheirWay.getState>["comments"][number],
) {
    let rest = made;
    const sent = going.flatMap(({ comments: its, press, back }) => {
        if (press === undefined) {
            rest = withCommentsBack(rest, its);
            return [];
        }
        const others = back ? onceSent(rest, its) : rest;
        const those = back ? rest.filter((comment) => !others.includes(comment)) : its;
        rest = others;
        return those.length === 0 ? [] : [{ press, comments: those }];
    });
    return { comments: rest, sent };
}
