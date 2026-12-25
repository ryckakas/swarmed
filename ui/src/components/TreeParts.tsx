import type { Session, Task } from "../api/types";
import { hookMarkSaid } from "../publishHooks";
import { isSettingUp, setupShown, sidebarSays } from "../setup";
import { useStore } from "../store";
import { useNow } from "../useNow";
import type { Words } from "../wording";
import { GroupIcon, PublishHookIcon } from "./IconButton";
import { Incubating } from "./Incubating";

// What the sidebar and the phone screens' list both draw of the tree of repositories, tasks and
// sessions. Nothing here is pressed: what a row offers is its list's own.

/**
 * What kind of thing a row of the tree is in: a repository, the chats' home, or a group, whose
 * tasks are folders with a member task in each of its repositories.
 */
export type RowKind = "repository" | "chat" | "group";

/** How many steps in a session is drawn at most: deeper ones line up with the deepest. */
export const DRAWN_DEPTH = 4;

/** What a repository's or a task's name shows of whether it is folded: it turns down when open. */
export function FoldChevron() {
    return (
        <svg className="fold-chevron" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M3.5 1.5 7 5 3.5 8.5" />
        </svg>
    );
}

/** A repository: a bound book with a marker, as code hosts draw one. */
export function RepositoryIcon() {
    return (
        <svg className="row-icon" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4.5 1.8h8v9.4h-8a1.6 1.6 0 0 0 0 3.2h8v-3.2" />
            <path d="M4.5 1.8a1.6 1.6 0 0 0-1.6 1.6v9.4M6.5 4.6h3.5" />
        </svg>
    );
}

/** A chat: a speech bubble. */
export function ChatIcon() {
    return (
        <svg className="row-icon" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M2.5 3.5h11v7.2H7l-3.2 2.6v-2.6H2.5z" />
        </svg>
    );
}

/** A group: two repositories, one before the other. */
export function GroupRowIcon() {
    return (
        <svg className="row-icon" viewBox="0 0 16 16" aria-hidden="true">
            <GroupIcon />
        </svg>
    );
}

/** A worktree: a branch leaving the trunk. */
export function WorktreeIcon() {
    return (
        <svg className="row-icon" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="4.5" cy="3.2" r="1.6" />
            <circle cx="4.5" cy="12.8" r="1.6" />
            <circle cx="11.5" cy="5.2" r="1.6" />
            <path d="M4.5 4.8v6.4M11.5 6.8c0 2.6-3.2 2.4-7 3.6" />
        </svg>
    );
}

/** What a task is drawn as: a speech bubble for a chat, a group's books, a worktree's branch. */
export function TaskIcon({ kind }: { kind: RowKind }) {
    if (kind === "chat") {
        return <ChatIcon />;
    }
    return kind === "group" ? <GroupRowIcon /> : <WorktreeIcon />;
}

/** A flag on a task whose setup failed or was cut short. */
export function SetupFlag({ task }: { task: Task }) {
    const says = sidebarSays(task, undefined, 0);
    if (says === null || says.busy) {
        return null;
    }
    return <span className="task-flag">{says.text}</span>;
}

/**
 * Under a task being set up: how long it has run and what it printed last, or that it waits
 * for a place, in place of "nothing spawned yet". Nothing in a setup's first moments
 * (`setupShown`), which one with nothing to run never outlasts.
 */
export function SetupLine({ task }: { task: Task }) {
    const busy = isSettingUp(task);
    const seen = useStore((state) => state.setups[task.id]);
    const now = useNow(busy);
    const says = busy && setupShown(task, seen, now) ? sidebarSays(task, seen, now) : null;
    if (says === null) {
        return null;
    }
    return (
        <p className="setup-line" title={says.text}>
            <Incubating />
            {says.text}
        </p>
    );
}

/**
 * A task whose `commit` or `push` hook runs, or waits for a place, is marked so, as anything
 * running is, a folded one too. It only says so, under the pointer: the hook itself, with what
 * it prints and its Stop, is in the task's panel.
 */
export function HookBadge({ task }: { task: Task }) {
    const mark = task.publish_hook;
    if (!mark) {
        return null;
    }
    const label = hookMarkSaid(mark);
    return (
        <span
            className="issue-badge hook-badge"
            data-waiting={mark.waiting}
            role="img"
            title={label}
            aria-label={label}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <PublishHookIcon waiting={mark.waiting} />
            </svg>
        </span>
    );
}

/** What the tendril of a session listed under the one it works for, `parent`, says. */
export function hangsOff(words: Words, session: Session, parent: number): string {
    return session.spawned ? words.startedBy(parent) : words.worksFor(parent);
}
