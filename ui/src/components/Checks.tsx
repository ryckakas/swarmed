import { type ReactNode, useState } from "react";
import type { Check, Pull } from "../api/types";
import { reportOf } from "../checkReports";
import {
    CHECKS_SEARCHED_FROM,
    type CheckGroup,
    type CheckItem,
    checkSaid,
    checksBar,
    checksMatching,
    countsInOrder,
    groupedChecks,
    groupSaid,
    pullTone,
    requiredTag,
} from "../pulls";
import { useWords } from "../useWords";
import { FindBox } from "./FindBox";

/** An outcome in a word, as a count of checks says it: "2 running". */
const OUTCOMES: Record<Check["outcome"], string> = {
    passed: "passed",
    failed: "failed",
    running: "running",
    skipped: "skipped",
};

/** What a check's row says of its outcome where its icon is not enough: passing says nothing. */
const ROW_WORDS: Partial<Record<Check["outcome"], string>> = {
    running: "Running…",
    skipped: "Skipped",
};

/** Each outcome's shape inside a ring: a cross, a turning arc, a tick, a dash. */
const OUTCOME_SHAPES: Record<Check["outcome"], ReactNode> = {
    failed: (
        <>
            <circle cx="8" cy="8" r="6.5" />
            <path d="M6 6l4 4M10 6l-4 4" />
        </>
    ),
    running: <path d="M8 1.5a6.5 6.5 0 1 1-6.5 6.5" />,
    passed: (
        <>
            <circle cx="8" cy="8" r="6.5" />
            <path d="M5.3 8.2l1.8 1.8 3.6-3.8" />
        </>
    ),
    skipped: (
        <>
            <circle cx="8" cy="8" r="6.5" />
            <path d="M5.5 8h5" />
        </>
    ),
};

/**
 * A check's outcome as a shape in its colour, so it is not told by colour alone. A running one
 * turns while it runs.
 */
export function OutcomeIcon({ outcome }: { outcome: Check["outcome"] }) {
    return (
        <svg className="check-icon" data-outcome={outcome} viewBox="0 0 16 16" aria-hidden="true">
            {OUTCOME_SHAPES[outcome]}
        </svg>
    );
}

interface ChecksProps {
    pull: Pull;
    /** How the checks stand, in a line: the fold's own words. */
    summary: string;
    /** What failed checks reported, by their addresses, as far as it was read. */
    reported: Record<string, string>;
    onOpen(name: string): void;
}

/**
 * The checks of a pull request: a line saying how they stand, pressed to unfold them, the
 * counts as chips over a bar cut by outcome. Unfolded, the chips narrow the list to an outcome,
 * a long list has a line to find a check by name, and the checks come by workflow, a build
 * matrix as tiles. A long list scrolls in a space of its own, so a repository with dozens of
 * checks does not push the rest of the panel out of sight.
 */
export function Checks({ pull, summary, reported, onOpen }: ChecksProps) {
    // Folded until the user says: the counts and the bar already tell what failed or runs.
    const [shown, setShown] = useState(false);
    const [outcome, setOutcome] = useState<Check["outcome"] | null>(null);
    const tone = pullTone(pull);
    if (pull.checks.length === 0) {
        return (
            <p className="pull-summary" data-tone={tone}>
                {summary}
            </p>
        );
    }
    const counts = countsInOrder(pull.checks);
    // An outcome no check has any more, after a re-run, narrows to nothing: it is let go.
    const narrowed = counts.some(([known]) => known === outcome) ? outcome : null;
    return (
        <div className="pull-checks-part">
            <button
                type="button"
                className="pull-checks-head"
                aria-expanded={shown}
                title={shown ? "Folds the checks away" : "Shows each check"}
                onClick={() => setShown(!shown)}
            >
                <svg
                    className="pull-fold-chevron"
                    viewBox="0 0 10 10"
                    aria-hidden="true"
                    data-open={shown}
                >
                    <path d="M3.5 1.5 7 5 3.5 8.5" />
                </svg>
                <span className="pull-checks-said">{summary}</span>
            </button>
            {shown ? (
                <CheckFilters
                    pull={pull}
                    narrowed={narrowed}
                    onNarrow={(chosen) => setOutcome(chosen)}
                />
            ) : (
                <div className="pull-counts">
                    {counts.map(([known, count]) => (
                        <span key={known} className="pull-count" data-outcome={known}>
                            {known !== "skipped" && <OutcomeIcon outcome={known} />}
                            {count} {OUTCOMES[known]}
                        </span>
                    ))}
                </div>
            )}
            <div className="pull-bar" aria-hidden="true">
                {checksBar(pull.checks).map(([known, count]) => (
                    <span key={known} data-outcome={known} style={{ flexGrow: count }} />
                ))}
            </div>
            {shown && (
                <CheckList pull={pull} outcome={narrowed} reported={reported} onOpen={onOpen} />
            )}
        </div>
    );
}

