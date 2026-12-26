import { describe, expect, it } from "vitest";
import type {
    BackgroundCount,
    Descendant,
    Project,
    Session,
    SessionStatus,
    Task,
} from "./api/types";
import {
    alsoCloseElsewhereSaid,
    alsoCloseSaid,
    atWorkSaid,
    closeStopsSaid,
    deepestFirst,
    descendantsElsewhere,
    descendantsOf,
    endsWork,
    helpersClosedSaid,
    type KeptSession,
    putAwayAsks,
    runningHeading,
    runningRows,
    runningStoppedSaid,
    workerRows,
} from "./closing";
import { wordsFor } from "./wording";

const session = (
    id: number,
    taskId: number,
    parent: number | null,
    status: SessionStatus = "idle",
): Session => ({ id, task_id: taskId, parent, status, title: `s${id}` }) as Session;

const kept = (one: Session, closed = false): KeptSession => ({ session: one, closed });

// An architect (1) in task 10 over planners in 20 (2) and 10 (3); the one in 20 over an
// implementer in 10 (4), and that over a reviewer in 20 (5). 6 works for nobody.
const TREE = [
    kept(session(1, 10, null)),
    kept(session(2, 20, 1)),
    kept(session(3, 10, 1)),
    kept(session(4, 10, 2, "working")),
    kept(session(5, 20, 4, "waiting")),
    kept(session(6, 20, null)),
];

const listed = (descendants: Descendant[]) =>
    descendants.map((one) => [one.session.id, one.depth, one.closed]);

describe("descendantsOf", () => {
    it("lists every session under one, each after the one it works for, the oldest first", () => {
        expect(listed(descendantsOf(TREE, 1, false))).toEqual([
            [2, 1, false],
            [4, 2, false],
            [5, 3, false],
            [3, 1, false],
        ]);
        expect(descendantsOf(TREE, 5, false)).toEqual([]);
    });

    it("walks on below a closed one, which is listed only when asked for", () => {
        const closedPlanner = TREE.map((one) =>
            one.session.id === 2 ? kept(one.session, true) : one,
        );
        expect(listed(descendantsOf(closedPlanner, 1, false))).toEqual([
            [4, 2, false],
            [5, 3, false],
            [3, 1, false],
        ]);
        expect(listed(descendantsOf(closedPlanner, 1, true))[0]).toEqual([2, 1, true]);
    });

    it("ends where a cycle written by hand comes round", () => {
        const round = [kept(session(1, 10, 2)), kept(session(2, 10, 1))];
        expect(listed(descendantsOf(round, 1, false))).toEqual([[2, 1, false]]);
    });
});

describe("descendantsElsewhere", () => {
    it("lists those of other tasks under the task's sessions, each once", () => {
        const ids = descendantsElsewhere(TREE, 10).map((one) => one.session.id);
        expect(ids.sort()).toEqual([2, 5]);
        expect(descendantsElsewhere(TREE, 20).map((one) => one.session.id)).toEqual([4]);
    });
});

describe("deepestFirst", () => {
    it("closes the deepest first and leaves the closed ones out", () => {
        const under = descendantsOf(TREE, 1, false);
        expect(deepestFirst(under)).toEqual([5, 4, 2, 3]);
        const withClosed: Descendant[] = [{ session: session(9, 10, 1), depth: 4, closed: true }];
        expect(deepestFirst(withClosed)).toEqual([]);
    });
});

describe("workerRows", () => {
    const projects = [
        {
            name: "bonsai-lint",
            tasks: [
                {
                    id: 10,
                    name: "rule-engine",
                    sessions: TREE.slice(0, 4)
                        .filter((one) => one.session.task_id === 10)
                        .map((one) => one.session),
                },
                {
                    id: 20,
                    name: "rule-docs",
                    sessions: TREE.filter((one) => one.session.task_id === 20).map(
                        (one) => one.session,
                    ),
                },
            ] as Task[],
        },
    ] as Project[];

    it("names the task of those elsewhere and which are at work, with the live status", () => {
        const fromCore = descendantsOf(TREE, 1, false).map((one) =>
            one.session.id === 3
                ? { ...one, session: { ...one.session, status: "working" as const } }
                : one,
        );
        const rows = workerRows(fromCore, projects, 10);
        expect(rows.map((row) => [row.session.id, row.depth, row.task, row.atWork])).toEqual([
            [2, 1, "rule-docs", false],
            [4, 2, null, true],
            [5, 3, "rule-docs", true],
            // The tree says idle now, whatever the core said when asked.
            [3, 1, null, false],
        ]);
    });

    it("leaves out a closed one, and one the tree no longer holds", () => {
        const gone: Descendant[] = [
            { session: session(2, 20, 1), depth: 1, closed: true },
            { session: session(99, 20, 1), depth: 1, closed: false },
        ];
        expect(workerRows(gone, projects, 10)).toEqual([]);
    });
});

