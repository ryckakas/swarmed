// What sessions are for in the sample, as the core keeps it (`roles.rs`): its built-in roles,
// and the roles of bonsai-lint's sample tree.

import { CLAUDE } from "../claude";
import type { AgentEvent, Project, RoleDefault, RoleInfo, Session, Supervision } from "./types";

/** The sample's Role defaults, by role, as the settings keep them. */
type Defaults = Record<string, RoleDefault> | undefined;

/** The roles the core has built in, in the order it offers them. */
export const MOCK_ROLES: RoleInfo[] = [
    {
        name: "architect",
        description:
            "shapes a whole feature across tasks: splits it into parts, each one task, one branch and one pull request, and starts a planner for each",
        supervision: "plan",
        approved_supervision: "auto",
        changes_files: false,
        starts: ["planner", "reviewer"],
        child: "planner",
    },
    {
        name: "planner",
        description:
            "plans one part inside one task, hands every change to implementers in its worktree, and checks what they report against the plan",
        supervision: "plan",
        approved_supervision: "auto",
        changes_files: false,
        starts: ["implementer", "reviewer", "planner"],
        child: "implementer",
    },
    {
        name: "implementer",
        description:
            "builds the part it was given and nothing beside it, and reports back when done or stuck",
        supervision: null,
        approved_supervision: null,
        changes_files: true,
        starts: [],
        child: null,
    },
    {
        name: "reviewer",
        description:
            "reads and reviews what it is pointed at, changes nothing itself, and reports its findings",
        supervision: "auto",
        approved_supervision: null,
        changes_files: false,
        starts: [],
        child: null,
    },
];

/**
 * The role of each sample session that has one, by id, each one its starter's role may start
 * (`roles.rs`): the rule engine's architect (9) over two planners beside it (10 and 12) and one
 * in a task of its own (13), and the parser's planner over its implementer (11).
 */
export const SAMPLE_ROLES: Partial<Record<number, string>> = {
    9: "architect",
    10: "planner",
    11: "implementer",
    12: "planner",
    13: "planner",
};

/**
 * The supervision a role holds its sessions on `agent` in, if it holds one, as the core has it
 * (`holds` in `roles.rs`): a role that changes no files holds its own, or the plan or Auto its
 * Role default chooses; Auto is plan mode on any agent but Claude Code.
 */
function holds(role: string | null, agent: string, defaults: Defaults): Supervision | null {
    const own = MOCK_ROLES.find((known) => known.name === role)?.supervision ?? null;
    if (role === null || own === null) {
        return null;
    }
    const chosen = defaults?.[role]?.supervision;
    const held = chosen === "plan" || chosen === "auto" ? chosen : own;
    return held === "auto" && agent !== CLAUDE ? "plan" : held;
}

/**
 * What each sample session's role took the place of, by id, which taking the role off puts back:
 * as the core keeps it in `supervision_before_role`. The user's own choice forgets it.
 */
const heldFrom = new Map<number, Supervision>();

/**
 * The sample session that the user set to never ask on the Mac: "Review the export while the dev
 * server runs".
 */
export const SAMPLE_NEVER_ASKS = 8;

/** The sample session on OpenCode, which the user set to Auto on the Mac, where it asks nothing. */
export const SAMPLE_UNASKED_AUTO = 4;

/** What the user set on the Mac for sample sessions, by id, and no other device sets. */
const SET_ON_THE_MAC: Record<number, Supervision> = {
    [SAMPLE_NEVER_ASKS]: "bypass",
    [SAMPLE_UNASKED_AUTO]: "auto",
};

/**
 * The supervision sample session `id` on `agent` starts in: what the user set, or its role's, if it
 * holds one, else asking. The sample starts with no Role defaults.
 */
export function sampleSupervision(id: number, agent: string): Supervision {
    const set = SET_ON_THE_MAC[id];
    if (set !== undefined) {
        return set;
    }
    const held = holds(SAMPLE_ROLES[id] ?? null, agent, undefined);
    if (held === null) {
        return "ask";
    }
    heldFrom.set(id, "ask");
    return held;
}

