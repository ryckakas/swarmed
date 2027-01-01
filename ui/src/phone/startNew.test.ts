import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
    AnswerGone,
    AnswerLost,
    LINK_UP,
    LinkError,
    type LinkStanding,
    NotSent,
    type RemoteLink,
} from "../api/client";
import { sampleProjects } from "../api/mock";
import type { Session, SessionSetup } from "../api/types";
import { Covered } from "../components/touch";
import { startsAnew, WRITTEN_WITHIN } from "../lostStarts";
import { expandTokens, forgetTokens, tokenFor } from "../pastes";
import { type NewPlace, placeKey } from "../phoneNew";
import { NO_DRAFT } from "../sending";
import { useStore } from "../store";
import { drawnAgain, forgotten } from "../testHooks";
import { type Going, losing } from "../testLost";
import { useInFront } from "./inFront";
import { type NewSetup, pressStart } from "./startNew";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("../testHooks")).hooks,
}));

const api = vi.hoisted(() => ({
    overview: vi.fn(),
    taskNameFor: vi.fn(),
    taskStart: vi.fn(),
    sessionNew: vi.fn(),
    remote: undefined as RemoteLink | undefined,
}));
vi.mock("../api", () => ({ api }));
const handOver = vi.hoisted(() =>
    vi.fn(async (_id: number, _draft: { text: string }) => undefined),
);
vi.mock("../components/handOver", () => ({ handOver }));

const DOWN: LinkStanding = { up: false, kind: "silent", since: 1000, trying: false };
const MADE = { id: 901, title: "Fix it" } as Session;
const HOW: NewSetup = {
    branch: null,
    environment: null as never,
    account: "default",
    setup: { agent: null, model: "opus", supervision: "auto" } as SessionSetup,
};

const [shop, other] = sampleProjects().filter(
    ({ chats, group, tasks }) => !(chats || group) && tasks[0],
);
const task = shop?.tasks.find(({ sessions }) => sessions.length > 0);
if (!(shop && other && task)) {
    throw new Error("the sample has no two repositories with a session");
}
const HOME: NewPlace = { home: shop.name };
const IN_TASK: NewPlace = { home: shop.name, task: task.id };

const store = () => useStore.getState();
const words = (text: string) => ({ ...NO_DRAFT, text });
const boxOf = (place: NewPlace) =>
    (place.task === undefined
        ? store().newTaskDrafts[place.home]
        : store().newSessionDrafts[place.task]
    )?.text;
const settled = () => new Promise((done) => setTimeout(done, 0));
const open = vi.fn(async () => undefined);

/** A promise that is settled from outside. */
function held<T>() {
    let give: (value: T) => void = () => undefined;
    const promise = new Promise<T>((done) => {
        give = done;
    });
    return { promise, give };
}

function Shown({ place }: { place: NewPlace }) {
    useInFront(placeKey(place));
    return null;
}
/** Has New on the screen for `place`, with something over it where it is `covered`. */
const show = (place: NewPlace, covered = false) =>
    drawnAgain(createElement(Covered, { value: covered }, createElement(Shown, { place })));

