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
//   the agent and the model, only where they are offered (`linkedMind`), and never supervision;
//   beside typed text, even a link with no text waits before it picks anything.
//
// Nothing a link does sends, starts an agent, makes a task or session, or changes the tree
// until the user presses a button. Its text is plain: a token that would make a mention, name a
// pull request, an element or a paste is written so that it no longer is one (`untokened`).
//
// A link never gives the keyboard to anything: what it puts on screen waits to be clicked into.
// One that comes while the user is busy changes nothing on screen: it is held, with a notice to
// show it or dismiss it (`linkWhen`, `linkHeldSaid`).

import type { AgentInfo, LinkOpened, LinkTarget, Project } from "./api/types";
import { CHATS, placeName } from "./chats";
import { modelEntry, modelName, modelsFor } from "./models";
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
     * Whether its text went into the box, which held nothing else, and its agent and model may
     * be picked; otherwise it waits beside what was typed for the user to replace it, add it
     * below or dismiss, or, with no text, to use its agent and model or dismiss.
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

/**
 * What the user does with a link that waits beside what they typed: put its text in place of
 * that or below it, use only its agent and model, or dismiss it.
 */
export type LinkTake = "replace" | "below" | "use" | "dismiss";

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

/** Whether a link asks for an agent or a model. */
function picks(link: Pick<LinkedDraft, "agent" | "model">): boolean {
    return link.agent !== null || link.model !== null;
}

/**
 * What New task's box holds once a `new` link comes, with `typed` in it. An empty box takes the
 * link's text, marked as placed; one with something typed keeps it, and the link waits beside
 * it, in the place of any that waited there before. A link with no text leaves the box as it
 * is: beside typed text it waits too if it asks for an agent or a model, which would otherwise
 * change under the user's own words; else it is placed, as there is nothing it could change.
 */
export function linkArrived(typed: string, link: Omit<LinkedDraft, "placed">): Linked {
    const text = untokened(link.text);
    const held = { ...link, text };
    const typedSomething = typed.trim() !== "";
    if (text.trim() === "") {
        return { text: typed, linked: { ...held, placed: !(typedSomething && picks(held)) } };
    }
    if (!typedSomething) {
        return { text, linked: { ...held, placed: true } };
    }
    return { text: typed, linked: { ...held, placed: false } };
}

/**
 * What New task's box holds once the user takes a link that waits beside `typed`: its text in
 * place of what was typed, or below it, or only its agent and model, each placed; or dismissed,
 * which leaves the box as it is and the link gone. A link with no text never empties the box.
 */
export function linkTaken(typed: string, linked: LinkedDraft, how: LinkTake): Linked {
    if (how === "dismiss") {
        return { text: typed, linked: null };
    }
    const placed = { ...linked, placed: true };
    if (how === "use" || linked.text.trim() === "") {
        return { text: typed, linked: placed };
    }
    const text = how === "replace" ? linked.text : withMessage(typed, linked.text);
    return { text, linked: placed };
}

/** How the note under the box shows a link held beside it: placed, waiting, or not at all. */
export function linkShown(linked: LinkedDraft | null): "placed" | "waiting" | null {
    if (linked === null) {
        return null;
    }
    return linked.placed ? "placed" : "waiting";
}

/**
 * Whether a link placed in a box is let go as the user edits it from `before` to `after`: once
 * they empty by hand a box that held something, the note from the link is done, and does not
 * come back over what they type next.
 */
export function linkEmptied(before: string, after: string, linked: LinkedDraft | null): boolean {
    return linked?.placed === true && before.trim() !== "" && after.trim() === "";
}

/** An agent and a model in a sentence, each quoted where given: `the agent “x” and the model “y”`. */
function picksSaid(agent: string | null, model: string | null, words: Words): string {
    const named = [
        ...(agent === null ? [] : [`the ${words.terms.agent} “${agent}”`]),
        ...(model === null ? [] : [`the ${words.terms.model} “${model}”`]),
    ];
    return named.join(" and ");
}