/**
 * The supervision new sample session `session` starts in when it was asked to start as its
 * `supervision`, as the core starts one: what its role holds on its agent with the Role
 * `defaults`, if it holds one, remembering what to put back.
 */
export function sampleStartsIn(session: Session, defaults: Defaults): Supervision {
    const { id, role, agent, supervision: asked } = session;
    const held = holds(role, agent, defaults);
    if (held === null || held === asked) {
        return asked;
    }
    heldFrom.set(id, asked);
    return held;
}

/** The user chose sample session `id`'s supervision by hand: their choice wins over its role. */
export function sampleSupervisionChosen(id: number) {
    heldFrom.delete(id);
}

/**
 * Puts `session` under what its role `role` holds on its agent with the Role `defaults`, or
 * back under what an earlier role took the place of, as the core does when a role is set (`held`
 * in `roles.rs`). The supervision it has now if that changed it; else `null`.
 */
function heldBy(session: Session, role: string | null, defaults: Defaults): Supervision | null {
    const now = session.supervision;
    const held = holds(role, session.agent, defaults);
    const before = heldFrom.get(session.id);
    if (held !== null && held !== now) {
        heldFrom.set(session.id, before ?? now);
    } else if (held === null) {
        heldFrom.delete(session.id);
    }
    const next = held ?? before ?? now;
    session.supervision = next;
    return next === now ? null : next;
}

/**
 * Holds `session`, just put on another agent from agent `from`, in what its role holds on the
 * new one, as the core does when a session that has not begun changes agent, but only where the
 * role holds another supervision there than on `from`: a reviewer moved off Claude Code goes to
 * plan mode, and back to Auto, still keeping what its role took the place of, while a planner
 * the user put in Auto by hand stays so. The supervision it has now if that changed it; else
 * `null`.
 */
export function sampleAgentSet(
    session: Session,
    from: string,
    defaults: Defaults,
): Supervision | null {
    const { role, agent } = session;
    if (holds(role, from, defaults) === holds(role, agent, defaults)) {
        return null;
    }
    return heldBy(session, role, defaults);
}

/** Whether a sample session with `role` hands its plan on once it is approved. */
export function sampleHandsPlanOn(role: string | null): boolean {
    return MOCK_ROLES.some((known) => known.name === role && !known.changes_files);
}

/**
 * The supervision a sample session with `role` goes on in once its plan is approved, for a
 * role that hands the plan on to sessions it starts and follows; `null` to stay in plan mode.
 */
export function sampleHandsOnIn(role: string | null): Supervision | null {
    return MOCK_ROLES.find((known) => known.name === role)?.approved_supervision ?? null;
}

/**
 * Gives sample session `id` the role `role`, or with `null` none, as the core does: one there
 * is not is refused, and the change is recorded only once something was said in the session.
 * A role that changes no files holds it in its mode (`holds`, with the Role `defaults`), and
 * taking it off puts back what it had.
 */
export function sampleRoleSet(
    projects: Project[],
    id: number,
    role: string | null,
    said: boolean,
    defaults: Defaults,
): { session: Session; event: AgentEvent | null; supervision: Supervision | null } {
    const sessions = projects.flatMap((project) => project.tasks).flatMap((task) => task.sessions);
    const session = sessions.find((one) => one.id === id);
    if (!session) {
        throw new Error(`session ${id} not found`);
    }
    if (role !== null && !MOCK_ROLES.some((known) => known.name === role)) {
        const names = MOCK_ROLES.map((known) => known.name).join(", ");
        throw new Error(`there is no role called \`${role}\`; the roles are ${names}`);
    }
    const previous = session.role;
    if (previous === role) {
        return { session, event: null, supervision: null };
    }
    session.role = role;
    const event: AgentEvent | null = said ? { type: "role_changed", role, previous } : null;
    return { session, event, supervision: heldBy(session, role, defaults) };
}
