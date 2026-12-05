import { describe, expect, it } from "vitest";
import { browserLabel } from "./TaskPanel";

describe("browserLabel", () => {
    it("names only the port of the one address on this Mac", () => {
        expect(browserLabel("http://localhost:3100/", 1)).toEqual({
            label: "Open in browser",
            where: ":3100",
        });
        expect(browserLabel("http://127.0.0.1:8080", 1).where).toBe(":8080");
    });

    it("names the whole address of one elsewhere", () => {
        expect(browserLabel("https://one.localhost/admin", 1)).toEqual({
            label: "Open in browser",
            where: "one.localhost/admin",
        });
    });

    it("says which address when a stack has several", () => {
        expect(browserLabel("http://localhost:3000/", 2)).toEqual({
            label: "Open",
            where: "localhost:3000",
        });
        expect(browserLabel("https://one.localhost/admin", 2).where).toBe("one.localhost/admin");
    });
});
