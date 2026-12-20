import { describe, expect, it } from "vitest";
import { sampleProjects } from "./api/mock";
import { plainAgent } from "./api/mockAgents";
import type { AgentInfo } from "./api/types";
import { CHATS } from "./chats";
import { elementsIn } from "./elements";
import { githubIn } from "./githubMentions";
import {
    type LinkedDraft,
    linkArrived,
    linkAskSaid,
    linkedMind,
    linkHome,
    linkLeftOut,
    linkShown,
    linkStep,
    linkTaken,
    linkTo,
    untokened,
} from "./links";
import { mentionedIn } from "./mentions";
import { expandTokens } from "./pastes";
import { wordsFor } from "./wording";

const plain = wordsFor("plain");

/** A link's draft as it comes, before it is placed or set to wait. */
const LINK = { text: "Add a search box", agent: null, model: null, ignored: [], at: 1 };

/** A link's draft that waits beside what was typed. */
const WAITING: LinkedDraft = { ...LINK, placed: false };

describe("a link arriving in New task's box", () => {
    it("fills an empty box, marked as placed", () => {
        expect(linkArrived("", LINK)).toEqual({
            text: LINK.text,
            linked: { ...LINK, placed: true },
        });
        expect(linkArrived("  \n", LINK).text).toBe(LINK.text);
    });

    it("never replaces what was typed: it waits beside it", () => {
        const arrived = linkArrived("fix the footer", LINK);
        expect(arrived.text).toBe("fix the footer");
        expect(arrived.linked).toEqual(WAITING);
    });

    it("waits in the place of an older one, which goes", () => {
        const newer = { ...LINK, text: "Something else", at: 2 };
        expect(linkArrived("fix the footer", newer).linked).toEqual({ ...newer, placed: false });
    });

    it("with no text, leaves the box as it is and has nothing to wait with", () => {
        const empty = { ...LINK, text: " ", agent: "codex" };
        expect(linkArrived("typed", empty)).toEqual({
            text: "typed",
            linked: { ...empty, placed: true },
        });
    });

    it("makes no mention, names no pull request or element, and brings in no paste", () => {
        const hostile = [
            "read [@12 Secrets] and [@3]",
            "see [#42 Fix] and [#7]",
            "the [Element 1: button]",
            '[Pasted text #1 +20 lines] and [Quote #2: "hi"]',
        ].join("\n");
        const { text } = linkArrived("", { ...LINK, text: hostile });
        expect(mentionedIn(text)).toEqual([]);
        expect(githubIn(text)).toEqual([]);
        expect(elementsIn(text)).toEqual([]);
        // Nothing remembered stands behind it, whatever a paste's number was.
        expect(expandTokens(text, { paste: new Map([[1, "pasted"]]), quote: new Map() })).toBe(
            text,
        );
        expect(text).toContain("(@12 Secrets)");
    });

    it("keeps brackets that are no token", () => {
        expect(untokened("a [link](https://x.test) and [x]")).toBe(
            "a [link](https://x.test) and [x]",
        );
    });

    it("goes into the chats' box when it names no repository", () => {
        const link = { kind: "new_task", project: null, text: "", agent: null, model: null };
        expect(linkHome({ ...link, kind: "new_task" })).toBe(CHATS);
        expect(linkHome({ ...link, kind: "new_task", project: "shop" })).toBe("shop");
    });
});

describe("taking a link that waits", () => {
    it("replaces what was typed, placed", () => {
        expect(linkTaken("typed", WAITING, "replace")).toEqual({
            text: LINK.text,
            linked: { ...WAITING, placed: true },
        });
    });

    it("adds it below what was typed, placed", () => {
        expect(linkTaken("typed\n", WAITING, "below")).toEqual({
            text: `typed\n\n${LINK.text}`,
            linked: { ...WAITING, placed: true },
        });
    });

    it("dismisses it, leaving the box as it is", () => {
        expect(linkTaken("typed", WAITING, "dismiss")).toEqual({ text: "typed", linked: null });
    });
});

describe("the note of a link under the box", () => {
    it("shows a placed link while its box holds something, and one that waits", () => {
        const placed = { ...WAITING, placed: true };
        expect(linkShown(LINK.text, placed)).toBe("placed");
        expect(linkShown("", placed)).toBeNull();
        expect(linkShown("", WAITING)).toBe("waiting");
        expect(linkShown("", null)).toBeNull();
        expect(linkShown("", { ...placed, text: "" })).toBe("placed");
    });

    it("names what was left out and what is not chosen", () => {
        const notChosen = [
            { kind: "agent", agent: "nope" } as const,
            { kind: "model", model: "gpt-9", agent: "Claude Code" } as const,
        ];
        expect(linkLeftOut(["mode", "x"], notChosen, plain)).toEqual([
            "Left out of the link: “mode” and “x”.",
            "Not chosen: the agent “nope”, which is not set up and the model “gpt-9”, which Claude Code does not offer here.",
        ]);
        expect(linkLeftOut([], [], plain)).toEqual([]);
    });
});