interface FiltersProps {
    pull: Pull;
    narrowed: Check["outcome"] | null;
    onNarrow(outcome: Check["outcome"] | null): void;
}

/**
 * Over the list, the counts as buttons: All, then one per outcome that narrows the list to it.
 * Left out where every check came out the same way, as there is nothing to narrow.
 */
function CheckFilters({ pull, narrowed, onNarrow }: FiltersProps) {
    const counts = countsInOrder(pull.checks);
    if (counts.length < 2) {
        return null;
    }
    return (
        <fieldset className="pull-check-filters" aria-label="Show checks">
            <button
                type="button"
                className="pull-check-filter"
                data-all=""
                aria-pressed={narrowed === null}
                title="Shows every check"
                onClick={() => onNarrow(null)}
            >
                All {pull.checks.length}
            </button>
            {counts.map(([known, count]) => (
                <button
                    key={known}
                    type="button"
                    className="pull-check-filter"
                    data-outcome={known}
                    aria-pressed={narrowed === known}
                    title={
                        narrowed === known
                            ? "Shows every check again"
                            : `Shows only what ${OUTCOMES[known]}`
                    }
                    onClick={() => onNarrow(narrowed === known ? null : known)}
                >
                    {known !== "skipped" && <OutcomeIcon outcome={known} />}
                    {count} {OUTCOMES[known]}
                </button>
            ))}
        </fieldset>
    );
}

interface ListProps {
    pull: Pull;
    outcome: Check["outcome"] | null;
    reported: Record<string, string>;
    onOpen(name: string): void;
}

/** The checks by workflow, as narrowed, with a line to find one by name in a long list. */
function CheckList({ pull, outcome, reported, onOpen }: ListProps) {
    const [typed, setTyped] = useState("");
    const groups = groupedChecks(checksMatching(pull.checks, outcome, typed));
    return (
        <>
            {pull.checks.length >= CHECKS_SEARCHED_FROM && (
                <FindBox
                    label="Find a check by name"
                    placeholder="Find a check"
                    value={typed}
                    onChange={setTyped}
                    small={true}
                />
            )}
            <div className="pull-checks">
                {groups.map((group) => (
                    <WorkflowGroup
                        key={group.workflow ?? ""}
                        group={group}
                        named={groups.length > 1 || group.workflow !== null}
                        reported={reported}
                        onOpen={onOpen}
                    />
                ))}
                {groups.length === 0 && <p className="pull-check-none">No check matches.</p>}
            </div>
        </>
    );
}

interface GroupProps {
    group: CheckGroup;
    /** Whether its heading is drawn: checks of no workflow have none to give. */
    named: boolean;
    reported: Record<string, string>;
    onOpen(name: string): void;
}

/** A workflow's checks under its name and how they stand. */
function WorkflowGroup({ group, named, reported, onOpen }: GroupProps) {
    return (
        <section className="pull-check-group" aria-label={group.workflow ?? "Other checks"}>
            {named && group.workflow !== null && (
                <h4 className="pull-check-group-head">
                    <span>{group.workflow}</span>
                    <span className="pull-check-group-said" data-tone={group.tone}>
                        {group.said}
                    </span>
                </h4>
            )}
            <ul>
                {group.items.map((item) => (
                    <li key={itemKey(item)} className="pull-check-item">
                        <ItemView item={item} reported={reported} onOpen={onOpen} />
                    </li>
                ))}
            </ul>
        </section>
    );
}

