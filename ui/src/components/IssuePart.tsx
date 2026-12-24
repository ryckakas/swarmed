import { useEffect, useState } from "react";
import { api } from "../api";
import type { Issue, IssueRef, IssueSource, Task } from "../api/types";
import { problemOf } from "../branchPrefix";
import {
    elsewhereSaid,
    type IssuesTarget,
    issueSaid,
    taskIssueRef,
    taskIssueWhere,
    taskIssueWords,
} from "../issues";
import { useStore } from "../store";
import { FoldBody, FoldButton, usePanelFolded } from "./PanelFold";

/**
 * The issue a task is for as read now, or why it could not be; both `null` while it is read.
 * For a Linear or Jira issue, also where its repository lists its issues from now, which says
 * whether the Issues view can read it: `undefined` while that is read, `null` where it could not
 * be (the view is offered then, and says what it can).
 */
interface IssueNow {
    issue: Issue | null;
    problem: string | null;
    source: IssueSource | null | undefined;
}

/**
 * The issue a task was started for, in the task panel: its number, or its Linear or Jira key,
 * whether it is still open, and its title, read from where it is when the panel opens, with ways
 * to read it whole. A Linear or Jira issue whose repository lists its issues from elsewhere now
 * is said to be so, and is opened on its tracker only, as the Issues view would refuse its key;
 * Read it's room is held until that is known. The ways to read it fold away under what is said
 * of it. Nothing for a task that is for none.
 */
export function IssuePart({ project, task }: { project: string; task: Task }) {
    const ref = taskIssueRef(task);
    const now = useTaskIssue(project, task, ref);
    const showIssues = useStore((state) => state.showIssues);
    const report = useStore((state) => state.report);
    const folded = usePanelFolded("issue", task.id);
    if (ref === null) {
        return null;
    }
    const said = issueSaid(ref, now.issue);
    const where = now.source === undefined ? null : taskIssueWhere(task, now.source);
    const elsewhere =
        where === "elsewhere" && now.source ? elsewhereSaid(task, now.source, project) : null;
    return (
        <div className="panel-issue" data-state={now.issue?.state}>
            <p className="panel-issue-said">
                <FoldButton part="issue" id={task.id} what="the ways to read the issue" said={said}>
                    {said}
                    {elsewhere !== null && (
                        <span className="panel-issue-problem"> ({elsewhere})</span>
                    )}
                    {now.problem !== null && (
                        <span className="panel-issue-problem"> (not read: {now.problem})</span>
                    )}
                </FoldButton>
            </p>
            <FoldBody folded={folded}>
                <div className="panel-actions">
                    {/* Read it's room, unseen, until it is known whether the view can read it. */}
                    {where === null && (
                        <span className="button panel-issue-unseen" aria-hidden="true">
                            Read it
                        </span>
                    )}
                    {where === "view" && (
                        <button
                            type="button"
                            className="button"
                            onClick={() => showIssues({ project, issue: ref })}
                        >
                            Read it
                        </button>
                    )}
                    {now.issue && (
                        <button
                            type="button"
                            className="button"
                            title={`Opens ${now.issue.url}`}
                            onClick={() => now.issue && api.openLink(now.issue.url).catch(report)}
                        >
                            Open on {taskIssueWords(task)}
                        </button>
                    )}
                </div>
            </FoldBody>
        </div>
    );
}

/**
 * Shows the issue a task was started for, as its badge in the sidebar does: in the repository's
 * Issues view where it can be read there (`taskIssueWhere`), else on its tracker, at the address
 * the task's issue is read with. Rejects with why it could not be.
 */
export async function showTaskIssue(
    project: string,
    task: Task,
    show: (target: IssuesTarget) => void,
): Promise<void> {
    const ref = taskIssueRef(task);
    const source =
        task.tracker_issue === null
            ? null
            : await api.projectIssueSource(project).catch(() => null);
    if (taskIssueWhere(task, source) === "view") {
        show({ project, issue: ref });
        return;
    }
    const issue = await api.taskIssue(project, task.name);
    if (issue !== null) {
        await api.openLink(issue.url);
    }
}

/**
 * The task's issue, read once each time the panel shows the task, and for a Linear or Jira
 * issue where the repository lists its issues from now.
 */
function useTaskIssue(project: string, task: Task, ref: IssueRef | null): IssueNow {
    const tracked = task.tracker_issue !== null;
    const unread: IssueNow = { issue: null, problem: null, source: tracked ? undefined : null };
    const [now, setNow] = useState<IssueNow>(unread);
    // biome-ignore lint/correctness/useExhaustiveDependencies: read again only for another task or issue
    useEffect(() => {
        setNow(unread);
        if (ref === null) {
            return;
        }
        let current = true;
        const change = (part: Partial<IssueNow>) =>
            current && setNow((before) => ({ ...before, ...part }));
        api.taskIssue(project, task.name)
            .then((issue) => change({ issue, problem: null }))
            .catch((error: unknown) => change({ issue: null, problem: problemOf(error) }));
        if (tracked) {
            api.projectIssueSource(project)
                .then((source) => change({ source }))
                .catch(() => change({ source: null }));
        }
        return () => {
            current = false;
        };
    }, [project, task.name, ref]);
    return now;
}
