import { api } from "../api";
import { type AskedOfTheMac, asksTheMac, type SearchStep } from "../searching";
import { useStore } from "../store";
import { isInFront, SEARCH } from "./inFront";

/**
 * Does what the result `key` of the Search tab says. What the Mac is asked for first can take a
 * while: until it has answered nothing else in the list does anything, by the store and not by what
 * is drawn, so that two taps in one frame ask once. Then it opens only if the user is still where
 * they pressed it, with nothing over it, since nothing comes up under a finger that is at something else by now. What went
 * wrong is said at the top of the screen.
 */
export async function goFrom(key: string, step: SearchStep): Promise<void> {
    const { phoneSearch, setPhoneSearch, report } = useStore.getState();
    if (phoneSearch.going !== null) {
        return;
    }
    if (!asksTheMac(step)) {
        opened(step);
        return;
    }
    const from = whereabouts();
    setPhoneSearch({ going: key });
    try {
        const then = await askedOfTheMac(step);
        if (isInFront(SEARCH) && whereabouts().every((one, at) => one === from[at])) {
            opened(then);
        }
    } catch (error) {
        report(error);
    } finally {
        setPhoneSearch({ going: null });
    }
}

type Opens = Exclude<SearchStep, AskedOfTheMac>;

/** Has the Mac do what `step` needs of it, and answers with what is left to do. */
async function askedOfTheMac(step: AskedOfTheMac): Promise<Opens> {
    const { refresh, bringBack } = useStore.getState();
    if (step.kind === "bring-back") {
        const { project, task } = step;
        await bringBack(api, project, task);
        return { kind: "new", project, task };
    }
    const { sessionId } = step;
    await api.sessionReopen(sessionId);
    // Back in the tree before it can be shown.
    await refresh(api);
    return { kind: "open", sessionId };
}

function opened(step: Opens) {
    const { projects, open, report, showPhoneNew } = useStore.getState();
    if (step.kind === "open") {
        open(api, step.sessionId).catch(report);
        return;
    }
    const { project: home, task: name } = step;
    // New knows a task by its id, which none has that was only found by its name.
    const task = projects
        .find((project) => project.name === home)
        ?.tasks.find((one) => one.name === name && !one.archived);
    showPhoneNew(task ? { home, task: task.id } : { home });
}

/** What is on screen, by all that tells one place on the phone screens from another. */
function whereabouts(): unknown[] {
    const { phoneTab, selectedSessionId, searchWords, tidying, fullWindow } = useStore.getState();
    return [phoneTab, selectedSessionId, searchWords, tidying, fullWindow];
}
