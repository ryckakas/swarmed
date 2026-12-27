import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AnswerGone, AnswerLost, type Api, NotSent } from "./api/client";
import { goTo } from "./components/CommandPaletteDialog";
import { andLate, orLost } from "./foundLate";
import { useStore } from "./store";
import { losing } from "./testLost";

const api = vi.hoisted(() => ({ taskUndone: vi.fn(), sessionNew: vi.fn() }) as unknown as Api);
vi.mock("./api", () => ({ api }));

const settled = () => new Promise((done) => setTimeout(done, 0));

describe("a call that another change is to follow", () => {
    const { remote, call } = losing();

    it("is over as its answer is lost, with what tells what it came to", async () => {
        const going = call<number>();
        const over = orLost({ remote }, going.answer);
        going.lose();
        const lost = await over.catch((error: unknown) => error);
        expect(lost).toBeInstanceOf(AnswerLost);
        const found = lost instanceof AnswerLost ? lost.ask?.() : undefined;
        going.give(7);
        expect(await found).toBe(7);
    });

    it("answers and rejects as it does where nothing is lost", async () => {
        const [done, refused] = [call<number>(), call<number>()];
        done.give(7);
        refused.refuse(new NotSent());
        expect(await orLost({ remote }, done.answer)).toBe(7);
        await expect(orLost({ remote }, refused.answer)).rejects.toBeInstanceOf(NotSent);
        // In the app's own window, which has no link to lose.
        expect(await orLost({}, Promise.resolve(8))).toBe(8);
        expect(await andLate({}, Promise.resolve(8))).toEqual({ answer: 8, late: false });
    });

    it("says that it was found out late, and not of one that was not lost", async () => {
        const [late, inTime] = [call<number>(), call<number>()];
        const answers = [late, inTime].map(({ answer }) => andLate({ remote }, answer));
        late.lose();
        late.give(1);
        inTime.give(2);
        expect(await Promise.all(answers)).toEqual([
            { answer: 1, late: true },
            { answer: 2, late: false },
        ]);
    });
});

describe("going to a task that was put away", () => {
    const { remote, call } = losing();
    const refresh = vi.fn(async () => undefined);
    const open = vi.fn(async () => undefined);

    beforeEach(() => {
        api.remote = remote;
        vi.mocked(api.sessionNew).mockResolvedValue({ id: 7 } as never);
        useStore.setState({ ...useStore.getInitialState(), refresh, open });
    });
    afterEach(() => {
        delete api.remote;
        vi.clearAllMocks();
    });

    const back = () => {
        const going = call<void>();
        vi.mocked(api.taskUndone).mockReturnValueOnce(going.answer);
        goTo({ kind: "bring-back", project: "shop", task: "tax" });
        return going;
    };

    it("starts a session in it once it is back", async () => {
        back().give();
        await settled();
        expect(api.sessionNew).toHaveBeenCalledOnce();
        expect(open).toHaveBeenCalledExactlyOnceWith(api, 7);
    });

    it("starts none where that was only found out late, and says so", async () => {
        const going = back();
        going.lose();
        going.give();
        await settled();
        expect(refresh).toHaveBeenCalledOnce();
        expect(api.sessionNew).not.toHaveBeenCalled();
        expect(useStore.getState().problem).toContain("nothing was started in it");
    });

    it("starts none where the Mac may have refused it, and does not say that it is back", async () => {
        const going = back();
        going.lose();
        going.refuse(new AnswerGone());
        await settled();
        expect(api.sessionNew).not.toHaveBeenCalled();
        expect(useStore.getState().problem).toBe(String(new AnswerGone()));
    });
});