describe("a press on New's Start", () => {
    beforeEach(() => {
        api.overview.mockImplementation(async () => sampleProjects());
        api.taskNameFor.mockResolvedValue({ name: "fix-it", title: "Fix it" });
        api.taskStart.mockResolvedValue({ session: MADE });
        api.sessionNew.mockResolvedValue(MADE);
        useStore.setState({
            ...useStore.getInitialState(),
            projects: sampleProjects(),
            link: LINK_UP,
            open,
        });
        store().editNewWords(HOME, words("Fix it"));
        store().editNewWords(IN_TASK, words("Test it"));
    });
    afterEach(() => {
        forgotten();
        startsAnew(HOME);
        startsAnew(IN_TASK);
        vi.restoreAllMocks();
        vi.clearAllMocks();
    });

    it("starts one task, also with two presses in one frame", async () => {
        pressStart(HOME, HOW);
        pressStart(HOME, HOW);
        expect(store().creating[HOME.home]).toBe("");
        await settled();
        expect(api.taskNameFor).toHaveBeenCalledOnce();
        expect(api.taskStart).toHaveBeenCalledOnce();
        expect(api.taskStart.mock.calls[0]).toMatchObject([
            HOME.home,
            "fix-it",
            { prompt: "Fix it", title: "Fix it", setup: HOW.setup },
        ]);
        expect(boxOf(HOME)).toBeUndefined();
        expect(store().creating).toEqual({});
    });

    it("starts nothing without words", async () => {
        store().editNewWords(HOME, words("  \n"));
        pressStart(HOME, HOW);
        await settled();
        expect(store().creating).toEqual({});
        expect(api.taskStart).not.toHaveBeenCalled();
    });

    it("starts nothing while photos are made for it, and all of it once they are", async () => {
        store().editNewWords(HOME, { making: [{ id: 1 }] });
        pressStart(HOME, HOW);
        await settled();
        expect(store().creating).toEqual({});
        expect(api.taskNameFor).not.toHaveBeenCalled();
        const photo = { key: 1, format: "jpeg" as const, data: "AAAA" };
        store().editNewWords(HOME, { making: undefined, images: [photo] });
        pressStart(HOME, HOW);
        await settled();
        expect(api.taskStart.mock.calls[0]).toMatchObject([
            HOME.home,
            "fix-it",
            { images: ["AAAA"] },
        ]);
    });

    it("starts at one place beside another", async () => {
        const slow = held<{ session: Session }>();
        api.taskStart.mockReturnValueOnce(slow.promise);
        pressStart(HOME, HOW);
        await settled();
        store().editNewWords({ home: other.name }, words("Another"));
        pressStart({ home: other.name }, HOW);
        await settled();
        expect(api.taskStart).toHaveBeenCalledTimes(2);
        expect(boxOf(HOME)).toBe("Fix it");
        slow.give({ session: MADE });
        await settled();
        expect(boxOf(HOME)).toBeUndefined();
    });

    it("opens the conversation where New still shows the place, and else says it started", async () => {
        const there = { known: "there", session: MADE.id, lost: false, unsent: false };
        show(HOME);
        pressStart(HOME, HOW);
        await settled();
        expect(open).toHaveBeenCalledExactlyOnceWith(api, MADE.id);
        expect(store().newStarted).toEqual({});
        // Another place, something over New, and New gone for another tab.
        for (const leave of [
            () => show({ home: other.name }),
            () => show(HOME, true),
            () => forgotten(),
        ]) {
            open.mockClear();
            show(HOME);
            store().editNewWords(HOME, words("Fix it"));
            pressStart(HOME, HOW);
            leave();
            await settled();
            expect(open).not.toHaveBeenCalled();
            expect(store().newStarted[HOME.home]).toEqual(there);
        }
    });

    it("keeps the words and says why where the Mac refuses", async () => {
        api.taskStart.mockRejectedValueOnce(new Error("No room on the disk"));
        store().chooseNew(HOME, { role: "reviewer" });
        pressStart(HOME, HOW);
        await settled();
        expect(boxOf(HOME)).toBe("Fix it");
        expect(store().newChoices[HOME.home]?.role).toBe("reviewer");
        expect(store().problem).toContain("No room on the disk");
        expect(store().creating).toEqual({});
        pressStart(HOME, HOW);
        await settled();
        expect(api.taskStart).toHaveBeenCalledTimes(2);
    });

    it("sends nothing out late once the link was lost while the name was thought of", async () => {
        const naming = held<{ name: string; title: string }>();
        api.taskNameFor.mockReturnValueOnce(naming.promise);
        pressStart(HOME, HOW);
        useStore.setState({ link: DOWN });
        // Up again before the answer comes: it is late all the same.
        useStore.setState({ link: LINK_UP });
        naming.give({ name: "fix-it", title: "Fix it" });
        await settled();
        expect(api.taskStart).not.toHaveBeenCalled();
        expect(boxOf(HOME)).toBe("Fix it");
        expect(store().problem).toContain("Not sent");
        expect(store().creating).toEqual({});
        expect(store().newStarted).toEqual({});
    });

    it("sends nothing out where the link is what the naming failed for", async () => {
        api.taskNameFor.mockRejectedValueOnce(new LinkError());
        pressStart(HOME, HOW);
        await settled();
        expect(api.taskStart).not.toHaveBeenCalled();
        expect(store().problem).toContain("Not sent");
    });

    it("names the task after its words where the agent gives it no name", async () => {
        api.taskNameFor.mockRejectedValueOnce(new Error("no such agent"));
        pressStart(HOME, HOW);
        await settled();
        expect(api.taskStart.mock.calls[0]?.[1]).toBe("fix-it");
    });

    it("is held while its answer is lost, until the Mac was asked again", async () => {
        api.taskStart.mockImplementationOnce(async () => {
            useStore.setState({ link: DOWN });
            throw new AnswerLost();
        });
        pressStart(HOME, HOW);
        await settled();
        expect(store().newStarted[HOME.home]?.known).toBe("asked");
        pressStart(HOME, HOW);
        await settled();
        expect(api.taskStart).toHaveBeenCalledOnce();
        const now = Date.now();
        vi.spyOn(Date, "now").mockReturnValue(now + WRITTEN_WITHIN);
        useStore.setState({ link: LINK_UP });
        await settled();
        expect(store().newStarted[HOME.home]?.known).toBe("missing");
        pressStart(HOME, HOW);
        await settled();
        expect(api.taskStart).toHaveBeenCalledTimes(2);
    });

    describe("whose answer is lost while the Mac can say what came of it", () => {
        const { remote, call } = losing();
        const known = (place: NewPlace) => store().newStarted[placeKey(place)]?.known;
        let going: Going<unknown>;
        beforeEach(() => {
            api.remote = remote;
            going = call();
            show(IN_TASK);
        });
        afterEach(() => {
            api.remote = undefined;
        });

        it.each([
            [HOME, api.taskStart],
            [IN_TASK, api.sessionNew],
        ])("is held and said at once, and not started twice, at %o", async (place, start) => {
            start.mockReturnValueOnce(going.answer);
            pressStart(place, HOW);
            await settled();
            expect(store().creating[placeKey(place)]).toBeDefined();
            going.lose();
            await settled();
            expect(store().creating).toEqual({});
            expect(known(place)).toBe("sought");
            pressStart(place, HOW);
            await settled();
            expect(start).toHaveBeenCalledOnce();
            going.refuse(new NotSent());
            await settled();
            expect(known(place)).toBe("not_done");
            // By hand, and with all that a press does.
            pressStart(place, HOW);
            await settled();
            expect(start).toHaveBeenCalledTimes(2);
        });

        it("sends no words late to a session that was found, and opens nothing", async () => {
            api.sessionNew.mockReturnValueOnce(going.answer);
            pressStart(IN_TASK, HOW);
            await settled();
            going.lose();
            await settled();
            going.give(MADE);
            await settled();
            expect(handOver).not.toHaveBeenCalled();
            expect(open).not.toHaveBeenCalled();
            expect(store().drafts[MADE.id]?.text).toBe("Test it");
            expect(known(IN_TASK)).toBe("there");
        });

        it("says why the Mac had refused it", async () => {
            api.taskStart.mockReturnValueOnce(going.answer);
            pressStart(HOME, HOW);
            await settled();
            going.lose();
            going.refuse(new Error("No room on the disk"));
            await settled();
            expect(known(HOME)).toBeUndefined();
            expect(boxOf(HOME)).toBe("Fix it");
            expect(store().problem).toContain("No room on the disk");
        });

        it("is held at first where the Mac says right away that it got it before", async () => {
            api.taskStart.mockRejectedValueOnce(new AnswerGone());
            pressStart(HOME, HOW);
            await settled();
            expect(known(HOME)).toBe("gone");
            pressStart(HOME, HOW);
            await settled();
            expect(api.taskStart).toHaveBeenCalledOnce();
        });
    });

    it("keeps what was pasted where the box was written on during the start", async () => {
        const pasted = "a line\n".repeat(20);
        const token = tokenFor(pasted);
        for (const place of [HOME, IN_TASK]) {
            store().editNewWords(place, words(token));
            pressStart(place, HOW);
            store().editNewWords(place, words(`${token} and more`));
            await settled();
            expect(boxOf(place)).toBe(`${token} and more`);
            expect(expandTokens(boxOf(place) ?? "")).toContain(pasted);
        }
        // The session's message has it too, and forgets no more than its own as it is sent.
        const sent = handOver.mock.calls[0]?.[1].text ?? "";
        expect(expandTokens(sent)).toContain(pasted);
        forgetTokens(sent);
        expect(expandTokens(token)).toContain(pasted);
        // Where the words left the box, nothing is kept of them.
        store().editNewWords(HOME, words(token));
        pressStart(HOME, HOW);
        await settled();
        expect(boxOf(HOME)).toBeUndefined();
        expect(expandTokens(token)).toBe(token);
    });

    it("makes a session in a task and sends its words by its own message box", async () => {
        show(IN_TASK);
        pressStart(IN_TASK, HOW);
        pressStart(IN_TASK, HOW);
        await settled();
        expect(api.sessionNew).toHaveBeenCalledExactlyOnceWith(HOME.home, task.name, HOW.setup);
        expect(handOver).toHaveBeenCalledExactlyOnceWith(
            MADE.id,
            expect.objectContaining({ text: "Test it" }),
            expect.objectContaining({ touch: true }),
        );
        expect(boxOf(IN_TASK)).toBeUndefined();
        expect(boxOf(HOME)).toBe("Fix it");
        expect(open).toHaveBeenCalledWith(api, MADE.id);
    });
});
