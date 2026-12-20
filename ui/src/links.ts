// `swarmed://` links, as the window takes them and writes them. The core parses and resolves a
// link (`links.rs`); the window opens what it names, and never more: a link is anyone's text,
// from any web page or message, so it opens and fills, and never acts. Pure, so it can be
// tested; the store does what these say (`drainLinks`).
//
// - `swarmed://open/REPO` opens the repository's New task, as the palette's Go to does.
// - `swarmed://open/REPO/TASK` opens the task's first open session; a task put away, or with
//   none open, is asked about first (`linkStep`).
// - `swarmed://session/ID` opens the session; a closed one is asked about first.
// - `swarmed://new/REPO?q=TEXT` (`swarmed://new?q=TEXT` for a chat) fills New task's box for the
//   user to read and send. Text already in the box is never replaced: the link's waits beside
//   it, to replace it, add it below or dismiss (`linkArrived`, `linkTaken`). It may preselect
//   the agent and the model, only where they are offered (`linkedMind`), and never supervision.
//
// Nothing a link does sends, starts an agent, makes a task or session, or changes the tree
// until the user presses a button. Its text is plain: a token that would make a mention, name a
// pull request, an element or a paste is written so that it no longer is one (`untokened`).

import type { AgentInfo, LinkTarget, Project } from "./api/types";
import { CHATS, placeName } from "./chats";
import { modelEntry, modelsFor } from "./models";
import { firstOpen, type GoStep } from "./palette";
import { withMessage } from "./pulls";
import type { Words } from "./wording";

/** A `new` link, as the core resolved it. */
export type NewLink = Extract<LinkTarget, { kind: "new_task" }>;

/** A link that opens a place, not New task with a draft. */
export type PlaceLink = Exclude<LinkTarget, { kind: "new_task" }>;

/**
 * A `new` link's draft, held beside New task's box of one repository or of the chats, by that
 * box's name, in memory only (`newTaskLinked`): what it brought, and whether that is in the box.
 */
export interface LinkedDraft {
    /** The link's text, as it goes into the box (`untokened`). */
    text: string;
    /** The agent it asked for, by its id; `null` for none. */
    agent: string | null;
    /** The model it asked for, by its value; `null` for none. */
    model: string | null;
    /** The parameters the core left out of it, by name. */
    ignored: string[];
    /**
     * Whether its text went into the box, which held nothing else; otherwise it waits beside
     * what was typed for the user to replace it, add it below, or dismiss.
     */
    placed: boolean;
    /** Which link it was, counted as links come: a newer one counts higher. */
    at: number;
}

/** What New task's box holds after a link comes or is taken, and the link still held beside it. */
export interface Linked {
    text: string;
    linked: LinkedDraft | null;
}

/** What the user does with a link's text that waits beside what they typed. */
export type LinkTake = "replace" | "below" | "dismiss";

/** The box a `new` link fills: its repository's, or the chats'. */
export function linkHome(link: NewLink): string {
    return link.project ?? CHATS;
}

/**
 * The tokens the box reads things from (`mentions.ts`, `githubMentions.ts`, `elements.ts`,
 * `pastes.ts`): a `[` then `@` or `#` and a digit, `Element ` and a digit, `Pasted text #`, or
 * `Quote #`, up to its `]`.
 */
