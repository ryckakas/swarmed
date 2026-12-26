// The comments on the changes of a conversation's task that are not sent yet, by what goes to the
// agent as one message (`useReview`): one lot for a repository's task. A group's task has one for
// each of its repositories, and one for what was said on a turn of its session, which can be of
// files in several of them. Only one lot is on screen at a time, so whatever names some comments
// here names the rest as well: none is forgotten because another repository is looked at. Pure, so
// that it can be tested.

import type { Project, Task } from "../api/types";
import { membersOf, namesSaid } from "../groups";
import type { ReviewComment } from "../review";
import type { PhoneShows } from "../store";
import type { Source } from "../useChanges";

/** Comments not sent yet that go to the agent together. */
export interface Lot {
    /** The task whose comments they are, as the store keeps them. */
    taskId: number;
    /**
     * What they were made on: the changes of the session's own task, those of one repository of a
     * group's task, or the turns of that task's session.
     */
    on: "task" | "repository" | "turns";
    /** The repository's name, in a group's task; `null` for any other lot. */
    repository: string | null;
    /** The whole of what that task changed. */
    whole: Source;
    comments: ReviewComment[];
}

/** The lots with a comment of `task`, a group's in the order its repositories are shown in. */
export function lotsOf(
    projects: Project[],
    { project, task }: { project: Project; task: Task },
    reviews: Record<number, ReviewComment[]>,
): Lot[] {
    const lot = (on: Lot["on"], of: Project, one: Task): Lot => ({
        taskId: one.id,
        on,
        repository: on === "repository" ? of.name : null,
        whole: { kind: "task", project: of.name, task: one.name },
        comments: reviews[one.id] ?? [],
    });
    const members = project.group ? membersOf(projects, task.id) : [];
    const all = [
        ...members.map((member) => lot("repository", member.repository, member.task)),
        lot(project.group ? "turns" : "task", project, task),
    ];
    return all.filter(({ comments }) => comments.length > 0);
}

/** How many comments `lots` hold together. */
export function countOf(lots: Lot[]): number {
    return lots.reduce((sum, { comments }) => sum + comments.length, 0);
}

/** "1 comment", "3 comments". */
export function commentsSaid(count: number): string {
    return `${count} ${count === 1 ? "comment" : "comments"}`;
}

/** How many lots are named where some are not on screen; more are only counted. */
const NAMED = 2;

/** Where the comments of `lots` are, after how many they are: "in web and on turns". */
function placesSaid(lots: Lot[]): string {
    if (lots.length > NAMED) {
        return "elsewhere";
    }
    return namesSaid(
        lots.map(({ repository }) => (repository === null ? "on turns" : `in ${repository}`)),
    );
}

/**
 * What is said of the comments not sent yet where those of task `taskId` are sent from: how many
 * these are, and that there are others, which stay behind. `null` while there are none at all.
 */
export function unsentSaid(lots: Lot[], taskId: number): string | null {
    const here = countOf(lots.filter((lot) => lot.taskId === taskId));
    const others = lots.filter((lot) => lot.taskId !== taskId);
    const there = countOf(others);
    if (there === 0) {
        return here === 0 ? null : commentsSaid(here);
    }
    const places = placesSaid(others);
    return here === 0
        ? `${commentsSaid(there)} ${places}`
        : `${commentsSaid(here)}, ${there} more ${places}`;
}

/**
 * Whose changes a file commented on opens from, where `shown` are on screen: those, unless its lot
 * is of others. For a comment on a turn of a group's session that is the turn shown, or else the
 * `latest`, or what stands for it where no turn is known: which one it was made on is kept nowhere,
 * and where its line is not in there, what was said of it still is.
 */
export function openedFrom(lot: Lot, shown: Source | null, latest: Source | null): Source | null {
    switch (lot.on) {
        case "task":
            return shown ?? lot.whole;
        case "repository":
            return lot.whole;
        case "turns":
            return shown?.kind === "turn" ? shown : latest;
    }
}

/** What the phone screens show once `comment` of `lot` is gone to, in its file as of `source`. */
export function showingComment(
    lot: Lot,
    source: Source,
    { path, line, side, code }: ReviewComment,
): Partial<PhoneShows> {
    const file = { taskId: lot.taskId, source, path, at: { line, side, code } };
    return lot.repository === null
        ? { tab: "changes", file }
        : { tab: "changes", file, repository: lot.repository };
}
