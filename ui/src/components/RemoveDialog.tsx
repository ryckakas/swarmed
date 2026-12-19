import { useState } from "react";
import { api } from "../api";
import type { Project, RemoveTarget, Task } from "../api/types";
import { membersRemovedWith } from "../groups";
import { removalKept } from "../pinned";
import { putAwayInsteadSaid } from "../putAway";
import { anywayHelps, refusalSaid, removalKey, removalShown } from "../removal";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { Dialog } from "./Dialog";
import { PutAwayButton } from "./PutAway";

/**
 * Asks before a repository, a group or a task is removed from Swarmed, and says what goes with
 * it: a group's task names its members, which go with it.
 */
export function RemoveDialog() {
    const removing = useStore((state) => state.removing);
    const project = useStore((state) =>
        state.projects.find((candidate) => candidate.name === state.removing?.project),
    );
    if (removing === null || !project) {
        return null;
    }
    return <Question key={removalKey(removing)} target={removing} project={project} />;
}

function Question({ target, project }: { target: RemoveTarget; project: Project }) {
    const words = useWords();
    const askToRemove = useStore((state) => state.askToRemove);
    const refresh = useStore((state) => state.refresh);
    const report = useStore((state) => state.report);
    const removalBegun = useStore((state) => state.removalBegun);
    const removalEnded = useStore((state) => state.removalEnded);
    const leaveForRemoval = useStore((state) => state.leaveForRemoval);
    // Kept in the store: a dialog closed and asked for again must not start a second removal,
    // and says what it said as the removal began, however the tree changes until it ends.
    const key = removalKey(target);
    const removals = useStore((state) => state.removals);
    const projects = useStore((state) => state.projects);
    const members = membersRemovedWith(projects, target);
    const busy = key in removals;
    // What stopped the last attempt. After one over unsaved work, the button removes regardless.
    const [problem, setProblem] = useState<string | null>(null);
    const anyway = problem !== null && anywayHelps(problem);
    const named = members.map((member) => member.repository.name);
    const said = removalShown(target, project, words, removals, named);
    const { title, what, action } = said;
    const kept = removalKept(projects, project, target.task, words);
    // Not offered once the removal is under way.
    const instead = busy ? null : lighterWay(target, project);

    // Closing the dialog does not stop a removal: what comes of it is then said elsewhere.
    const stillAsked = () => useStore.getState().removing === target;
    // Asked again meanwhile, the dialog on screen is another one about the same thing.
    const askedAgain = () => {
        const asked = useStore.getState().removing;
        return asked !== null && removalKey(asked) === key;
    };
    const remove = async () => {
        removalBegun(key, said);
        // Off its sessions before its agents stop and its worktree goes, not once it is gone.
        leaveForRemoval(target);
        try {
            const passedOver = await removeTarget(target, anyway);
            if (askedAgain()) {
                askToRemove(null);
            }
            const gone = [...removedTaskIds(target, project), ...members.map((one) => one.task.id)];
            useStore.getState().forgetTasks(gone);
            await refresh(api);
            if (passedOver.length > 0) {
                report(`Removed, though not everything went as set up: ${passedOver.join("; ")}`);
            }
        } catch (error) {
            const message = String(error).replace(/^Error: /, "");
            if (stillAsked()) {
                setProblem(message);
            } else {
                report(`Not removed: ${message}`);
            }
        } finally {
            removalEnded(key);
        }
    };

    // No main button, so the keyboard starts on Close and a stray Enter removes nothing.
    return (
        <Dialog
            title={title}
            size="small"
            closeOnBackdrop={true}
            onClose={() => askToRemove(null)}
            problem={problem && refusalSaid(problem)}
            busy={busy}
            actions={
                <>
                    <PutAwayInstead
                        project={target.project}
                        task={instead}
                        onDone={() => askToRemove(null)}
                    />
                    <RemoveAction
                        label={buttonLabel(busy, anyway, action)}
                        kept={kept}
                        onRemove={() => void remove()}
                    />
                </>
            }
        >
            <p>{what}</p>
            <KeptSaid kept={kept} />
            <PutAwayInsteadSaid task={instead} />
            {busy && (
                <p>
                    Agents and stacks are stopped first, which can take a while. Closing this does
                    not stop the removal.
                </p>
            )}
        </Dialog>
    );
}

/** The button that removes: off while a pin keeps what it would remove, saying why. */
function RemoveAction(props: { label: string; kept: string | null; onRemove(): void }) {
    const { label, kept, onRemove } = props;
    return (
        <button
            type="button"
            className="button button-danger"
            disabled={kept !== null}
            title={kept ?? undefined}
            onClick={onRemove}
        >
            {label}
        </button>
    );
}

/** Why a pin keeps what the dialog asks about, where one does. */
function KeptSaid({ kept }: { kept: string | null }) {
    return kept === null ? null : <p className="put-away-said">{kept}.</p>;
}

/** Puts the task away in place of removing it, where that is offered. */
function PutAwayInstead(props: { project: string; task: Task | null; onDone(): void }) {
    const { project, task, onDone } = props;
    if (task === null) {
        return null;
    }
    return <PutAwayButton project={project} task={task} label="Put away instead" onDone={onDone} />;
}

/** What putting the task away would do instead, where that is offered. */
function PutAwayInsteadSaid({ task }: { task: Task | null }) {
    const settings = useStore((state) => state.settings);
    if (task === null) {
        return null;
    }
    return <p className="put-away-said">{putAwayInsteadSaid(settings)}</p>;
}

/**
 * The task a removal asks about, when putting it away would do instead: one of a repository's
 * that is not put away already. A repository or a chat has no such way.
 */
function lighterWay(target: RemoveTarget, project: Project): Task | null {
    if (target.task === null || project.chats) {
        return null;
    }
    const task = project.tasks.find((one) => one.name === target.task && !one.archived);
    return task && task.done_at === null ? task : null;
}

/** The ids of the tasks a removal of `target` takes away: all of a repository's, or one. */
function removedTaskIds(target: RemoveTarget, project: Project): number[] {
    const tasks = project.tasks.filter((task) => target.task === null || task.name === target.task);
    return tasks.map((task) => task.id);
}

/** Removes what the dialog asks about; resolves to what the removal passed over. */
function removeTarget(target: RemoveTarget, force: boolean): Promise<string[]> {
    return target.task === null
        ? api.projectRemove(target.project, force)
        : api.taskRemove(target.project, target.task, force);
}

function buttonLabel(busy: boolean, anyway: boolean, action: string): string {
    if (busy) {
        return "Removing…";
    }
    return anyway ? "Remove anyway" : action;
}