const TOKEN_LIKE = /\[(?=@\d|#\d|Element \d|Pasted text #|Quote #)([^\]\n]*)\]/g;

/**
 * `text` with every token the box would read something from written with round brackets, so
 * that it says the same and reads as words: a link's text makes no mention, names no pull
 * request or element, and brings in no paste.
 */
export function untokened(text: string): string {
    return text.replace(TOKEN_LIKE, "($1)");
}

/**
 * What New task's box holds once a `new` link comes, with `typed` in it. An empty box takes the
 * link's text, marked as placed; one with something typed keeps it, and the link waits beside
 * it, in the place of any that waited there before. A link with no text has nothing to wait
 * with: it is placed, and the box keeps what it holds.
 */
export function linkArrived(typed: string, link: Omit<LinkedDraft, "placed">): Linked {
    const text = untokened(link.text);
    const held = { ...link, text };
    if (text.trim() === "") {
        return { text: typed, linked: { ...held, placed: true } };
    }
    if (typed.trim() === "") {
        return { text, linked: { ...held, placed: true } };
    }
    return { text: typed, linked: { ...held, placed: false } };
}

/**
 * What New task's box holds once the user takes a link that waits beside `typed`: its text in
 * place of what was typed, or below it, either way placed; or dismissed, which leaves the box
 * as it is and the link gone.
 */
export function linkTaken(typed: string, linked: LinkedDraft, how: LinkTake): Linked {
    switch (how) {
        case "replace":
            return { text: linked.text, linked: { ...linked, placed: true } };
        case "below":
            return { text: withMessage(typed, linked.text), linked: { ...linked, placed: true } };
        case "dismiss":
            return { text: typed, linked: null };
    }
}

/**
 * How the note under the box shows a link held beside it: placed, waiting, or not at all, once
 * the box it was placed in has been emptied by hand.
 */
export function linkShown(typed: string, linked: LinkedDraft | null): "placed" | "waiting" | null {
    if (linked === null) {
        return null;
    }
    if (!linked.placed) {
        return "waiting";
    }
    const emptied = typed.trim() === "" && linked.text.trim() !== "";
    return emptied ? null : "placed";
}

/** What a link to a place does at once: open a session, or a repository's New task. */
export type LinkGo = Extract<GoStep, { kind: "open" } | { kind: "new-task" }>;

/**
 * A link to a place that is asked about before anything changes: a closed session, a task put
 * away or with no open session. `step` is what the dialog's button does, as the palette's Go to
 * would do it.
 */
export interface LinkAsk {
    target: Exclude<PlaceLink, { kind: "repository" }>;
    step: GoStep;
}

/** What a link to a place does: go there at once, or ask first. */
export type LinkStep = { kind: "go"; step: LinkGo } | { kind: "ask"; ask: LinkAsk };

/**
 * What a link to a place does, by the tree `projects` as read at `now`: a repository opens its
 * New task; an open session opens; a closed one asks to reopen it. A task opens its first open
 * session in the sidebar's order (`firstOpen`); put away, it asks first, to open that session
 * or, with none open, to bring it back with a new one; with none open, it asks to make one.
 */
export function linkStep(target: PlaceLink, projects: Project[], now: number): LinkStep {
    if (target.kind === "repository") {
        return { kind: "go", step: { kind: "new-task", project: target.project } };
    }
    if (target.kind === "session") {
        const sessionId = target.session_id;
        return target.closed
            ? { kind: "ask", ask: { target, step: { kind: "reopen", sessionId } } }
            : { kind: "go", step: { kind: "open", sessionId } };
    }
    const project = projects.find((one) => one.name === target.project);
    const task = project?.tasks.find((one) => one.name === target.task && !one.archived);
    const first = task && firstOpen(task, now);
    if (first && !target.put_away) {
        return { kind: "go", step: { kind: "open", sessionId: first.id } };
    }
    const place = { project: target.project, task: target.task };
    let step: GoStep = { kind: "new-session", ...place };
    if (first) {
        step = { kind: "open", sessionId: first.id };
    } else if (target.put_away) {
        step = { kind: "bring-back", ...place };
    }
    return { kind: "ask", ask: { target, step } };
}

/** What the dialog for a link asked about says, in the style's words. */
export interface LinkAskSaid {
    title: string;
    body: string;
    /** The button that does `step`. */
    go: string;
}

/** Where a place is: its repository, or the chats, then its task. */
function placeOf(target: LinkAsk["target"], words: Words): string {
    return `${placeName(target.project, words)} / ${target.task}`;
}

/** The button that does a step, in the style's words. */
function goSaid(step: GoStep, words: Words): string {
    switch (step.kind) {
        case "reopen":
            return words.reopen;
        case "bring-back":
            return "Bring back";
        case "new-session":
            return words.newSession;
        default:
            return "Open";
    }
}

/** What the dialog says of a task a link named, by what its button does. */
function taskSaid(step: GoStep, task: string, words: Words): Pick<LinkAskSaid, "title" | "body"> {
    const { session } = words;
    const starts = `No ${words.terms.agent} starts until you send.`;
    if (step.kind === "open") {
        return {
            title: `${task} is put away`,
            body: `Open shows its ${session} and leaves the ${words.terms.task} put away.`,
        };
    }
    if (step.kind === "bring-back") {
        return {
            title: `${task} is put away`,
            body: `It has no open ${session}. Bring back lists it with the others again, with a new ${session}. ${starts}`,
        };
    }
    return {
        title: `${task} has no open ${session}`,
        body: `${words.newSession} makes one. ${starts}`,
    };
}

/**
 * What the dialog for a link asked about says: what the link named and why it is asked, what
 * the button does, and that nothing changes until it is pressed.
 */
export function linkAskSaid(ask: LinkAsk, words: Words): LinkAskSaid {
    const { target, step } = ask;
    const where = `A link opened ${placeOf(target, words)}.`;
    const go = goSaid(step, words);
    if (target.kind === "session") {
        return {
            title: `${words.sessionNumbered(target.session_id)} is closed`,
            body: `${where} ${go} puts it back and opens it. No ${words.terms.agent} starts.`,
            go,
        };
    }
    const said = taskSaid(step, target.task, words);
    return { title: said.title, body: `${where} ${said.body}`, go };
}

/** Something a link asked of New task that is not chosen: an agent not set up, a model not offered. */
export type NotChosen =
    | { kind: "agent"; agent: string }
    | { kind: "model"; model: string; agent: string };

/** What a link's agent and model come to in New task: what is chosen, and what is not. */
export interface LinkedMind {
    /** The agent to choose; `null` to leave the one chosen. */
    agent: string | null;
    /** The model to choose on that agent, by its value; `null` to leave it as it is. */
    model: string | null;
    notChosen: NotChosen[];
}

/**
 * What a link asks of New task's agent and model, with `agents` as read and `chosen` the agent
 * chosen now, on account `account` (`null`: the main one): the agent only if it is listed, and
 * the model only if that agent offers it there (`modelsFor`, by its value or the id an alias
 * stands for), else each is named as not chosen. A list with no models is not known, and takes
 * the model as it is, as `modelKept` does. Supervision is never asked of a link.
 */
export function linkedMind(
    link: Pick<LinkedDraft, "agent" | "model">,
    agents: AgentInfo[],
    chosen: string,
    account: string | null,
): LinkedMind {
    const listed = link.agent === null ? undefined : agents.find((one) => one.id === link.agent);
    const notChosen: NotChosen[] =
        link.agent !== null && listed === undefined ? [{ kind: "agent", agent: link.agent }] : [];
    const runs = agents.find((one) => one.id === (listed?.id ?? chosen));
    let model: string | null = null;
    if (link.model !== null) {
        const list = modelsFor(runs, account);
        const known = list.models.length > 0;
        model = known ? (modelEntry(list, link.model)?.value ?? null) : link.model;
        if (model === null) {
            notChosen.push({ kind: "model", model: link.model, agent: runs?.name ?? chosen });
        }
    }
    return { agent: listed?.id ?? null, model, notChosen };
}

/** One thing a link asked for that is not chosen, with why, in the style's words. */
function notChosenSaid(one: NotChosen, words: Words): string {
    return one.kind === "agent"
        ? `the ${words.terms.agent} “${one.agent}”, which is not set up`
        : `the ${words.terms.model} “${one.model}”, which ${one.agent} does not offer here`;
}

/** Names in a sentence: `a`, `a and b`, `a, b and c`. */
function listed(names: string[]): string {
    const last = names.at(-1) ?? "";
    return names.length < 2 ? last : `${names.slice(0, -1).join(", ")} and ${last}`;
}

/**
 * The lines under the note of a link beside New task's box: the parameters the core left out of
 * it, and what it asked for that is not chosen. None for a link that had neither.
 */
export function linkLeftOut(ignored: string[], notChosen: NotChosen[], words: Words): string[] {
    const names = ignored.map((name) => `“${name}”`);
    return [
        ...(names.length === 0 ? [] : [`Left out of the link: ${listed(names)}.`]),
        ...(notChosen.length === 0
            ? []
            : [`Not chosen: ${listed(notChosen.map((one) => notChosenSaid(one, words)))}.`]),
    ];
}

/** A place in Swarmed a link can be copied for. */
export type LinkPlace =
    | { kind: "session"; sessionId: number }
    | { kind: "task"; project: string; task: string }
    | { kind: "repository"; project: string };

/**
 * The link to `place`, written here and at once, so that it can be put on the clipboard in the
 * press that asked for it, which a round trip to the core can outlast. Each name is encoded,
 * though names hold only lowercase letters, digits and hyphens; the core writes the same.
 */
export function linkTo(place: LinkPlace): string {
    switch (place.kind) {
        case "session":
            return `swarmed://session/${place.sessionId}`;
        case "task":
            return `swarmed://open/${encodeURIComponent(place.project)}/${encodeURIComponent(place.task)}`;
        case "repository":
            return `swarmed://open/${encodeURIComponent(place.project)}`;
    }
}