describe("what goes on in a task put away", () => {
    const NOTHING: BackgroundCount = { agents: 0, commands: 0 };
    const doing = (id: number, status: SessionStatus, background = NOTHING): Session => ({
        ...session(id, 10, null, status),
        background,
    });
    const task = (id: number, sessions: Session[], groupTask: number | null = null): Task =>
        ({ id, name: `t${id}`, group_task: groupTask, archived: false, sessions }) as Task;
    const project = (name: string, tasks: Task[], members: string[] = []): Project =>
        ({ name, tasks, members, group: members.length > 0, chats: false }) as unknown as Project;
    const only = (...sessions: Session[]) => [project("storefront", [task(10, sessions)])];
    const listedIn = (projects: Project[], taskId: number) =>
        runningRows(projects, taskId).map((row) => [row.session.id, row.repository]);

    it("is each session in a turn, and each idle one that left something running", () => {
        const projects = only(
            doing(1, "working"),
            doing(2, "waiting"),
            doing(3, "idle"),
            doing(4, "errored"),
            doing(5, "idle", { agents: 1, commands: 0 }),
            doing(6, "idle", { agents: 0, commands: 1 }),
        );
        expect(listedIn(projects, 10)).toEqual([
            [1, null],
            [2, null],
            [5, null],
            [6, null],
        ]);
        expect(listedIn(projects, 11)).toEqual([]);
    });

    it("counts a group's members, each with its repository, and no member's siblings", () => {
        const projects = [
            project("fsum", [task(21, [doing(4, "waiting")], 10), task(22, [doing(5, "working")])]),
            project("storefront", [task(20, [doing(2, "working"), doing(3, "idle")], 10)]),
            project("shop", [task(10, [doing(1, "working")])], ["storefront", "fsum"]),
        ];
        expect(listedIn(projects, 10)).toEqual([
            [1, null],
            [2, "storefront"],
            [4, "fsum"],
        ]);
        expect(putAwayAsks(projects, 10, [])).toBe(true);
        expect(listedIn(projects, 21)).toEqual([[4, null]]);
    });

    it("has it ask first, as sessions elsewhere that work for its own do, and nothing else", () => {
        const elsewhere: Descendant[] = [{ session: session(9, 20, 3), depth: 1, closed: false }];
        const quiet = only(doing(3, "idle"), doing(4, "errored"));
        expect(putAwayAsks(quiet, 10, [])).toBe(false);
        expect(putAwayAsks(quiet, 10, elsewhere)).toBe(true);
        expect(putAwayAsks(only(doing(1, "working")), 10, [])).toBe(true);
        const stack = quiet.map((one) => ({
            ...one,
            tasks: one.tasks.map((of) => ({ ...of, stack: "running" as const })),
        }));
        expect(putAwayAsks(stack, 10, [])).toBe(false);
    });

    const plain = wordsFor("plain");
    const rowsOf = (...sessions: Session[]) => runningRows(only(...sessions), 10);
    const helper = (id: number, status: SessionStatus = "idle"): Session => ({
        ...doing(id, status),
        interactive: true,
    });

    it("is said to be stopped, in the words of the style", () => {
        const [one, two] = [rowsOf(doing(1, "working")), rowsOf(doing(1, "working"), helper(2))];
        expect(runningHeading(one, plain)).toBe("Work goes on in this task:");
        expect(runningStoppedSaid(one, plain)).toBe(
            "Its agent is stopped as the task is put away.",
        );
        expect(runningStoppedSaid(two, plain)).toBe(
            "Their agents are stopped as the task is put away.",
        );
    });

    it("counts an interactive helper whatever its status says, and says that it is gone for good", () => {
        expect(endsWork(helper(1))).toBe(true);
        expect(putAwayAsks(only(helper(1)), 10, [])).toBe(true);
        // It may be at work without a status that says so.
        expect(runningHeading(rowsOf(helper(1)), plain)).toBe("Work may go on in this task:");
        expect(runningHeading(rowsOf(helper(1, "working")), plain)).toBe(
            "Work goes on in this task:",
        );
        expect(helpersClosedSaid(rowsOf(doing(1, "working")), plain)).toBeNull();
        expect(helpersClosedSaid(rowsOf(doing(1, "working"), helper(2)), plain)).toBe(
            "“s2” is an interactive helper: it is closed with the task and cannot be reopened.",
        );
        expect(helpersClosedSaid(rowsOf(helper(1), helper(2), helper(3)), plain)).toBe(
            "“s1”, “s2” and “s3” are interactive helpers: they are closed with the task and cannot be reopened.",
        );
    });

    it("is said of one session closed by the same rule", () => {
        const stopped = "The agent is still working and will be stopped.";
        expect(closeStopsSaid(doing(1, "working"))).toBe(stopped);
        expect(closeStopsSaid(doing(1, "waiting", { agents: 1, commands: 0 }))).toBe(stopped);
        for (const background of [
            { agents: 1, commands: 0 },
            { agents: 0, commands: 2 },
        ]) {
            expect(closeStopsSaid(doing(1, "idle", background))).toBe(
                "What the agent left running in the background is stopped with it.",
            );
        }
        expect(closeStopsSaid(doing(1, "idle"))).toBeNull();
        expect(closeStopsSaid(doing(1, "errored"))).toBeNull();
    });
});

describe("what the dialogs say", () => {
    const plain = wordsFor("plain");

    it("counts the sessions the tick box closes", () => {
        expect(alsoCloseSaid(1, plain)).toBe("Also close the session that works for it");
        expect(alsoCloseSaid(3, plain)).toBe("Also close the 3 sessions that work for it");
        expect(alsoCloseElsewhereSaid(2, plain)).toBe(
            "Also close the 2 sessions in other tasks that work for this task's sessions",
        );
        expect(alsoCloseElsewhereSaid(1, plain)).toBe(
            "Also close the session in another task that works for this task's sessions",
        );
    });

    it("names those at work, whose agents closing stops mid-turn", () => {
        const row = (atWork: boolean) => ({
            session: session(1, 10, null),
            depth: 1,
            task: null,
            atWork,
        });
        expect(atWorkSaid([row(false)], plain)).toBeNull();
        expect(atWorkSaid([row(true), row(false)], plain)).toBe(
            "One of them is at work: closing it stops its agent mid-turn.",
        );
        expect(atWorkSaid([row(true), row(true)], plain)).toBe(
            "2 of them are at work: closing them stops their agents mid-turn.",
        );
    });
});
