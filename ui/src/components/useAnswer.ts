import { useState } from "react";
import { answerRequest, type RequestAnswer } from "../actions";
import { AnswerLost } from "../api/client";
import { useStore } from "../store";
import { useTouch } from "./touch";

/**
 * How a request is answered where it stands: `answer` sends what was chosen, and `sent` is that
 * from the press on, so that the button shows it was taken and none can be pressed again. The
 * request goes once the app confirms it; a refusal is said and puts the buttons back.
 */
export function useAnswer<Choice>(sessionId: number, requestId: string) {
    const report = useStore((state) => state.report);
    const touch = useTouch();
    const [sent, setSent] = useState<Choice | null>(null);
    const answer = (choice: Choice, as: RequestAnswer) => {
        setSent(choice);
        answerRequest(sessionId, requestId, as).catch((error: unknown) => {
            setSent(null);
            // Under a finger the request says so itself, until it is known (`Request`).
            if (!(touch && error instanceof AnswerLost)) {
                report(error);
            }
        });
    };
    return { sent, answer };
}
