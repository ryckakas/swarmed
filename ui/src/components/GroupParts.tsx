import { useState } from "react";
import { openTask } from "../actions";
import type { Project, Task } from "../api/types";
import {
    type GroupTask,
    type MemberRow,
    type MemberTask,
    memberHeadSaid,
    memberOfSaid,
    memberRows,
    membersOf,
} from "../groups";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { Changes, ChangesShown, TurnPicker, useTurnShown, useTurns } from "./Changes";
import { FoldBody, FoldButton, usePanelFolded } from "./PanelFold";
import { Publish, PublishingMark } from "./Publish";
import { PullBadge, PullSection } from "./PullRequest";
import { Segmented } from "./Segmented";

/**
 * A group task's repositories, in the task panel, a card each in the group's order: each
 * member's repository, the branch its worktree was made on, where that worktree is, how its setup
 * stands and a way to open the member task; then its work, committed, pushed and opened as a pull
 * request by that repository's own git and `gh`, as its own panel does, and its pull request.
 * Each card folds to its heading, with what must not go unseen: a setup that is not done, work
 * being published, a hook that runs or held it, and where its pull request stands.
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
    const folded = usePanelFolded("member", task.id);
    const head = memberHeadSaid(row, folded);
    return (
        <section
            className="panel-card group-member"
            aria-label={row.repository}
            data-failed={row.failed}
        >
            <div className="group-member-head">
                <h3 className="group-member-name">
                    <FoldButton part="member" id={task.id} what={row.repository}>
                        {row.repository}
                    </FoldButton>
                </h3>
                <span
                    className={`group-member-beside ${head.of === "branch" ? "mono group-member-branch" : "group-member-setup"}`}
                    title={head.said}
                >
                    {head.said}
                </span>
                {folded && <PublishingMark task={task} />}
                {folded && <PullBadge project={repository.name} task={task} />}
            </div>
            <FoldBody folded={folded}>
                <div className="group-member-about">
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
            </FoldBody>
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
 * A group task's Changes tab. Above, the turns of its session on screen, as a task's Changes tab
 * offers them. With the whole task chosen, a row of its repositories' names, the first chosen to
 * begin with, and under it the chosen member's changes, exactly as its own task's Changes tab
 * shows them. With a turn chosen, the files it changed in every member, under a heading per
 * repository, each read by its path in the group task's folder.
 */
export function GroupChanges({ project, task }: { project: Project; task: Task }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const members = membersOf(projects, task.id);
    const selected = useStore((state) => state.selectedSessionId);
    const sessionId = task.sessions.some((one) => one.id === selected) ? selected : null;
    // Goes up when one of its sessions' agents finishes a tool call, which is when files change.
    const edits = useStore((state) => state.edits[task.id] ?? 0);
    const [manual, setManual] = useState(0);
    const version = edits + manual;
    const turns = useTurns(sessionId, version);
    const turn = useTurnShown(sessionId, turns);
    // Kept here, so a turn looked at and left finds the same repository chosen.
    const [chosen, setChosen] = useState<string | null>(null);
    return (
        <div className="group-changes">
            {sessionId !== null && turns.length > 0 && (
                <TurnPicker sessionId={sessionId} turns={turns} turn={turn} />
            )}
            {turn && sessionId !== null ? (
                <section className="changes" aria-label={words.changes}>
                    <ChangesShown
                        project={project}
                        task={task}
                        turn={{ session: sessionId, turn }}
                        version={version}
                        onRefresh={() => setManual((count) => count + 1)}
                        members={members}
                    />
                </section>
            ) : (
                <MemberChanges members={members} chosen={chosen} onChoose={setChosen} />
            )}
        </div>
    );
}

/**
 * The whole group task's changes, one member's at a time: a row of its repositories' names, the
 * first chosen to begin with, and under it the chosen member's changes, as its own task's
 * Changes tab shows them, without the turns its group's picker offers above.
 */
function MemberChanges(props: {
    members: MemberTask[];
    /** The repository chosen; `null` for the first. */
    chosen: string | null;
    onChoose(repository: string): void;
}) {
    const { members, chosen, onChoose } = props;
    const words = useWords();
    const member = members.find(({ repository }) => repository.name === chosen) ?? members[0];
    if (!member) {
        return null;
    }
    return (
        <>
            <div className="group-changes-pick">
                <Segmented
                    label={`Whose changes to show: which ${words.terms.repository}`}
                    value={member.repository.name}
                    onChange={onChoose}
                    options={members.map(({ repository }) => [repository.name, repository.name])}
                />
            </div>
            <Changes
                key={member.task.id}
                project={member.repository}
                task={member.task}
                turns={false}
            />
        </>
    );
}

/**
 * On a member task's panel: the group task it belongs to, whose sessions work in the folder that
 * holds this worktree beside its siblings', with a way to open it. Removing it or putting it
 * away is that task's, which takes every member.
 */
export function MemberOf({ home }: { home: GroupTask }) {
    const words = useWords();
    const folded = usePanelFolded("home", home.task.id);
    return (
        <div className="member-of">
            <p className="member-of-said">
                <FoldButton
                    part="home"
                    id={home.task.id}
                    what={`what is said of the ${words.terms.group} ${words.terms.task}`}
                    said={memberOfSaid(home, words)}
                >
                    {memberOfSaid(home, words)}
                </FoldButton>
            </p>
            <FoldBody folded={folded}>
                <p className="member-of-said">
                    Removing it or putting it away takes every {words.terms.repository}'s{" "}
                    {words.terms.task} with it.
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
            </FoldBody>
        </div>
    );
}
