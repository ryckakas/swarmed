import { api } from "../api";
import { AnswerGone, AnswerLost, LinkError, NotSent } from "../api/client";
import type {
    AccountChoice,
    EnvironmentChoice,
    Session,
    SessionSetup,
    TaskNaming,
} from "../api/types";
import { newTaskPlace } from "../chats";
import { handOver } from "../components/handOver";
import {
    modelNames,
    NAMING,
    reportStartFailed,
    startBranch,
    startOf,
    taskBase,
    taskStarted,
} from "../components/startTask";
import { orLost } from "../foundLate";
import { type Asked, type Press, startLost, startsAnew, wordsLeave } from "../lostStarts";
import { mentionsAsWords } from "../mentions";
import { marked, startGoes } from "../onTheirWay";
import { expandTokens, forgetTokens, tokensAgain } from "../pastes";
import { type NewPlace, placeKey, startHeld, wordsAt } from "../phoneNew";
import { githubRead, isMaking, NO_DRAFT } from "../sending";
import { hookKey, useStore } from "../store";
import { bringBack } from "../takeBack";
import { repositoryOf, uniqueTaskName } from "../tree";
import { isInFront } from "./inFront";

// What a press on New's Start does. It goes on by itself, whatever the phone shows meanwhile: how
// it stands is in the store (`creating`, `newStarted`), for New to say as it is on screen again.
//
// Nothing goes out late. The Mac first thinks of a name, which can take half a minute, and a phone
// can lose the link in that time. So a start whose link was lost since the press is not sent, up
// again or not, and the words are there to press again. The window's New task goes on without a
// name instead: its link is never lost. And one whose answer was lost is `lostStarts.ts`'s from that
// moment on (`orLost`), which sends nothing: found out a minute later, the words for a session in a
// task would go to its agent long after the press.

/** All that is chosen for a start, as New shows it when Start is pressed. */
export interface NewSetup {
    /** The existing branch it starts on; `null` for a new one, and for what has none. */
    branch: string | null;
    environment: EnvironmentChoice;
    account: AccountChoice;
    setup: SessionSetup;
}

/**
 * Starts what stands in the box of `place`, set up as `how` says: once, however often it is
 * pressed before that is there. Nothing while the box has no words, or photos are made for it.
 */
export function pressStart(place: NewPlace, how: NewSetup) {
    const state = useStore.getState();
    const words = wordsAt(state, place);
    if (startHeld(state, place) || isMaking(words) || words.text.trim() === "") {
        return;
    }
    // Before anything is awaited: the next tap of the same frame finds it.
    state.noteCreating(placeKey(place), NAMING);
    startsAnew(place);
    const tasks = state.projects.find((project) => project.name === place.home)?.tasks ?? [];
    const sessions = tasks.find(({ id }) => id === place.task)?.sessions ?? [];
    const before = (place.task === undefined ? tasks : sessions).map(({ id }) => id);
    void started({ place, words, before: new Set(before) }, how);
}

async function started(press: Press, how: NewSetup) {
    const { noteCreating } = useStore.getState();
    /** The task or the chat, once the Mac was asked for it. */
    let task: Asked | null = null;
    let session: Session;
    try {
        session = await (press.place.task === undefined
            ? taskFor(press, how, (asked) => {
                  task = asked;
              })
            : sessionFor(press, how));
    } catch (error) {
        if (error instanceof AnswerLost || error instanceof AnswerGone) {
            void startLost(api, press, task, error).catch(refused);
        } else {
            await refused(error);
        }
        noteCreating(placeKey(press.place), null);
        return;
    }
    await isThere(press, session).catch(useStore.getState().report);
}

/** Says why nothing was started, and reads the tree again. */
async function refused(error: unknown) {
    reportStartFailed(error);
    await useStore.getState().refresh(api);
}

