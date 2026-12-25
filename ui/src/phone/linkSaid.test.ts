import { describe, expect, it } from "vitest";
import { LINK_UP, type LinkStanding } from "../api/client";
import { awaySaid, type Line, lineAfter, lineOnceDown, NO_LINE } from "./linkSaid";

const at = (kind: "offline" | "silent", since: number, trying = false) =>
    ({ up: false, kind, since, trying }) as const;
const DOWN = at("silent", 1000);

/** The line as the link goes through `standings`, on the screen each is seen on. */
function course(from: Line, ...standings: [LinkStanding, string][]) {
    let line = from;
    return standings.map(([link, screen]) => {
        line = lineAfter(line, link, screen);
        return line.says;
    });
}

describe("the line about the link", () => {
    const away = lineOnceDown(NO_LINE, DOWN);

    it("is not there for a link that is up again within a moment", () => {
        expect(course(NO_LINE, [DOWN, "a"], [LINK_UP, "a"])).toEqual(["nothing", "nothing"]);
        expect(lineOnceDown(NO_LINE, LINK_UP)).toBe(NO_LINE);
        expect(away.says).toBe("away");
    });

    it("says so on every screen, and on the one it came back on that the Mac is back", () => {
        expect(
            course(away, [DOWN, "a"], [DOWN, "b"], [LINK_UP, "b"], [LINK_UP, "b"], [LINK_UP, "c"]),
        ).toEqual(["away", "away", "back", "back", "nothing"]);
    });

    it("keeps its room as the link is only looked at again, and says so once it is down", () => {
        const back = lineAfter(away, LINK_UP, "a");
        const looked = lineAfter(back, at("silent", 5000, true), "a");
        expect(looked).toBe(back);
        expect(lineOnceDown(looked, at("offline", 5000))).toMatchObject({
            says: "away",
            last: { kind: "offline" },
        });
    });

    it("follows the cause, and stays the very same as the link is tried again and again", () => {
        expect(lineAfter(away, at("silent", 1000, true), "a")).toBe(away);
        expect(lineAfter(away, at("offline", 1000), "a").last).toMatchObject({ kind: "offline" });
    });
});

describe("why the Mac cannot be reached", () => {
    const now = new Date(2026, 2, 4, 15, 0);
    const since = new Date(2026, 2, 4, 14, 2).getTime();

    it("is the phone where it is offline, else the Mac, with since when", () => {
        expect(awaySaid(at("offline", since), now)).toBe("The phone is offline.");
        expect(awaySaid(at("silent", since), now)).toMatch(
            /^No answer from the Mac since .*02.*\.$/,
        );
    });

    it("is the Mac for a cause this page does not know yet", () => {
        const unknown = { ...at("silent", since), kind: "asleep" } as unknown as typeof DOWN;
        expect(awaySaid(unknown, now)).toContain("No answer from the Mac");
    });
});