/** Two workflows may each have a job of the same name; their details differ. */
function itemKey(item: CheckItem): string {
    return item.kind === "check"
        ? `${item.check.name}/${item.check.url ?? ""}`
        : `matrix/${item.name}`;
}

interface ItemProps {
    item: CheckItem;
    reported: Record<string, string>;
    onOpen(name: string): void;
}

function ItemView({ item, reported, onOpen }: ItemProps) {
    if (item.kind === "check") {
        return (
            <CheckRow check={item.check} report={reportOf(item.check, reported)} onOpen={onOpen} />
        );
    }
    const checks = item.tiles.map((tile) => tile.check);
    const { tone, said } = groupSaid(checks);
    return (
        <div className="pull-matrix">
            <p className="pull-matrix-head">
                <span>{item.name}</span>
                <RequiredTag checks={checks} />
                <span className="pull-check-group-said" data-tone={tone}>
                    {said}
                </span>
            </p>
            <div className="pull-tiles">
                {item.tiles.map(({ check, label }) => (
                    <button
                        key={check.name}
                        type="button"
                        className="pull-tile"
                        data-outcome={check.outcome}
                        aria-label={checkSaid(check)}
                        title={tileTitle(check, reportOf(check, reported))}
                        onClick={() => onOpen(check.name)}
                    >
                        <OutcomeIcon outcome={check.outcome} />
                        <span className="pull-tile-label">{label}</span>
                        {check.required === true && (
                            <span className="pull-tile-required" aria-hidden="true" />
                        )}
                    </button>
                ))}
            </div>
        </div>
    );
}

/**
 * Where a rule of the repository requires a check, or jobs of a matrix, a quiet tag that says
 * so: read only when the pull request is read on demand, so a check not read says nothing.
 */
function RequiredTag({ checks }: { checks: Check[] }) {
    const words = useWords();
    const tag = requiredTag(checks);
    if (tag === null) {
        return null;
    }
    const them = checks.length === 1 ? "it" : "them";
    return (
        <span
            className="pull-check-required"
            title={`A rule of the ${words.terms.repository} requires ${them} to pass before a merge`}
        >
            {tag}
        </span>
    );
}

/** What pointing at a matrix's tile says: the check, what it reported if that was read. */
function tileTitle(check: Check, report: string | null): string {
    return report === null
        ? `${checkSaid(check)}. Opens its details`
        : `${checkSaid(check)}: ${report}. Opens its details`;
}

interface RowProps {
    check: Check;
    /** What it reported, for a failed one where that was read. */
    report: string | null;
    onOpen(name: string): void;
}

/**
 * A check: its outcome as an icon, its name with what a failed one reported under it, Required
 * where a rule requires it, the outcome in a word where the icon is not enough, and Log where
 * GitHub gave its details. The whole row opens them.
 */
function CheckRow({ check, report, onOpen }: RowProps) {
    const word = ROW_WORDS[check.outcome];
    return (
        <button
            type="button"
            className="pull-check"
            data-outcome={check.outcome}
            aria-label={checkSaid(check)}
            title={`Opens the details of ${check.name}`}
            onClick={() => onOpen(check.name)}
        >
            <OutcomeIcon outcome={check.outcome} />
            {report === null ? (
                <span className="pull-check-name">{check.name}</span>
            ) : (
                <span className="pull-check-reported">
                    <span className="pull-check-name">{check.name}</span>
                    <span className="pull-check-report" title={report}>
                        {report}
                    </span>
                </span>
            )}
            <RequiredTag checks={[check]} />
            {word && <span className="pull-check-outcome">{word}</span>}
            {check.url && <span className="pull-check-log">Log</span>}
        </button>
    );
}
