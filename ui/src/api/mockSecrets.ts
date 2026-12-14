// The repositories' secrets of the sample, as the core keeps them (`secrets.rs`): each
// repository's names, in memory. The core hands a value to the keychain and never reads it back,
// so the sample keeps none: only that one was given. An empty value is refused, and so is a name
// that is no variable name or starts with `SWARMED_`, as the core refuses them; a chat has no
// repository, so none are kept for it. The scripted agent asks for one with `secret`
// (`SECRET_ASKED`), and the user's Keep stores it here.

import type { Api } from "./client";
import type { Project } from "./types";

/** The secret the scripted agent asks for, and why, as it would put them to `configure`. */
export const SECRET_ASKED = {
    name: "STRIPE_TEST_KEY",
    why: "The checkout tests call Stripe in test mode, and need its test key to run.",
};

/** The core's words for a chat, which has no repository (`Error::NoRepository`). */
export const NO_REPOSITORY = "a chat has no repository: start a task in a repository for that";

/** Whether `name` can be a variable's name, as the core's `is_variable_name` has it. */
function isVariableName(name: string): boolean {
    return /^[A-Za-z_][A-Za-z0-9_]*$/.test(name);
}

/** The repositories' secrets of the sample, by name only. */
export class MockSecrets {
    private readonly kept = new Map<string, Set<string>>();

    constructor(private readonly projects: () => Project[]) {}

    /** The names of a repository's secrets, in order. */
    names(project: string): string[] {
        this.repository(project);
        return [...(this.kept.get(project) ?? [])].sort();
    }

    /** Whether the repository has a secret of that name. */
    has(project: string, name: string): boolean {
        return this.kept.get(project)?.has(name) ?? false;
    }

    /** Keeps a secret, or a new value for one; the value itself goes nowhere in the sample. */
    set(project: string, name: string, value: string) {
        this.repository(project);
        if (!isVariableName(name) || name.startsWith("SWARMED_")) {
            throw new Error(
                "a secret's name is a variable name of letters, digits and _, not starting with SWARMED_",
            );
        }
        if (value.trim() === "") {
            throw new Error("a secret's value cannot be empty");
        }
        const names = this.kept.get(project) ?? new Set<string>();
        names.add(name);
        this.kept.set(project, names);
    }

    /** Removes a secret; one that is not there is no error. */
    delete(project: string, name: string) {
        this.repository(project);
        this.kept.get(project)?.delete(name);
    }

    private repository(project: string) {
        const found = this.projects().find((one) => one.name === project);
        if (!found) {
            throw new Error(`no repository is named \`${project}\``);
        }
        if (found.chats) {
            throw new Error(NO_REPOSITORY);
        }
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

/** What `configure` answers the agent for a save, as the core words it. */
export function secretProposed(name: string): string {
    return [
        "Proposed to the user. It is NOT in effect: Swarmed shows it in this conversation, and it",
        "is made only if they accept it there. Say that it waits for their approval; do not say it",
        `is done. Once kept, the value is in $${name} for this repository's agents from their next`,
        "start; yours is started again before your next turn. Never print it.",
    ].join(" ");
}
