import { useMemo } from "react";
import type { Project, Session, Task, Turn } from "../api/types";
import { type MemberTask, membersOf } from "../groups";
import { CONVERSATION_SHOWN, useStore } from "../store";
import {
    type ChangesRead,
    type Shown,
    type Source,
    sourceOf,
    useChanges,
    useFilesVersion,
    useTurnShown,
    useTurns,
} from "../useChanges";

/** What the Changes tab lists: whose changes they are, and what was read of them. */
export interface Listed {
    /** The task whose changes they are, and whose comments are made on them. */
    task: Task;
    /** A group's repositories, one of which is shown at a time; `null` in any other task. */
    members: MemberTask[] | null;
    /** The repository of `task`. */
    repository: string;
    /** The session's turns, `null` while they are first read, and the one chosen of them. */
    turns: Turn[] | null;
    shown: Shown;
    /** Where they are read; `null` while that is not known yet. */
    source: Source | null;
    read: ChangesRead | string | null;
}

/**
 * What the Changes tab of `session` lists, as the window's own does: the whole of what its task
 * changed or one of its turns, and for a group's task the whole of one repository at a time. It is
 * read over the phone's network only while the tab is `on`, and what was read stays while it is
 * not, for as long as the conversation is open. While it is `held`, as a file open over it hides
 * it, it stays drawn as it is, and is read again once as that ends.
 */
export function useListed(
    session: Session,
    { project, task }: { project: Project; task: Task },
    { on, held }: { on: boolean; held: boolean },
): Listed {
    const projects = useStore((state) => state.projects);
    const chosen = useStore(
        (state) => (state.phoneShows[session.id] ?? CONVERSATION_SHOWN).repository,
    );
    const members = useMemo(
        () => (project.group ? membersOf(projects, task.id) : null),
        [projects, project, task],
    );
    const sessionId = on ? session.id : null;
    const own = useFilesVersion(task);
    const turns = useTurns(sessionId, own.version, held);
    const shown = useTurnShown(sessionId, turns);
    const member = members?.find(({ repository }) => repository.name === chosen) ?? members?.[0];
    const of = shown === null && member ? member : { repository: project, task };
    const theirs = useFilesVersion(of.task);
    const source = sourceOf(of.repository.name, of.task.name, shown);
    const read = useChanges(on ? source : null, theirs.version, held);
    return { task: of.task, members, repository: of.repository.name, turns, shown, source, read };
}
