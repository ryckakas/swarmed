import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { prerender } from "react-dom/static";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Screens } from "./Screens";

const seen = vi.hoisted(() => ({ narrow: false, loads: 0 }));

vi.mock("../usePhoneScreens", () => ({
    usePhoneScreens: (always: boolean) => always || seen.narrow,
}));
vi.mock("../App", () => ({ App: () => "the full window", Splash: () => "Swarmed" }));
// Its factory runs as the module is first asked for, as its file is fetched in a browser.
vi.mock("../phone", () => {
    seen.loads += 1;
    return {
        PhoneScreens: ({ always }: { always: boolean }) =>
            always ? "the phone screens alone" : "the phone screens",
    };
});

/** What is drawn once everything it waits for was loaded. */
async function drawn(always?: true): Promise<string> {
    const { prelude } = await prerender(createElement(Screens, always && { always }));
    return new Response(prelude).text();
}

describe("Screens", () => {
    beforeEach(() => {
        seen.narrow = false;
    });

    // First, while nothing has loaded them yet: a module is loaded once.
    it("draws the full window in a wide one, and never loads the phone screens", async () => {
        expect(await drawn()).toBe("the full window");
        expect(seen.loads).toBe(0);
    });

    it("holds the whole window while they load, then draws the phone screens", async () => {
        seen.narrow = true;
        const waiting = renderToStaticMarkup(createElement(Screens));
        expect(waiting).toContain('<div class="screens-waiting">Swarmed</div>');
        expect(await drawn()).toContain("the phone screens");
        expect(seen.loads).toBe(1);
    });

    it("draws the phone screens in a wide window that shows nothing else, and tells them so", async () => {
        expect(await drawn(true)).toContain("the phone screens alone");
    });
});
