import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import type { NoticeKind, NotifyLevel, Project } from "./api/types";
import { CHATS } from "./chats";
import { NOTICE_KINDS, NOTIFY_LEVELS } from "./components/options";
import {
    chosenSound,
    levelOf,
    mutedRepositories,
    muteLabel,
    soundChoices,
    withNotifyLevel,
} from "./notifyLevels";

describe("levelOf", () => {
    it("is sound for a kind left out, and with no levels at all", () => {
        expect(levelOf({}, "finished")).toBe("sound");
        expect(levelOf({ notify: {} }, "needs_you")).toBe("sound");
        expect(levelOf({ notify: { failed: "off" } }, "finished")).toBe("sound");
    });

    it("is what was chosen for a kind", () => {
        const notify: Record<string, NotifyLevel> = { finished: "quiet", checks_passed: "off" };
        expect(levelOf({ notify }, "finished")).toBe("quiet");
        expect(levelOf({ notify }, "checks_passed")).toBe("off");
        expect(levelOf({ notify: { needs_you: "sound" } }, "needs_you")).toBe("sound");
    });

    it("is sound for a level this window cannot read", () => {
        const notify = { finished: "loud" } as unknown as Record<string, NotifyLevel>;
        expect(levelOf({ notify }, "finished")).toBe("sound");
    });
});

describe("withNotifyLevel", () => {
    it("sets the kind, with no levels before", () => {
        expect(withNotifyLevel(undefined, "finished", "quiet")).toEqual({ finished: "quiet" });
    });

    it("writes sound too, rather than leaving the kind out", () => {
        expect(withNotifyLevel({ finished: "quiet" }, "finished", "sound")).toEqual({
            finished: "sound",
        });
    });

    it("keeps the other kinds, those this window does not know included", () => {
        const levels: Record<string, NotifyLevel> = { from_the_future: "off", failed: "quiet" };
        expect(withNotifyLevel(levels, "needs_you", "sound")).toEqual({
            from_the_future: "off",
            failed: "quiet",
            needs_you: "sound",
        });
        // The levels it was given are left as they were.
        expect(levels).toEqual({ from_the_future: "off", failed: "quiet" });
    });
});

describe("chosenSound", () => {
    const sounds = ["Glass", "Submarine"];

    it("takes a blank one for the system's, as the core does", () => {
        expect(chosenSound(sounds, "")).toBe("default");
        expect(chosenSound(sounds, "  ")).toBe("default");
        expect(chosenSound(sounds, "Default")).toBe("default");
        expect(chosenSound(sounds, "NONE")).toBe("none");
    });

    it("names a sound there is as it is listed, whatever its case", () => {
        expect(chosenSound(sounds, "glass")).toBe("Glass");
        expect(chosenSound(sounds, "Submarine")).toBe("Submarine");
    });

    it("keeps one this Mac lacks, or before the sounds are read, as it is", () => {
        expect(chosenSound(sounds, "Chime")).toBe("Chime");
        expect(chosenSound(null, "Glass")).toBe("Glass");
    });
});

describe("soundChoices", () => {
    const values = (choices: [string, string][]) => choices.map(([value]) => value);

    it("offers the system's, none, then the sounds there are", () => {
        expect(soundChoices(["Glass", "Ping"], "default")).toEqual([
            ["default", "System default"],
            ["none", "None"],
            ["Glass", "Glass"],
            ["Ping", "Ping"],
        ]);
    });

    it("lists the one chosen while the sounds are read, so the menu shows it", () => {
        expect(values(soundChoices(null, "Glass"))).toEqual(["default", "none", "Glass"]);
        expect(values(soundChoices(null, "none"))).toEqual(["default", "none"]);
    });

    it("lists one this Mac lacks after the others, and a listed one once", () => {
        expect(values(soundChoices(["Glass"], "Chime"))).toEqual([
            "default",
            "none",
            "Glass",
            "Chime",
        ]);
        expect(values(soundChoices(["Glass"], "glass"))).toEqual(["default", "none", "Glass"]);
    });
});

describe("mutedRepositories", () => {
    it("lists the muted repositories, never the chats", () => {
        const projects = [
            { name: "storefront", chats: false, muted: false },
            { name: "fsum", chats: false, muted: true },
            { name: CHATS, chats: true, muted: true },
            { name: "bonsai-lint", chats: false, muted: true },
        ] as Project[];
        expect(mutedRepositories(projects).map((project) => project.name)).toEqual([
            "fsum",
            "bonsai-lint",
        ]);
    });

    it("finds the sample's muted repository", () => {
        expect(mutedRepositories(sampleProjects()).map((project) => project.name)).toEqual([
            "fsum",
        ]);
    });
});

describe("muteLabel", () => {
    it("says what the bell does now", () => {
        expect(muteLabel(false, "fsum")).toBe("Mute notifications of fsum");
        expect(muteLabel(true, "fsum")).toBe("Unmute notifications of fsum");
    });
});

describe("NOTICE_KINDS and NOTIFY_LEVELS", () => {
    it("list each kind the core tells apart once, each with a hint", () => {
        const kinds: NoticeKind[] = [
            "needs_you",
            "finished",
            "failed",
            "worktree_moved",
            "checks_failed",
            "checks_passed",
            "review",
            "conflicts",
            "merged_or_closed",
            "removed",
            "paused",
        ];
        expect(NOTICE_KINDS.map(([kind]) => kind)).toEqual(kinds);
        expect(NOTICE_KINDS.every(([, label, hint]) => label !== "" && hint !== "")).toBe(true);
    });

    it("offer the levels the core reads, sound first", () => {
        expect(NOTIFY_LEVELS.map(([level]) => level)).toEqual(["sound", "quiet", "off"]);
    });
});
