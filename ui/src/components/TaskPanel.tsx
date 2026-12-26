import { type ReactNode, useState } from "react";
import { api } from "../api";
import type { Project, Task } from "../api/types";
import { groupTaskOf, hasRepository, membersOf, namesSaid, sharedBranch } from "../groups";
import { PANEL_WIDTH } from "../resize";
import { useStore } from "../store";
import { findSession, findSessionHome } from "../tree";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { ActionBar } from "./ActionBar";
import { Background, runningCount, useBackground } from "./Background";
import { Changes } from "./Changes";
import { Files } from "./Files";
import { GroupChanges, GroupMembers, MemberOf } from "./GroupParts";
import { CloseIcon, EditorIcon, GlobeIcon, IconButton, TerminalIcon } from "./IconButton";
import { IssuePart } from "./IssuePart";
import { macOnly, OnTheMac, onMacOnly, remoteWindow } from "./OnTheMac";
import { editorName } from "./options";
import { FoldChevron, usePanelFolded } from "./PanelFold";
import { Picker } from "./Picker";
import { Publish } from "./Publish";
import { PullSection } from "./PullRequest";
import { PutAwayPart } from "./PutAway";
import { Resizer } from "./Resizer";
import { StackControls } from "./StackControls";

interface Props {
    width: number;
    onResize(width: number): void;
}

/** The right-hand side of the window: the selected session's task, and ways out of Swarmed. */
export function TaskPanel({ width, onResize }: Props) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const selectedSessionId = useStore((state) => state.selectedSessionId);
    const open = useStore((state) => state.panelOpen);
    const session = findSession(projects, selectedSessionId);
    const home = session && findSessionHome(projects, session);
    if (!(open && home)) {
        return null;
    }
    return (
        <>
            <Resizer
                label={`Resize ${words.terms.task} panel`}
                width={width}
                limits={PANEL_WIDTH}
                side="right"
                onResize={onResize}
            />
            <aside
                className="task-panel"
                aria-label={`${capitalized(words.terms.task)} ${home.task.name}`}
            >
                <div className="drag-strip" data-tauri-drag-region />
                {/* Each task its own, so what one is doing or was typed for it stays with it:
                    a stack stopping, an open log, a commit message. */}
                <TaskHead key={`head-${home.task.id}`} project={home.project} task={home.task} />
                <PanelBody project={home.project} task={home.task} />
            </aside>
        </>
    );
}

/** What a window elsewhere says of a task whose changes it is not served, and of a chat's. */
const ALL_ON_THE_MAC =
    "Its files, changes, pull request and what runs in the background are in Swarmed on the Mac.";
const CHAT_ON_THE_MAC = "Its files and what runs in the background are in Swarmed on the Mac.";

/**
 * What stands under the panel's head: the tabs, and in a window elsewhere, before them, what is
 * done with the changes on the Mac alone. One that is not served what its first tab shows has a
 * note in their place, a chat's for its files, and every task's from a Mac that serves no changes.
 */
function PanelBody({ project, task }: { project: Project; task: Task }) {
    if (onMacOnly(TAB_COMMANDS[firstTab(project)])) {
        return (
            <OnTheMac
                said={hasChanges(project) ? ALL_ON_THE_MAC : CHAT_ON_THE_MAC}
                className="panel-on-the-mac"
            />
        );
    }
    return (
        <>
            {remoteWindow() && (
                <OnTheMac
                    said="Committing, pushing and the pull request are in Swarmed on the Mac."
                    className="panel-line-on-the-mac"
                />
            )}
            <Tabs key={task.id} project={project} task={task} />
        </>
    );
}

type Tab = "files" | "changes" | "background";

/** What each tab reads, by which a window elsewhere knows whether it is served it. */
const TAB_COMMANDS: Record<Tab, string> = {
    files: "task_files",
    changes: "task_changes",
    background: "task_background",
};

/** Whether a task of `project` has changes to show: a chat has no repository, and so none. */
function hasChanges(project: Project): boolean {
    return hasRepository(project) || project.group;
}

/** The tab shown to begin with: what the task changed, or the files of one that has no changes. */
function firstTab(project: Project): Tab {
    return hasChanges(project) ? "changes" : "files";
}

/**
 * The lower part of the panel, one tab at a time: the task's files, what the task changed, and
 * what its agents left running. The last tab says how many of those still run. A group's task
 * shows its members' changes, one repository at a time. A chat has no repository, and so no
 * changes: its files come first. The card folds to its tabs, which leaves the panel to the cards
 * above; choosing a tab shows it again. In a window elsewhere a tab it is not served is greyed out.
 */
