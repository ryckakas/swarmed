// What a session is for, as the window says it: the menu that chooses a session's role, the
// chip on its row, the line a change leaves in its conversation, and what the role keeps it to
// (the mode it starts in, plan or Auto as the role and Role defaults say, and a plan handed on
// once approved, in the mode its role names). Pure, so it can be tested.

import type { Effort, ModelList, RoleDefault, RoleInfo, Supervision } from "./api/types";
import { CLAUDE } from "./claude";
import type { Words } from "./wording";

/** A change of a session's role, as the transcript keeps it. */
export interface RoleChange {
    role: string | null;
    previous: string | null;
}

/**
 * The choices of the menu that chooses a role, as `[value, label]`: none, then every role, and
 * the one chosen now first where it is not among them, such as one a newer Swarmed knows.
 */
export function roleOptions(
    roles: RoleInfo[],
    current: string | null,
    words: Words,
): [value: string, label: string][] {
    const unknown = current !== null && !roles.some((role) => role.name === current);
    const kept: [string, string][] = unknown ? [[current, words.role(current)]] : [];
    return [
        ["", words.noRole],
        ...kept,
        ...roles.map((role): [string, string] => [role.name, words.role(role.name)]),
    ];
}

/** The role a menu's value names; `null` for none. */
export function roleChosen(value: string): string | null {
    return value === "" ? null : value;
}

/** What the change says in its conversation: the role from here on, and the one before. */
export function roleChangedSaid({ role, previous }: RoleChange, words: Words): string {
    const now = role === null ? words.noRole : words.role(role);
    const before = previous === null ? "" : `, no longer ${words.role(previous)}`;
    return `${now} from here on${before}.`;
}

/** What role `name` is for, as a row's chip or the menu says when pointed at. */
export function roleAbout(name: string, roles: RoleInfo[], words: Words): string {
    const role = roles.find((one) => one.name === name);
    return role ? `${words.role(name)}: ${role.description}` : words.role(name);
}

/** The supervisions Role defaults may start a role that holds one in (`STARTS_IN`). */
const STARTS_IN: readonly Supervision[] = ["plan", "auto"];

/**
 * The supervision role `name` holds a session on `agent` in, as the core starts one with it
 * (`holds` in `roles.rs`): a role that changes no files holds its own (plan mode for an architect
 * or a planner, Auto for a reviewer), or the plan or Auto its entry in `defaults` chooses. Auto
 * counts only on Claude Code, whose classifier decides what is safe: on any other agent it is
 * plan mode, which an agent without one takes as its read-only mode. `null` for no role, a role
 * that holds none, or one the window does not know.
 */
export function roleHolds(
    name: string | null,
    roles: RoleInfo[],
    defaults: Record<string, RoleDefault> | undefined,
    agent: string,
): Supervision | null {
    const own = roles.find((role) => role.name === name)?.supervision ?? null;
    if (name === null || own === null) {
        return null;
    }
    const chosen = defaults?.[name]?.supervision ?? null;
    const held = chosen !== null && STARTS_IN.includes(chosen) ? chosen : own;
    return held === "auto" && agent !== CLAUDE ? "plan" : held;
}

/**
 * The model and the effort role `name` brings to a session where neither was chosen for it, by its
 * entry in `defaults`, as the core starts one with it (`role_defaults` in `roles.rs`): a model that
 * `offered`, what the session's agent offers on its account, does not hold by that very value is
 * passed over, and the effort is brought all the same. `null` for what it does not bring.
 */
export function roleBrings(
    name: string | null,
    defaults: Record<string, RoleDefault> | undefined,
    offered: ModelList,
): { model: string | null; effort: Effort | null } {
    const brought = name === null ? undefined : defaults?.[name];
    const model = brought?.model ?? null;
    return {
        model: offered.models.some(({ value }) => value === model) ? model : null,
        effort: brought?.effort ?? null,
    };
}

/**
 * Whether approving a plan of a session with role `name` hands the plan on: a role that changes
 * no files is told to pass it to the sessions it starts, or report it, instead of carrying it
 * out.
 */
export function handsPlanOn(name: string | null, roles: RoleInfo[]): boolean {
    return roles.some((role) => role.name === name && !role.changes_files);
}

/**
 * The supervision a session with role `name` goes on in once its plan is approved, for a role
 * that hands the plan on to sessions it starts and follows; `null` to stay in plan mode, for
 * no role, and for one the window does not know.
 */
export function handsOnIn(name: string | null, roles: RoleInfo[]): Supervision | null {
    return roles.find((role) => role.name === name)?.approved_supervision ?? null;
}

/**
 * Why the supervision menu of a new session is fixed while its role `name` holds it in `held`
 * (`roleHolds`), as the menu says when pointed at, naming the mode by `label`; `null` while it is
 * the user's to choose.
 */
export function heldSaid(
    name: string | null,
    held: Supervision | null,
    words: Words,
    label: (supervision: Supervision) => string,
): string | null {
    return name !== null && held !== null
        ? words.roleHolds(words.role(name), held, label(held))
        : null;
}

/**
 * What the prompt to approve a plan of a session with role `name` says the approval does, for
 * a role that hands its plan on: the mode it goes on in, by `label`, if it leaves plan mode.
 * `null` for the usual.
 */
export function planKeptSaid(
    name: string | null,
    roles: RoleInfo[],
    words: Words,
    label: (supervision: Supervision) => string,
): string | null {
    if (name === null || !handsPlanOn(name, roles)) {
        return null;
    }
    const then = handsOnIn(name, roles);
    const role = words.role(name);
    return then === null ? words.planKept(role) : words.planHandedOn(role, label(then));
}
