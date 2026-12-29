import type { NamedPress, RemoteLink } from "./api/client";
import { Sought } from "./api/presses";

// For tests of what follows a call whose answer is lost on the way: a link that knows the calls
// made through it by the very promise each returned, as the one to the Mac does.

/** A call under way: the test says that its answer was lost, and what it came to. */
export interface Going<T> {
    answer: Promise<T>;
    /** It goes out now, as that. */
    name(press: NamedPress): void;
    lose(): void;
    give(answer: T): void;
    refuse(error: unknown): void;
}

export function losing() {
    const sought = new Sought();
    const remote = {
        whenSought: (call, told) => sought.when(call, told),
        whenNamed: (call, told) => sought.whenNamed(call, told),
    } as RemoteLink;
    function call<T>(): Going<T> {
        const going = {} as Going<T>;
        going.answer = sought.run<T>((lose, name) => {
            Object.assign(going, { lose, name });
            return new Promise((give, refuse) => Object.assign(going, { give, refuse }));
        });
        return going;
    }
    return { remote, call };
}
