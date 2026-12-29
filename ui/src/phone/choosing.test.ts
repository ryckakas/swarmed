import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useStore } from "../store";
import { choosing, SAID_BY } from "./choosing";

describe("a photo being chosen", () => {
    const isChoosing = () => useStore.getState().choosingPhotos;
    let page = { visibilityState: "visible" };
    let tab = new EventTarget();
    let chosen: () => void = () => undefined;
    const says = (sign: string) => tab.dispatchEvent(new Event(sign));
    const turns = (visibilityState: "visible" | "hidden") => {
        page.visibilityState = visibilityState;
        says("visibilitychange");
    };

    beforeEach(() => {
        vi.useFakeTimers();
        [page, tab] = [{ visibilityState: "visible" }, new EventTarget()];
        vi.stubGlobal("document", page);
        vi.stubGlobal("window", tab);
        chosen = choosing();
    });
    afterEach(() => {
        chosen();
        vi.unstubAllGlobals();
        vi.useRealTimers();
    });

    it("is noted until something says that it is over, however long that takes", () => {
        turns("hidden");
        vi.advanceTimersByTime(20 * SAID_BY);
        expect(isChoosing()).toBe(true);
        chosen();
        expect(isChoosing()).toBe(false);
    });

    it("is over a minute after the page is back in view, in a browser that says nothing", () => {
        turns("hidden");
        turns("visible");
        vi.advanceTimersByTime(SAID_BY - 1);
        expect(isChoosing()).toBe(true);
        vi.advanceTimersByTime(1);
        expect(isChoosing()).toBe(false);
    });

    it.each(["focus", "pointerdown"])("goes by %s where the page was in view all along", (sign) => {
        vi.advanceTimersByTime(20 * SAID_BY);
        expect(isChoosing()).toBe(true);
        says(sign);
        vi.advanceTimersByTime(SAID_BY);
        expect(isChoosing()).toBe(false);
    });

    it("waits anew as the page is hidden again, as by the camera behind the chooser", () => {
        turns("visible");
        vi.advanceTimersByTime(SAID_BY / 2);
        turns("hidden");
        vi.advanceTimersByTime(20 * SAID_BY);
        expect(isChoosing()).toBe(true);
    });

    it("is of the chooser opened last, whatever is said of one before", () => {
        const first = chosen;
        turns("visible");
        chosen = choosing();
        first();
        vi.advanceTimersByTime(20 * SAID_BY);
        expect(isChoosing()).toBe(true);
    });
});
