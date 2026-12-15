import { describe, expect, it } from "vitest";
import { MockSwitching, switchTitle } from "./mockSwitching";

// The sample agent's switch to another account, as the core chooses one (`switching.rs`).

describe("the mock's choice of account after a limit", () => {
    it("goes in name order, main among them, past the own and those heard refusing", () => {
        const switching = new MockSwitching();
        expect(switching.freeAccount(null, ["work", "side"], 100)).toBe("side");
        expect(switching.freeAccount("side", ["work", "side"], 100)).toBe("main");
        switching.heard(1, null, 200, false);
        expect(switching.freeAccount("side", ["work", "side"], 100)).toBe("work");
        // Once that limit has reset, the account is free again.
        expect(switching.freeAccount("side", ["work", "side"], 300)).toBe("main");
        switching.heard(2, "work", 200, true);
        expect(switching.freeAccount("side", ["work", "side"], 100)).toBeNull();
    });

    it("marks only with the setting on, and takes a mark once", () => {
        const switching = new MockSwitching();
        switching.heard(1, null, 200, false);
        expect(switching.take(1)).toBe(false);
        switching.heard(1, null, 200, true);
        expect(switching.take(1)).toBe(true);
        expect(switching.take(1)).toBe(false);
    });

    it("titles the new session as the core does", () => {
        expect(switchTitle("Fix it", null, "work")).toBe("Fix it (on work)");
        expect(switchTitle("Fix it (on work)", "work", "main")).toBe("Fix it (on main)");
        expect(switchTitle("", null, "side")).toBe("On side");
    });
});