function Tabs({ project, task }: { project: Project; task: Task }) {
    const words = useWords();
    const [tab, setTab] = useState<Tab>(firstTab(project));
    const { tasks, read } = useBackground(project.name, task.name);
    const running = runningCount(tasks);
    const folded = usePanelFolded("tabs", task.id);
    const togglePart = useStore((state) => state.togglePanelPart);
    const fold = () => togglePart("tabs", task.id);
    const choose = (id: Tab) => {
        setTab(id);
        if (folded) {
            fold();
        }
    };
    const changes: [Tab, string][] = hasChanges(project) ? [["changes", words.changes]] : [];
    const tabs: [Tab, string][] = [
        ["files", words.files],
        ...changes,
        ["background", words.background],
    ];
    const named = namesSaid(tabs.map(([, label]) => label));
    return (
        <div className="panel-tabs-card" data-folded={folded}>
            <div className="panel-tabs">
                <button
                    type="button"
                    className="panel-tabs-fold"
                    aria-expanded={!folded}
                    aria-label={named}
                    title={folded ? `Shows ${named}` : `Folds ${named} away`}
                    onClick={fold}
                >
                    <FoldChevron open={!folded} />
                </button>
                <div
                    className="panel-tabs-list"
                    role="tablist"
                    aria-label={`What to show of the ${words.terms.task}`}
                >
                    {tabs.map(([id, label]) => (
                        <button
                            key={id}
                            type="button"
                            role="tab"
                            className="panel-tab"
                            aria-selected={tab === id && !folded}
                            onClick={() => choose(id)}
                            {...macOnly(TAB_COMMANDS[id])}
                        >
                            {label}
                            {id === "background" && running > 0 && (
                                <>
                                    {" "}
                                    <span className="panel-tab-count">({running})</span>
                                </>
                            )}
                        </button>
                    ))}
                </div>
            </div>
            {!folded && (
                <TabShown tab={tab} project={project} task={task}>
                    <Background tasks={tasks} onChanged={() => void read()} />
                </TabShown>
            )}
        </div>
    );
}

/** What the chosen tab shows; `children` is the list of what runs in the background. */
function TabShown(props: { tab: Tab; project: Project; task: Task; children: ReactNode }) {
    const { tab, project, task, children } = props;
    const words = useWords();
    return (
        <>
            {tab === "files" && <Files project={project} task={task} />}
            {tab === "changes" &&
                (project.group ? (
                    <GroupChanges project={project} task={task} />
                ) : (
                    <Changes project={project} task={task} />
                ))}
            {tab === "background" && (
                <section className="changes" aria-label={words.background}>
                    <div className="changes-scroll">{children}</div>
                </section>
            )}
        </>
    );
}

/**
 * What the task is, and the buttons that open it elsewhere. The terminal and the editor are the
 * ones chosen in the settings, so their buttons are icons beside the one that hides the panel.
 */
function TaskHead({ project, task }: { project: Project; task: Task }) {
    const words = useWords();
    const report = useStore((state) => state.report);
    const editor = useStore((state) => state.settings?.editor ?? "code");
    const terminalApp = useStore((state) => state.settings?.terminal_app ?? "Terminal");
    const togglePanel = useStore((state) => state.togglePanel);
    return (
        <header className="panel-head">
            <div className="panel-tools">
                <IconButton
                    label={`Open in ${terminalApp}`}
                    onClick={() => api.taskOpenTerminal(project.name, task.name).catch(report)}
                    {...macOnly("task_open_terminal")}
                >
                    <TerminalIcon />
                </IconButton>
                <IconButton
                    label={`Open in ${editorName(editor)}`}
                    onClick={() => api.taskOpenEditor(project.name, task.name).catch(report)}
                    {...macOnly("task_open_editor")}
                >
                    <EditorIcon />
                </IconButton>
                <IconButton label={`Hide the ${words.terms.task} panel`} onClick={togglePanel}>
                    <CloseIcon />
                </IconButton>
            </div>
            <h2>{task.name}</h2>
            <PanelBranch project={project} task={task} />
            {task.urls.length > 0 && (
                <div className="panel-actions">
                    {task.urls.map((url) => {
                        const { label, where } = browserLabel(url, task.urls.length);
                        return (
                            <button
                                key={url}
                                type="button"
                                className="button panel-open"
                                title={`Opens ${url}`}
                                onClick={() => api.openLink(url).catch(report)}
                                {...macOnly("open_link")}
                            >
                                <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
                                    <GlobeIcon />
                                </svg>
                                {label}
                                {where && <span className="panel-open-where">{where}</span>}
                            </button>
                        );
                    })}
                </div>
            )}
            {remoteWindow() ? (
                <PutAwayCard project={project} task={task} />
            ) : (
                <HeadCards project={project} task={task} />
            )}
        </header>
    );
}

