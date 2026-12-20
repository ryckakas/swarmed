import { useState } from "react";
import { openTask } from "../actions";
import type { Task } from "../api/types";
import {
    type GroupTask,
    type MemberRow,
    type MemberTask,
    memberOfSaid,
    memberRows,
    membersOf,
} from "../groups";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { Changes } from "./Changes";
import { Publish } from "./Publish";
import { PullSection } from "./PullRequest";
import { Segmented } from "./Segmented";

/**
 * A group task's repositories, in the task panel, a card each in the group's order: each
 * member's repository, the branch its worktree was made on, where that worktree is, how its setup
 * stands and a way to open the member task; then its work, committed, pushed and opened as a pull
 * request by that repository's own git and `gh`, as its own panel does, and its pull request.
 */
export function GroupMembers({ task }: { task: Task }) {
    const projects = useStore((state) => state.projects);
    return (
        <>
            {memberRows(projects, task.id).map((row) => (
                <MemberSection key={row.member.task.id} row={row} />
            ))}
        </>
    );
}

/**
 * One member's card. Putting it away is left out beside its pull request: that would take every
 * member, which the group task's own card offers once every pull request merged.
 */
function MemberSection({ row }: { row: MemberRow }) {
    const { repository, task } = row.member;
    return (
        <section
            className="panel-card group-member"
            aria-label={row.repository}
            data-failed={row.failed}
        >
            <div className="group-member-about">
                <div className="group-member-head">
                    <h3 className="group-member-name">{row.repository}</h3>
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
            </div>
            <Publish project={repository.name} task={task} />
            <PullSection project={repository.name} task={task} putAway={false} />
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
            title={`Opens ${repository.name}'s ${words.terms.task} ${task.name}, in its own panel`}
            onClick={() => void openTask(repository.name, task)}
        >
            Open
        </button>
    );
}

/**
 * A group task's Changes tab: a row of its repositories' names, the first chosen to begin with,
 * and under it the chosen member's changes, exactly as its own task's Changes tab shows them.
 */
export function GroupChanges({ task }: { task: Task }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const members = membersOf(projects, task.id);
    const [chosen, setChosen] = useState<string | null>(null);
    const member = members.find(({ repository }) => repository.name === chosen) ?? members[0];
    if (!member) {
        return null;
    }
    return (
        <div className="group-changes">
            <div className="group-changes-pick">
                <Segmented
                    label={`Whose changes to show: which ${words.terms.repository}`}
                    value={member.repository.name}
                    onChange={setChosen}
                    options={members.map(({ repository }) => [repository.name, repository.name])}
                />
            </div>
            <Changes key={member.task.id} project={member.repository} task={member.task} />
        </div>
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