/**
 * What the note under the box says first of a link held beside it. Placed: that the box's text
 * came from a link, or with no text that New task was opened by one, and that nothing was sent.
 * Waiting: that its text is kept apart from what was typed, or with no text, what it asks for
 * and that nothing is picked until it is used.
 */
export function linkNoteSaid(linked: LinkedDraft, words: Words): string {
    const blank = linked.text.trim() === "";
    if (linked.placed) {
        return blank
            ? "Opened from a link: nothing was sent."
            : "From a link: nothing was sent. Read it before you send it.";
    }
    if (!blank) {
        return "A link brought this, kept apart from what you typed. Nothing was sent.";
    }
    const asked = picksSaid(linked.agent, linked.model, words);
    return `A link asks for ${asked}. Nothing is picked until you use it, and nothing was sent.`;
}

/** The button that uses only a waiting link's agent and model, by what it asks for. */
export function linkUseSaid(linked: Pick<LinkedDraft, "agent" | "model">, words: Words): string {
    const { agent, model } = words.terms;
    if (linked.agent !== null && linked.model !== null) {
        return `Use its ${agent} and ${model}`;
    }
    return `Use its ${linked.agent === null ? model : agent}`;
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

/** The agent and model a link chose, by the names they are shown by; `null` for none chosen. */
export interface LinkChose {
    agent: string | null;
    model: string | null;
}

/** What a link's agent and model come to in New task: what is chosen, and what is not. */
export interface LinkedMind {
    /** The agent to choose; `null` to leave the one chosen. */
    agent: string | null;
    /** The model to choose on that agent, by its value; `null` to leave it as it is. */
    model: string | null;
    /** Those, by the names they are shown by, for the note. */
    chose: LinkChose;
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
    const list = modelsFor(runs, account);
    let model: string | null = null;
    if (link.model !== null) {
        const known = list.models.length > 0;
        model = known ? (modelEntry(list, link.model)?.value ?? null) : link.model;
        if (model === null) {
            notChosen.push({ kind: "model", model: link.model, agent: runs?.name ?? chosen });
        }
    }
    const chose = {
        agent: listed?.name ?? null,
        model: model === null ? null : modelName(list, model),
    };
    return { agent: listed?.id ?? null, model, chose, notChosen };
}

/** The line under the note of a link placed in the box that names what it chose; none for nothing. */
export function linkChoseSaid(chose: LinkChose, words: Words): string[] {
    if (chose.agent === null && chose.model === null) {
        return [];
    }
    return [`The link chose ${picksSaid(chose.agent, chose.model, words)}.`];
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

/** What the window does with a link as it comes: open it now, or hold it for the user. */
export type LinkWhen = "now" | "hold";

/**
 * Whether a link is opened as it comes or held, with the keyboard `idle` (`focusIsIdle`): one
 * that would change what is shown, or ask about it, waits while the user is busy (something
 * typed, the terminal or a control has the keyboard), so that it neither moves what they work
 * on nor takes their next key; it is shown when they ask. One refused only says so, at once.
 */
export function linkWhen(opened: LinkOpened, idle: boolean): LinkWhen {
    const changes = opened.target !== null && opened.refused === null;
    return changes && !idle ? "hold" : "now";
}

/** What a link names, in the words of the notice that holds it. */
function linkNamed(target: LinkTarget, words: Words): string {
    switch (target.kind) {
        case "new_task":
            return `a draft in ${words.startTask}, in ${placeName(linkHome(target), words)}`;
        case "repository":
            return placeName(target.project, words);
        case "task":
            return `${placeName(target.project, words)} / ${target.task}`;
        case "session":
            return `${words.session} ${target.session_id}, in ${placeName(target.project, words)} / ${target.task}`;
    }
}

/** What the notice of a link held while the user was busy says: what it names, and that it waits. */
export function linkHeldSaid(target: LinkTarget, words: Words): string {
    return `A link came in for ${linkNamed(target, words)}. Nothing changes until you show it.`;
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
