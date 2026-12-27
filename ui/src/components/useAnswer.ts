import { useState } from "react";
import { answerRequest, type RequestAnswer } from "../actions";
import { AnswerLost } from "../api/client";
import type { AnswerGoing } from "../pending";
import { useStore } from "../store";
import { useTouch } from "./touch";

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
    const going = useStore((state) => state.answersGoing[sessionId]?.[requestId]);
    const [own, setOwn] = useState<Choice | null>(null);
    const answer = (choice: Choice, as: RequestAnswer) => {
        // Pressed twice before it was drawn off, the second is nothing to show.
        if (useStore.getState().answersGoing[sessionId]?.[requestId] !== undefined) {
            return;
        }
        setOwn(choice);
        answerRequest(sessionId, requestId, as, choice).catch((error: unknown) => {
            setOwn(null);
            // Under a finger the request says so itself, until it is known (`Request`).
            if (!(touch && error instanceof AnswerLost)) {
                report(error);
            }
        });
    };
    const sent = own ?? (going?.pressed as Choice | undefined) ?? null;
    return { sent, sought: going?.is === "sought", answer };
}
