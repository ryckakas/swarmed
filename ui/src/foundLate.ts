import { AnswerLost, type Api } from "./api/client";

// A call whose answer was lost with the link can be found done up to a minute after it was pressed
// (`api/presses.ts`). Whatever changes something after a first call has answered goes through one of
// these, so that the second never goes out so late. Each is handed the very promise `api` returned:
// by that the link knows the call.

/**
 * As `call`, but over as soon as its answer was lost, for what can find out by itself or goes on in
 * another way: rejects with an `AnswerLost`, whose `ask` tells what the call came to.
 */
export function orLost<T>(api: Pick<Api, "remote">, call: Promise<T>): Promise<T> {
    return new Promise((done, failed) => {
        api.remote?.whenSought(call, () => failed(new AnswerLost(() => call)));
        call.then(done, failed);
    });
}

/** What `call` answers, and whether that is `late`: found out only after it was lost. */
export async function andLate<T>(
    api: Pick<Api, "remote">,
    call: Promise<T>,
): Promise<{ answer: T; late: boolean }> {
    let late = false;
    api.remote?.whenSought(call, () => {
        late = true;
    });
    return { answer: await call, late };
}
