// The repositories' secrets of the sample, as the core keeps them (`secrets.rs`): each
// repository's names, in memory. The core hands a value to the keychain and never reads it back,
// so the sample keeps none: only that one was given. As the core does, keeping one trims the
// name and the value, and refuses an empty value, a name no variable can have, a name starting
// with `SWARMED_` in any case, and a chat; listing a chat's gives none, and removing one that is
// not there is no error. The scripted agent asks for one with `secret` (`SECRET_ASKED`), and the
// user's Keep stores it here.

import type { Api } from "./client";
import type { Project } from "./types";

/** The secret the scripted agent asks for, and why, as it would put them to `configure`. */
export const SECRET_ASKED = {
    name: "STRIPE_TEST_KEY",
    why: "The checkout tests call Stripe in test mode, and need its test key to run.",
};

/** What `configure` answers a call about a secret from a chat (`IN_A_CHAT` in the core). */
export const SECRET_IN_A_CHAT =
    "a secret belongs to a repository, and a chat has none: ask from a session of a repository's task";

/** The core's `PROPOSED`, which every proposal's answer to the agent starts with. */
const PROPOSED =
    "Proposed to the user. It is NOT in effect: Swarmed shows it in this conversation, and it is made only if they accept it there. Say that it waits for their approval; do not say it is done.";

/** Whether `name` can be a variable's name, as the core's `is_variable_name` has it. */
function isVariableName(name: string): boolean {
    return /^[A-Za-z_][A-Za-z0-9_]*$/.test(name);
}

/** `name` if it can be a secret's, refused in the core's words (`secret_name_checked`). */
function secretNameChecked(name: string): string {
    if (!isVariableName(name)) {
        throw new Error(
            `\`${name}\` cannot be the name of a variable: use letters, digits and underscores`,
        );
    }
    if (name.slice(0, "SWARMED_".length).toUpperCase() === "SWARMED_") {
        throw new Error(`\`${name}\` is Swarmed's own: a secret's name cannot start with SWARMED_`);
    }
    return name;
}

/** The repositories' secrets of the sample, by name only. */
export class MockSecrets {
    private readonly kept = new Map<string, Set<string>>();

    constructor(private readonly projects: () => Project[]) {}

    /** The names of a repository's secrets, in order: none for the chats. */
    names(project: string): string[] {
        this.project(project);
        return [...(this.kept.get(project) ?? [])].sort();
    }

    /** Whether the repository has a secret of that name. */
    has(project: string, name: string): boolean {
        return this.kept.get(project)?.has(name) ?? false;
    }

    /** Keeps a secret, or a new value for one; the value itself goes nowhere in the sample. */
    set(project: string, name: string, value: string) {
        if (this.project(project).chats) {
            throw new Error("a chat has no repository: start a task in a repository for that");
        }
        const checked = secretNameChecked(name.trim());
        if (value.trim() === "") {
            throw new Error("a secret cannot be empty");
        }
        const names = this.kept.get(project) ?? new Set<string>();
        names.add(checked);
        this.kept.set(project, names);
    }

    /** Removes a secret; one that is not there is no error. */
    delete(project: string, name: string) {
        this.project(project);
        this.kept.get(project)?.delete(name.trim());
    }

    private project(name: string): Project {
        const found = this.projects().find((one) => one.name === name);
        if (!found) {
            throw new Error(`project \`${name}\` not found`);
        }
        return found;
    }
}

/** What the window asks of the repositories' secrets. */
export function secretsApi(
    secrets: MockSecrets,
): Pick<Api, "projectSecrets" | "setProjectSecret" | "deleteProjectSecret"> {
    return {
        projectSecrets: async (project) => secrets.names(project),
        setProjectSecret: async (project, name, value) => secrets.set(project, name, value),
        deleteProjectSecret: async (project, name) => secrets.delete(project, name),
    };
}

/** The title the core gives a secret's save: a new value for one kept already says so. */
export function secretTitle(secrets: MockSecrets, project: string, name: string): string {
    return secrets.has(project, name)
        ? `Keep a new value for the secret \`${name}\` of ${project}?`
        : `Keep the secret \`${name}\` for ${project}?`;
}

/** What `configure` answers the agent for a save, as the core words it (`propose_secret_save`). */
export function secretProposed(name: string): string {
    return `${PROPOSED} The user types its value into the proposal; you never see it. Once they keep it, it is in \`$${name}\` for the agents of this repository's tasks from their next start, and you are started again before your next turn. Never print it or write it into a file.`;
}
