import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import { AnswerGone, AnswerLost, NotSent } from "./api/client";
import type { BrowserEvent, BrowserState, Viewport } from "./api/types";
import { useStore } from "./store";
import { drawnAgain, forgotten } from "./testHooks";
import { type Going, losing } from "./testLost";
import { useBrowser } from "./useBrowser";

vi.mock("react", async (original) => ({
    ...(await original<typeof import("react")>()),
    ...(await import("./testHooks")).hooks,
}));

const TASK = 4;
const ROOM: Viewport = { width: 800, height: 600, scale: 1 };
const tab = { id: "T1", url: "https://docs.example/", title: "Docs" };
const RUNS = {
    running: true,
    windowed: false,
    shown: "T1",
    tabs: [tab],
} as unknown as BrowserState;
/** As a new link finds it: the Mac hid the tab while there was none. */
const HIDDEN: BrowserState = { ...RUNS, shown: null };
const STOPPED: BrowserState = { ...RUNS, running: false, shown: null, tabs: [] };

let pane: ReturnType<typeof useBrowser>;
function Pane() {
    pane = useBrowser(TASK);
    return null;
}
const turn = () => new Promise((next) => setTimeout(next));
/** Draws the pane once more with what came since. */
async function drawn() {
    await turn();
    drawnAgain(createElement(Pane));
    return pane.standing.kind;
}

const report = vi.fn();
let stop: Going<void>;
let newLink = () => undefined as undefined;
let says: (event: BrowserEvent) => void;

describe("stopping the task's browser from its pane", () => {
    beforeEach(async () => {
        vi.stubGlobal("document", {
            visibilityState: "visible",
            addEventListener: () => undefined,
            removeEventListener: () => undefined,
        });
        useStore.setState({ report });
        report.mockClear();
        const { remote, call } = losing();
        api.remote = Object.assign(remote, { offers: () => true });
        vi.spyOn(api, "browserStop").mockImplementation(() => {
            stop = call<void>();
            return stop.answer;
        });
        vi.spyOn(api, "browserShow").mockResolvedValue(RUNS);
        vi.spyOn(api, "browserHide").mockResolvedValue();
        vi.spyOn(api, "browserState").mockResolvedValue(STOPPED);
        vi.spyOn(api, "onBrowserEvent").mockImplementation(async (heard) => {
            says = heard;
            return () => undefined;
        });
        vi.spyOn(api, "onEventsLagged").mockImplementation(async (heard) => {
            newLink = () => void heard();
            return () => undefined;
        });
        await drawn();
        pane.show(ROOM);
        expect(await drawn()).toBe("running");
        vi.mocked(api.browserShow).mockClear();
    });
    afterEach(() => {
        forgotten();
        delete api.remote;
        vi.restoreAllMocks();
        vi.unstubAllGlobals();
    });

    it("starts it again at once where the settings show it another way", async () => {
        pane.restart();
        stop.give();
        expect(await drawn()).toBe("running");
        expect(api.browserShow).toHaveBeenCalledOnce();
    });

    describe.each([
        ["is stopped", () => pane.stop()],
        ["is started again", () => pane.restart()],
    ])("whose answer was lost as it %s", (_, press) => {
        beforeEach(async () => {
            press();
            stop.lose();
            newLink();
            await turn();
            // To show it would be to start it.
            expect(api.browserShow).not.toHaveBeenCalled();
        });

        it("leaves it stopped, to be started by hand", async () => {
            stop.give();
            expect(await drawn()).toBe("stopped");
            expect(api.browserShow).not.toHaveBeenCalled();
            expect(report).not.toHaveBeenCalled();
            pane.retry();
            expect(await drawn()).toBe("running");
            expect(api.browserShow).toHaveBeenCalledOnce();
        });

        it.each([new AnswerLost(), new AnswerGone()])(
            "says that it is not known, and shows how the browser stands, %#",
            async (error) => {
                stop.refuse(error);
                expect(await drawn()).toBe("stopped");
                expect(api.browserShow).not.toHaveBeenCalled();
                expect(report).toHaveBeenCalledExactlyOnceWith(error);
            },
        );

        it("shows it again where it still runs", async () => {
            vi.mocked(api.browserState).mockResolvedValue(HIDDEN);
            stop.refuse(new NotSent());
            expect(await drawn()).toBe("running");
            expect(api.browserShow).toHaveBeenCalledExactlyOnceWith(TASK, null, ROOM);
        });

        it("shows nothing once the pane is gone", async () => {
            vi.mocked(api.browserState).mockResolvedValue(HIDDEN);
            forgotten();
            stop.refuse(new NotSent());
            await turn();
            expect(api.browserShow).not.toHaveBeenCalled();
        });

        it("says so where it cannot be read, and offers to try again", async () => {
            vi.mocked(api.browserState).mockRejectedValue(new AnswerLost());
            stop.give();
            expect(await drawn()).toBe("failed");
            expect(api.browserShow).not.toHaveBeenCalled();
        });

        it("starts it by hand meanwhile, once it was heard to be stopped", async () => {
            says({ ...STOPPED, kind: "state", task_id: TASK });
            expect(await drawn()).toBe("stopped");
            pane.retry();
            expect(await drawn()).toBe("running");
            expect(api.browserShow).toHaveBeenCalledOnce();
        });
    });
});
