import { describe, expect, it } from "vitest";
import { foldsListed, foldsWithout, partFolded, partToggled, readPanelFolds } from "./panelFolds";

describe("the panel's folded parts", () => {
    it("fold one part for one id, and open it again", () => {
        const folded = partToggled({}, "publish", 4);
        expect(partFolded(folded, "publish", 4)).toBe(true);
        expect(partFolded(folded, "publish", 1)).toBe(false);
        expect(partFolded(folded, "pull", 4)).toBe(false);
        expect(partFolded(partToggled(folded, "publish", 4), "publish", 4)).toBe(false);
    });

    it("go with their task, but for the actions, which are a repository's", () => {
        const folds = { member: [4, 7], tabs: [4], actions: [4] };
        expect(foldsWithout(folds, [4])).toEqual({ member: [7], tabs: [], actions: [4] });
    });

    it("stay the very same folds when nothing of them went", () => {
        const folds = { member: [4], actions: [4] };
        expect(foldsWithout(folds, [9])).toBe(folds);
        expect(foldsListed({}, [])).toEqual({});
    });

    it("are read back as kept, leaving out what cannot be read", () => {
        const kept = { pull: [1, 2], actions: [3] };
        expect(readPanelFolds(JSON.stringify(kept))).toEqual(kept);
        expect(readPanelFolds('{"pull":[1,"x",null],"tabs":"all","later":[1]}')).toEqual({
            pull: [1],
        });
        expect(readPanelFolds(null)).toEqual({});
        expect(readPanelFolds("null")).toEqual({});
        expect(readPanelFolds("not json")).toEqual({});
    });
});
