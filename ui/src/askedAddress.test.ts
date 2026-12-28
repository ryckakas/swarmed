import { describe, expect, it } from "vitest";
import { askedAddress } from "./askedAddress";
import { ASKED, NOT_ASKED } from "./askedAddressCases";

describe("the address a view or an app asks to have opened", () => {
    it.each(ASKED)("is told with its host: %s", (_what, address, host, whole) => {
        expect(askedAddress(address)).toEqual({ host, whole });
    });

    it("is none where it is no web or mail address", () => {
        for (const other of NOT_ASKED) {
            expect(askedAddress(other), String(other)).toBeNull();
        }
    });

    it("has a host no longer than one that can be looked up", () => {
        const host = (chars: number) => `${"a.".repeat(chars).slice(0, chars - 1)}b`;
        expect(askedAddress(`https://${host(253)}:8443/`)?.host).toBe(`${host(253)}:8443`);
        expect(askedAddress(`https://${host(254)}/`)).toBeNull();
    });
});
