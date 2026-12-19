import { useState } from "react";
import { api } from "../api";
import { repositoriesOf } from "../chats";
import { GROUP_MEMBERS_AT_LEAST, groupAddProblem, memberTicked, namesSaid } from "../groups";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { Dialog } from "./Dialog";
import { GroupIcon } from "./IconButton";

/**
 * Names a group of the repositories already added: a name, and at least two of them ticked,
 * kept in the order they are listed. What is missing is said under the list, in the room it
 * keeps, and Add stays off until it is given; the core has the last word, and what it refuses
 * is said above the buttons, the dialog staying open. Which repositories a group names is fixed
 * once it is added.
 */
export function NewGroupDialog({ onClose }: { onClose(): void }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const refresh = useStore((state) => state.refresh);
    const listed = repositoriesOf(projects).map((one) => one.name);
    const [name, setName] = useState("");
    const [members, setMembers] = useState<string[]>([]);
    const [busy, setBusy] = useState(false);
    const [refused, setRefused] = useState<string | null>(null);
    const problem = groupAddProblem(projects, name, members, words);
    const { group, repository, repositories, task, branch } = words.terms;
    const add = async () => {
        if (problem !== null) {
            return;
        }
        setBusy(true);
        setRefused(null);
        try {
            await api.groupAdd(name.trim(), members);
            await refresh(api);
            onClose();
        } catch (error) {
            setRefused(String(error).replace(/^Error: /, ""));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Dialog
            title={`New ${group}`}
            icon={<GroupIcon />}
            size="medium"
            onClose={onClose}
            dismiss="Cancel"
            busy={busy}
            problem={refused && `Not added: ${refused}.`}
            actions={
                <button
                    type="button"
                    className="button button-primary"
                    disabled={problem !== null}
                    title={problem ?? undefined}
                    onClick={() => void add()}
                >
                    {busy ? "Adding…" : `Add ${group}`}
                </button>
            }
        >
            <div className="export-form">
                <p>
                    A {task} made in it is a {task} in each {repository} ticked, on one {branch},
                    their {words.terms.worktrees} side by side in its folder, where its{" "}
                    {words.session}s work. Which {repositories} it names is fixed once it is added.
                </p>
                <label className="group-name-field">
                    <span className="settings-label">Name</span>
                    <input
                        className="key-input mono"
                        aria-label={`Name of the ${group}`}
                        placeholder="shop"
                        spellCheck={false}
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                    />
                </label>
                <fieldset className="export-choices">
                    <legend>
                        {capitalized(repositories)}, at least {GROUP_MEMBERS_AT_LEAST}
                    </legend>
                    {listed.map((one) => (
                        <label key={one} className="export-choice">
                            <input
                                type="checkbox"
                                checked={members.includes(one)}
                                onChange={(event) =>
                                    setMembers(
                                        memberTicked(listed, members, one, event.target.checked),
                                    )
                                }
                            />
                            <span className="export-choice-said mono">{one}</span>
                        </label>
                    ))}
                </fieldset>
            </div>
            <p className="export-note" aria-live="polite">
                {problem ?? `Adds ${name.trim()}, naming ${namesSaid(members)}.`}
            </p>
        </Dialog>
    );
}
