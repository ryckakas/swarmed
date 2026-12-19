import { openTask } from "../actions";
import type { Task } from "../api/types";
import { type GroupTask, type MemberTask, memberOfSaid, memberRows } from "../groups";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";

/**
 * A group task's Repositories, in the task panel: each member's repository, the branch its
 * worktree was made on, where that worktree is, how its setup stands, and a way to open the
 * member task, whose own panel has its changes, commit, push and pull request.
 */
export function GroupMembers({ task }: { task: Task }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const rows = memberRows(projects, task.id);
    const heading = capitalized(words.terms.repositories);
    return (
        <section className="group-members" aria-label={heading}>
            <h3 className="group-members-heading">{heading}</h3>
            <ul className="group-member-list">
                {rows.map((row) => (
                    <li key={row.repository} className="group-member" data-failed={row.failed}>
                        <div className="group-member-head">
                            <span className="group-member-name">{row.repository}</span>
                            <span className="mono group-member-branch" title={row.branch}>
                                {row.branch}
                            </span>
                        </div>
                        <p className="mono group-member-path" title={row.worktree}>
                            {row.worktree}
                        </p>
                        <div className="group-member-foot">
                            <span className="group-member-setup" title={row.setup}>
                                {row.setup}
                            </span>
                            <OpenMember member={row.member} />
                        </div>
                    </li>
                ))}
            </ul>
        </section>
    );
}

/** Opens a member task: its first open session, or a new one. */
function OpenMember({ member }: { member: MemberTask }) {
    const words = useWords();
    const { repository, task } = member;
    return (
        <button
            type="button"
            className="button"
            title={`Opens ${repository.name}'s ${words.terms.task} ${task.name}, with its own changes, ${words.terms.commits} and ${words.terms.pullRequest}`}
            onClick={() => void openTask(repository.name, task)}
        >
            Open
        </button>
    );
}

/**
 * On a member task's panel: the group task it belongs to, whose sessions work in the folder that
 * holds this worktree beside its siblings', with a way to open it. Removing it or putting it
 * away is that task's, which takes every member.
 */
export function MemberOf({ home }: { home: GroupTask }) {
    const words = useWords();
    return (
        <div className="member-of">
            <p className="member-of-said">
                {memberOfSaid(home, words)}. Removing it or putting it away takes every{" "}
                {words.terms.repository}'s {words.terms.task} with it.
            </p>
            <div className="panel-actions">
                <button
                    type="button"
                    className="button"
                    onClick={() => void openTask(home.group.name, home.task)}
                >
                    Open the {words.terms.group} {words.terms.task}
                </button>
            </div>
        </div>
    );
}