/** Starts a task or a chat with the words of `press`, and says by `asked` as what and when. */
async function taskFor(
    press: Press,
    how: NewSetup,
    asked: (task: Asked) => void,
): Promise<Session> {
    const { place, words } = press;
    const { home } = place;
    const { newTaskIssues, newTaskPulls, noteCreating, forgetHookLine } = useStore.getState();
    const [issue, pull] = [newTaskIssues[home] ?? null, newTaskPulls[home] ?? null];
    const branch = startBranch(pull, how.branch);
    const naming = modelNames(branch, pull)
        ? await sinceThePress(() => namedFor(home, words.text, how))
        : null;
    // The names taken by now, not those as it was pressed: the core steps past them, but then what
    // is said meanwhile names another.
    const { repository, taken } = newTaskPlace(useStore.getState().projects, home, null);
    const base = naming?.name ?? (taskBase(pull, branch, words.text) || "task");
    const name = uniqueTaskName(base, taken);
    forgetHookLine(hookKey(home, name));
    noteCreating(home, name);
    const { environment, account, setup } = how;
    const typed = { home, repository: repository?.name, draft: words, issue, pull };
    const title = naming?.title ?? null;
    const start = startOf(typed, { name, title, branch, environment, account, setup });
    await sinceThePress(() => githubRead(api, home, start.github));
    asked({ name, at: Date.now() });
    const { session } = await asStart(press, name, taskStarted(start));
    return session;
}

/**
 * What `call` answers, which starts what `press` is for: a task by its `name`, or a session. Over as
 * soon as its answer was lost (`orLost`). From when it goes out, it is known by the name it goes by.
 */
function asStart<T>({ place, words, before }: Press, name: string | null, call: Promise<T>) {
    api.remote?.whenNamed(call, (press) =>
        startGoes(placeKey(place), { press: marked(press), name, before: [...before], words }),
    );
    return orLost(api, call);
}

/** What the agent calls a task with these words, or `null` where it gives it no name. */
function namedFor(home: string, text: string, how: NewSetup): Promise<TaskNaming | null> {
    const prompt = mentionsAsWords(text.trim());
    return api.taskNameFor(home, prompt, how.setup.agent, how.account).catch((error: unknown) => {
        if (error instanceof LinkError) {
            throw error;
        }
        // Named after its words then, as in the window.
        return null;
    });
}

/**
 * What `asks` gives, which is only asked before anything starts: a link lost meanwhile ends the
 * start as not sent, though the answer may have come all the same.
 */
async function sinceThePress<T>(asks: () => Promise<T>): Promise<T> {
    let lost = false;
    const stop = useStore.subscribe(({ link }) => {
        lost ||= !link.up;
    });
    try {
        const answer = await asks();
        if (lost) {
            throw new NotSent();
        }
        return answer;
    } catch (error) {
        throw error instanceof LinkError ? new NotSent() : error;
    } finally {
        stop();
    }
}

/** Makes the session of a task the words of `press` are for. */
async function sessionFor(press: Press, how: NewSetup): Promise<Session> {
    const { place } = press;
    const { projects } = useStore.getState();
    const home = projects.find((project) => project.name === place.home);
    const task = home?.tasks.find(({ id }) => id === place.task);
    if (task === undefined) {
        throw new Error("The task is not there any more.");
    }
    return asStart(press, null, api.sessionNew(place.home, task.name, how.setup));
}

/**
 * `session` is there. The words leave New, those for a session in a task through its message box
 * (`handOver`), which has its own ways for one that does not get through. Then its conversation
 * opens, if New still shows the place it was started from with nothing over it; else nothing comes
 * up under a finger that is on something else by now, and New says that it started.
 */
async function isThere(press: Press, session: Session) {
    const { place, words } = press;
    const inTask = place.task !== undefined;
    const left = wordsLeave(press);
    if (inTask) {
        // Where they were written on in New, both boxes hold them: each with pastes and quotes of
        // its own then, as those of the message are forgotten once it is sent.
        const text = left ? words.text : tokensAgain(expandTokens(words.text));
        bringBack(session.id, { ...words, text });
    } else if (left) {
        forgetTokens(words.text);
    }
    const { refresh, open, noteStarted, noteCreating } = useStore.getState();
    await refresh(api);
    if (inTask) {
        const { drafts, projects } = useStore.getState();
        void handOver(session.id, drafts[session.id] ?? NO_DRAFT, {
            touch: true,
            // Nothing was said in it: all it can start with is a message to its agent.
            commands: [],
            repository: repositoryOf(projects, session),
        });
    }
    noteCreating(placeKey(place), null);
    if (isInFront(placeKey(place))) {
        await open(api, session.id);
    } else {
        noteStarted(place, { known: "there", session: session.id, lost: false, unsent: false });
    }
}