/**
 * All that a window elsewhere has of the cards under the head: on a member task, the group's task
 * it belongs to, which is put away with it; and putting the task away and bringing it back. What
 * the others read is left to the Mac, as is said under the head. None for a chat, which is never
 * put away.
 */
function PutAwayCard({ project, task }: { project: Project; task: Task }) {
    if (project.chats) {
        return null;
    }
    return (
        <>
            <MemberCard task={task} />
            <div className="panel-card">
                <PutAwayPart project={project.name} task={task} alone={true} />
            </div>
        </>
    );
}

/** On a member task, the group's task it belongs to, in a card. Nothing on any other. */
function MemberCard({ task }: { task: Task }) {
    const home = groupTaskOf(
        useStore((state) => state.projects),
        task,
    );
    return (
        home && (
            <div className="panel-card">
                <MemberOf home={home} />
            </div>
        )
    );
}

/**
 * The cards under the task's head: its issue, its actions and stack, and its repository's or
 * group's parts. Each card holds what belongs together; one with nothing in it is not drawn.
 */
function HeadCards({ project, task }: { project: Project; task: Task }) {
    return (
        <>
            {hasRepository(project) && <IssuePart project={project.name} task={task} />}
            <div className="panel-card">
                <ActionBar project={project} />
                {hasRepository(project) && <StackControls project={project.name} task={task} />}
            </div>
            {hasRepository(project) && <RepositoryParts project={project} task={task} />}
            {project.group && <GroupParts project={project} task={task} />}
        </>
    );
}

/**
 * Under the task's name: its branch; for a chat, that it has no repository; for a group's task,
 * the one branch its members were made on, else how many repositories it spans.
 */
function PanelBranch({ project, task }: { project: Project; task: Task }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    let said = task.branch;
    if (project.chats) {
        said = words.noRepository;
    } else if (project.group) {
        const members = membersOf(projects, task.id);
        said = sharedBranch(members) ?? `${members.length} ${words.terms.repositories}`;
    }
    return (
        <p className="mono panel-branch" title={task.worktree_path}>
            {said}
        </p>
    );
}

/**
 * What a group's task has in place of a repository's parts: a card for each member's repository,
 * with its work and its pull request, then one for putting it away, which takes every member
 * with it, offered once every member's pull request merged.
 */
function GroupParts({ project, task }: { project: Project; task: Task }) {
    return (
        <>
            <GroupMembers task={task} />
            <div className="panel-card">
                <PutAwayPart project={project.name} task={task} />
            </div>
        </>
    );
}

/**
 * What only a task in a repository has, in a card each: on a member task, the group task it
 * belongs to; publishing its work with the way to compare it, then its pull request with putting
 * the task away (its group task's, for a member).
 */
function RepositoryParts({ project, task }: { project: Project; task: Task }) {
    return (
        <>
            <MemberCard task={task} />
            <div className="panel-card">
                <Publish
                    project={project.name}
                    task={task}
                    aside={<CompareWith project={project} task={task} />}
                />
            </div>
            <div className="panel-card">
                <PullSection project={project.name} task={task} />
                <PutAwayPart project={project.name} task={task} />
            </div>
        </>
    );
}

/**
 * What the button that opens a stack's address says, in words and then where, in a quieter
 * face: the port of the one address on this Mac (":3100"), or which address, when there are
 * several or it is elsewhere.
 */
export function browserLabel(url: string, of: number): { label: string; where: string } {
    const address = url.replace(/^https?:\/\//, "").replace(/\/$/, "");
    if (of > 1) {
        return { label: "Open", where: address };
    }
    const local = /^(?:localhost|127\.0\.0\.1|\[::1\]):(\d+)$/.exec(address);
    return { label: "Open in browser", where: local ? `:${local[1]}` : address };
}

/**
 * Sets this task beside another of the same repository: a dashed chip at the end of the line
 * saying what is left to publish. Nothing without another task.
 */
function CompareWith({ project, task }: { project: Project; task: Task }) {
    const words = useWords();
    const compare = useStore((state) => state.compare);
    const others = project.tasks.filter((other) => !other.archived && other.id !== task.id);
    if (others.length === 0) {
        return null;
    }
    return (
        <div className="publish-compare">
            <Picker
                label={words.compareTask}
                value=""
                onChange={(other) =>
                    other && compare({ project: project.name, left: task.name, right: other })
                }
                options={[
                    ["", "Compare with…"],
                    ...others.map((other): [string, string] => [other.name, other.name]),
                ]}
            />
        </div>
    );
}
