import { useLayoutEffect, useState } from "react";
import { answerRequest, type RequestAnswer } from "../actions";
import { AnswerGone, AnswerLost } from "../api/client";
import { type AnswerGoing, holdsRequest } from "../pending";
import { useStore } from "../store";
import { useCovered, useTouch } from "./touch";

/**
 * The requests that are drawn with nothing over them, by session and request, once for each place.
 * Only what is drawn knows it, so no store has it (as in `phone/inFront.ts`).
 */
const inSight: string[] = [];

/**
 * How a request is answered where it stands: `answer` sends what was chosen, and `sent` is that
 * from the press on, so that the button shows it was taken and none can be pressed again. In a
 * browser elsewhere that holds wherever else the request is drawn, too, and `sought` says that its
 * answer was lost and the Mac is being asked what came of it. The request goes once the app
 * confirms it; a refusal is said and puts the buttons back.
 */
export function useAnswer<Choice extends AnswerGoing["pressed"]>(
    sessionId: number,
    requestId: string,
) {
    const report = useStore((state) => state.report);
    const touch = useTouch();
    const covered = useCovered();
    const going = useStore((state) => state.answersGoing[sessionId]?.[requestId]);
    const [own, setOwn] = useState<Choice | null>(null);
    const name = `${sessionId}/${requestId}`;
    useLayoutEffect(() => {
        if (covered) {
            return;
        }
        inSight.push(name);
        return () => void inSight.splice(inSight.indexOf(name), 1);
    }, [covered, name]);
    const answer = (choice: Choice, as: RequestAnswer) => {
        const { answersGoing } = useStore.getState();
        // Pressed twice before it was drawn off, the second is nothing to show.
        if (holdsRequest(answersGoing[sessionId]?.[requestId])) {
            return;
        }
        setOwn(choice);
        answerRequest(sessionId, requestId, as, choice).catch((error: unknown) => {
            setOwn(null);
            // Under a finger the request says it itself (`Request`), and nothing moves. It can take
            // a minute to know, so where the request is out of sight by then it is said there.
            if (!(touch && inSight.includes(name) && isSaidThere(sessionId, requestId, error))) {
                report(error);
            }
        });
    };
    const sent = own ?? (holdsRequest(going) ? (going.pressed as Choice) : null);
    return { sent, sought: going?.is === "sought", answer };
}

/** Whether the request itself says what came of its answer, which failed with `error`. */
function isSaidThere(sessionId: number, requestId: string, error: unknown): boolean {
    const { answersGoing } = useStore.getState();
    const going = answersGoing[sessionId]?.[requestId];
    const lost = error instanceof AnswerLost || error instanceof AnswerGone;
    return lost || going?.is === "not_done";
}