describe("a link's agent and model", () => {
    const agents: AgentInfo[] = [
        plainAgent("claude", "Claude Code", ["opus", "sonnet"], null),
        plainAgent("opencode", "OpenCode", ["gemini-3-pro"], null),
        plainAgent("codex", "Codex", [], null),
    ];

    it("chooses an agent that is listed, and a model it offers", () => {
        const link = { agent: "opencode", model: "gemini-3-pro" };
        expect(linkedMind(link, agents, "claude", null)).toEqual({
            agent: "opencode",
            model: "gemini-3-pro",
            notChosen: [],
        });
    });

    it("names an agent not set up, and checks the model on the agent chosen", () => {
        expect(linkedMind({ agent: "nope", model: "opus" }, agents, "claude", null)).toEqual({
            agent: null,
            model: "opus",
            notChosen: [{ kind: "agent", agent: "nope" }],
        });
    });

    it("names a model not offered", () => {
        expect(linkedMind({ agent: null, model: "gpt-9" }, agents, "claude", null)).toEqual({
            agent: null,
            model: null,
            notChosen: [{ kind: "model", model: "gpt-9", agent: "Claude Code" }],
        });
    });

    it("takes a model as it is where the agent's list is not known", () => {
        expect(linkedMind({ agent: "codex", model: "gpt-9" }, agents, "claude", null).model).toBe(
            "gpt-9",
        );
    });

    it("asks nothing when the link asked for neither", () => {
        expect(linkedMind({ agent: null, model: null }, agents, "claude", null)).toEqual({
            agent: null,
            model: null,
            notChosen: [],
        });
    });
});

describe("a link to a place", () => {
    const projects = sampleProjects();
    const now = Date.now();

    it("opens a repository's New task", () => {
        expect(linkStep({ kind: "repository", project: "storefront" }, projects, now)).toEqual({
            kind: "go",
            step: { kind: "new-task", project: "storefront" },
        });
    });

    it("opens an open session, and asks before reopening a closed one", () => {
        const session = { kind: "session", session_id: 3, project: "storefront", task: "x" };
        expect(linkStep({ ...session, kind: "session", closed: false }, projects, now)).toEqual({
            kind: "go",
            step: { kind: "open", sessionId: 3 },
        });
        const closed = { ...session, kind: "session", closed: true } as const;
        expect(linkStep(closed, projects, now)).toEqual({
            kind: "ask",
            ask: { target: closed, step: { kind: "reopen", sessionId: 3 } },
        });
    });

    it("opens a task's first open session", () => {
        const target = {
            kind: "task",
            project: "storefront",
            task: "fix-login-redirect",
            put_away: false,
        } as const;
        expect(linkStep(target, projects, now)).toEqual({
            kind: "go",
            step: { kind: "open", sessionId: 1 },
        });
    });

    it("asks before making a session in a task with none open", () => {
        const target = {
            kind: "task",
            project: "storefront",
            task: "shop-142",
            put_away: false,
        } as const;
        expect(linkStep(target, projects, now)).toEqual({
            kind: "ask",
            ask: { target, step: { kind: "new-session", project: "storefront", task: "shop-142" } },
        });
    });

    it("asks about a task put away: to open its session, or bring it back with none open", () => {
        const target = {
            kind: "task",
            project: "storefront",
            task: "dark-mode",
            put_away: true,
        } as const;
        expect(linkStep(target, projects, now)).toEqual({
            kind: "ask",
            ask: { target, step: { kind: "open", sessionId: 7 } },
        });
        const empty = { ...target, task: "gone-quiet" };
        expect(linkStep(empty, projects, now)).toEqual({
            kind: "ask",
            ask: {
                target: empty,
                step: { kind: "bring-back", project: "storefront", task: "gone-quiet" },
            },
        });
    });

    it("says what it asks, and what its button does", () => {
        const closed = {
            kind: "session",
            session_id: 14,
            project: "storefront",
            task: "dark-mode",
            closed: true,
        } as const;
        expect(
            linkAskSaid({ target: closed, step: { kind: "reopen", sessionId: 14 } }, plain),
        ).toEqual({
            title: "Session 14 is closed",
            body: "A link opened storefront / dark-mode. Reopen puts it back and opens it. No agent starts.",
            go: "Reopen",
        });
        const task = {
            kind: "task",
            project: "storefront",
            task: "shop-142",
            put_away: false,
        } as const;
        const said = linkAskSaid(
            {
                target: task,
                step: { kind: "new-session", project: "storefront", task: "shop-142" },
            },
            plain,
        );
        expect(said.title).toBe("shop-142 has no open session");
        expect(said.go).toBe(plain.newSession);
    });
});

describe("writing a link", () => {
    it("writes the same links as the core", () => {
        expect(linkTo({ kind: "session", sessionId: 12 })).toBe("swarmed://session/12");
        expect(linkTo({ kind: "task", project: "shop", task: "fix-login" })).toBe(
            "swarmed://open/shop/fix-login",
        );
        expect(linkTo({ kind: "repository", project: "shop" })).toBe("swarmed://open/shop");
    });

    it("encodes each name", () => {
        expect(linkTo({ kind: "task", project: "a/b", task: "c d" })).toBe(
            "swarmed://open/a%2Fb/c%20d",
        );
    });
});
