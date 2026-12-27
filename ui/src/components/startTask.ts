import { api } from "../api";
import { AnswerGone } from "../api/client";
import type {
    AccountChoice,
    EnvironmentChoice,
    SessionSetup,
    TaskNaming,
    TaskStarted,
    TrackerIssue,
} from "../api/types";
import { andLate } from "../foundLate";
import { githubOf } from "../githubMentions";
import { type IssueLink, linkedIssue } from "../issues";
import { mentionedIn, mentionsAsWords } from "../mentions";
import { expandTokens } from "../pastes";
import { removedWhileSetUp } from "../removal";
import { type PullLink, pullTaskBase } from "../reviewing";
import type { Draft } from "../sending";
import { useStore } from "../store";
import { taskNameForPrompt, taskNameFrom } from "../tree";

// How a new task or a chat starts, apart from how that is drawn: the window's New task
// (`NewTask.tsx`) and the phone screens' New (`phone/New.tsx`) both name and start one here.

/** Stands for the task's name while it is still being thought of. */
export const NAMING = "";

/**
 * What a new task is named after: a pull request's branch, an existing branch, or the prompt;
 * a session the prompt mentions is named by its title's words, not by its token.
 */
export function taskBase(pull: PullLink | null, from: string | null, prompt: string): string {
    if (pull) {
        return taskNameFrom(pullTaskBase(pull));
    }
    return from === null ? taskNameForPrompt(mentionsAsWords(prompt)) : taskNameFrom(from);
}

/** The branch a new task starts from: none of its own for a pull request's. */
export function startBranch(pull: PullLink | null, asked: string | null): string | null {
    return pull ? null : asked;
}

/** Whether a model names the new task: only one on a new branch of its own. */
export function modelNames(from: string | null, pull: PullLink | null): boolean {
    return from === null && pull === null;
}

/** The number of the pull request a new task is for; `null` for none. */
export function numberOf(link: { number: number } | null): number | null {
    return link === null ? null : link.number;
}

/**
 * What `agent`, which the task is to run on, calls it, on the account it is to run on, or
 * `null` to name it after the prompt. Never fails a send.
 */
export async function named(
    project: string,
    prompt: string,
    agent: string | null,
    account: AccountChoice,
): Promise<TaskNaming | null> {
    return api.taskNameFor(project, prompt, agent, account).catch(() => null);
}

export interface Start {
    project: string;
    name: string;
    /** The first session's title, if the task was named by a model. */
    title: string | null;
    branch: string | null;
    /** The environment of the project to set the task up in. */
    environment: EnvironmentChoice;
    /** The account the task runs on; each variant's task too. */
    account: AccountChoice;
    setup: SessionSetup;
    prompt: string;
    /** The files the first message points the agent at. */
    files: string[];
    /** The sessions the first message mentions. */
    sessions: number[];
    /** The pull requests and issues the first message mentions, by number. */
    github: number[];
    /** Images pasted into the first message, in base64. */
    images: string[];
    /** The number of the repository's GitHub issue the task is for, if any. */
    issue: number | null;
    /** The Linear or Jira issue the task is for, by its key, if any. */
    tracker_issue: TrackerIssue | null;
    /** The number of the repository's pull request the task works on, if any. */
    pull: number | null;
}

/** What was typed for a new task or a chat, and what that is for. */
export interface Typed {
    /** The repository or the group it goes to, or the chats. */
    home: string;
    /** The repository whose pull requests and issues it can mention; none for a chat or a group. */
    repository: string | undefined;
    draft: Draft;
    issue: IssueLink | null;
    pull: PullLink | null;
}

/** What starts the task that `typed` describes, called and set up as `how` says. */
export function startOf(
    { home, repository, draft, issue, pull }: Typed,
    how: Pick<Start, "name" | "title" | "branch" | "environment" | "account" | "setup">,
): Start {
    const { text, files, images } = draft;
    return {
        ...how,
        project: home,
        prompt: expandTokens(text.trim()),
        files,
        sessions: mentionedIn(text),
        github: githubOf(text, repository),
        // Kept by the core as the session's own, once there is a session.
        images: images.map((image) => image.data),
        // GitHub's by its number, or a tracker's by its key.
        ...linkedIssue(issue),
        pull: numberOf(pull),
    };
}

/**
 * Says why a task could not be started, unless it was removed while it was set up: the user
 * did that on purpose, and the prompt is still in the box.
 */
export function reportStartFailed(error: unknown) {
    if (!removedWhileSetUp(error)) {
        useStore.getState().report(error);
    }
}

/**
 * Starts the task and its first session, which the core makes at once with the prompt waiting
 * for the task's setup: the session shows the setup as it goes, and the prompt goes once it is
 * done. The core may have stepped past a name that is taken, to `name-2` and so on. The very
 * promise `api` returned, by which it is told that its answer was lost (`foundLate.ts`).
 */
export function taskStarted(start: Start): Promise<TaskStarted> {
    const { project, name, title, setup, prompt, files, sessions, github, images, issue, pull } =
        start;
    const { environment, account, tracker_issue } = start;
    const how = { branch: start.branch, environment, account, setup, title };
    const begun = { ...how, prompt, files, sessions, github, images, issue, tracker_issue, pull };
    return api.taskStart(project, name, begun);
}

/**
 * Starts the task (`taskStarted`), and opens its session if asked to. Resolves to whether that was
 * found out late, its answer lost, so that nothing more is to be started after it. One the Mac
 * started and knows no more of is started all the same: that is said, and the tree shows it.
 */
export async function startTask(start: Start, show: boolean): Promise<boolean> {
    const { refresh, open, report } = useStore.getState();
    try {
        const { answer, late } = await andLate(api, taskStarted(start));
        await refresh(api);
        if (show) {
            await open(api, answer.session.id);
        }
        return late;
    } catch (error) {
        if (!(error instanceof AnswerGone)) {
            throw error;
        }
        report(error);
        await refresh(api);
        return true;
    }
}
