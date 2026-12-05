import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Cleanup, CleanupItem, CleanupKind, CleanupRun } from "../api/types";
import {
    CLEANUP_KINDS,
    cleanableBytes,
    deleteLabel,
    followedRun,
    initialTicks,
    itemDetail,
    itemProgress,
    itemSize,
    itemTitle,
    kindButton,
    kindFigures,
    kindFiguresSaid,
    kindWording,
    runOfKind,
    runProblem,
    runSaid,
    shownAtRisk,
    tickedKeys,
    toggledTick,
} from "../cleanup";
import { useStore } from "../store";
import { formatBytes } from "../usage";
import { useWords } from "../useWords";
import { Dialog } from "./Dialog";
import { ProgressBar } from "./ProgressBar";
import { PartHead } from "./UsageFold";

/**
 * Tasks put away, what removed tasks left behind, and the snapshots: each kind on a card with
 * how many and their size, and a button that lists exactly what it deletes and asks first; above
 * them, how much they could free at most. A clean-up goes on after its dialog, or the settings,
 * are closed: how it goes is the core's, kept in the store (`cleaning`), and said in its own
 * kind's card while it runs and once it ended, when the kinds are looked at again. What is on
 * disk is measured again then too, by Storage and activity (`UsageSettings`).
 */
export function CleanupSettings() {
    const words = useWords();
    const report = useStore((state) => state.report);
    const run = useStore((state) => state.cleaning);
    const [cleanup, setCleanup] = useState<Cleanup | null>(null);
    const [asked, setAsked] = useState<CleanupKind | null>(null);
    const look = useCallback(() => {
        api.cleanup().then(setCleanup).catch(report);
    }, [report]);
    useEffect(look, [look]);
    useEffect(() => {
        useStore.getState().readCleaning(api).catch(report);
    }, [report]);
    useWhenEnded(run, look);

    return (
        <section className="usage-part" aria-label="Clean up">
            <PartHead
                title="Clean up"
                hint={
                    cleanup && (
                        <>
                            Up to <b>{formatBytes(cleanableBytes(cleanup))}</b> can go
                        </>
                    )
                }
            />
            <p className="settings-hint">
                Put-away {words.terms.tasks}, what removed {words.terms.tasks} left behind, and{" "}
                {words.snapshots.toLowerCase()}. Each button lists what it deletes and asks first,
                and one clean-up runs at a time; it goes on when you close its dialog. Nothing of a{" "}
                {words.terms.task} that is not put away, no {words.terms.branch} on a remote and no{" "}
                {words.terms.repository}'s own checkout is ever listed.
            </p>
            {cleanup === null ? (
                <p className="settings-hint">Looking…</p>
            ) : (
                <div className="cleanup-kinds">
                    {CLEANUP_KINDS.map((kind) => (
                        <KindRow
                            key={kind}
                            kind={kind}
                            items={cleanup[kind]}
                            run={runOfKind(run, kind)}
                            onAsk={() => setAsked(kind)}
                        />
                    ))}
                </div>
            )}
            {asked && cleanup && (
                <CleanupDialog kind={asked} items={cleanup[asked]} onClose={() => setAsked(null)} />
            )}
        </section>
    );
}

/**
 * Calls `then` once each time a clean-up ends while this is shown: one seen running, or begun
 * since; not one that had ended before, which what is shown was read after.
 */
export function useWhenEnded(run: CleanupRun | null, then: () => void) {
    const [shown] = useState(Date.now);
    const running = useRef<number | null>(null);
    const latest = useRef(then);
    latest.current = then;
    const began = run?.began ?? null;
    const ended = run?.ended ?? false;
    useEffect(() => {
        if (began === null) {
            return;
        }
        if (!ended) {
            running.current = began;
        } else if (running.current === began || began >= shown) {
            running.current = null;
            latest.current();
        }
    }, [began, ended, shown]);
}

/**
 * How a clean-up goes, with a bar and a mark that moves while it runs, or how it ended. `items`
 * are its kind's as listed, to name what it deletes now.
 */
function RunStatus({ run, items }: { run: CleanupRun; items: CleanupItem[] }) {
    const words = useWords();
    const said = runSaid(run, items, words);
    const running = !run.ended;
    return (
        <div className="cleanup-status" data-problem={said.problem} role="status">
            <p className={running ? "cleanup-status-line cleanup-busy" : "cleanup-status-line"}>
                {said.line}
            </p>
            {running && <ProgressBar label="Cleaning up" share={said.share} />}
            {said.detail && <p className="cleanup-status-detail">{said.detail}</p>}
        </div>
    );
}

interface KindRowProps {
    kind: CleanupKind;
    items: CleanupItem[];
    /** The kind's clean-up, running or the last one, which its row tells of. */
    run: CleanupRun | null;
    onAsk(): void;
}

/**
 * One kind's card: its name and what it is, how many and their size, how many of them could not
 * be measured, and the button that asks to delete them, which waits while there are none. While
 * the kind's clean-up runs, the button says so and still opens the dialog that follows it item
 * by item, and under the card a bar and a moving line say how far it is; once it ended, how.
 * The other kinds' buttons stay as they are: their dialogs say another clean-up is under way.
 */
function KindRow({ kind, items, run, onAsk }: KindRowProps) {
    const words = useWords();
    const { label, detail } = kindWording(kind, words);
    const { count, size, unmeasured } = kindFigures(items);
    const button = kindButton(kind, items.length, run);
    return (
        <div className="usage-card cleanup-kind">
            <div className="usage-said">
                <p className="settings-label">{label}</p>
                <p className="settings-hint">{unmeasured ? `${detail}, ${unmeasured}` : detail}</p>
            </div>
            <span className="cleanup-figures">
                {count}
                {size && (
                    <>
                        {" · "}
                        <b>{size}</b>
                    </>
                )}
            </span>
            <button
                type="button"
                className="button cleanup-ask"
                disabled={button.disabled}
                data-running={button.running}
                aria-label={`${button.verb}: ${label}`}
                onClick={onAsk}
            >
                {button.text}
            </button>
            {run && <RunStatus run={run} items={items} />}
        </div>
    );
}

interface DialogProps {
    kind: CleanupKind;
    /** The kind's items as last listed: after a clean-up, what is left of them. */
    items: CleanupItem[];
    onClose(): void;
}

/**
 * Lists what a kind's clean-up deletes and asks. Everything that loses no work is ticked;
 * what would lose work found nowhere else is listed apart, unticked, and goes only if each is
 * ticked on its own. While its kind's clean-up runs, here or found running as it opened, it
 * shows how that goes, item by item; once it ends, the dialog closes if everything went, or
 * says what did not. It can be closed meanwhile: the clean-up goes on.
 */
function CleanupDialog({ kind, items, onClose }: DialogProps) {
    const words = useWords();
    const [ticks, setTicks] = useState(() => initialTicks(items));
    const run = useStore((state) => state.cleaning);
    const followed = useFollowed(run, kind, onClose);
    const { title, what } = kindWording(kind, words);
    const chosen = tickedKeys(items, ticks);
    const safe = items.filter((item) => !item.at_risk);
    const atRisk = items.filter((item) => item.at_risk);
    const toggle = (key: string) => setTicks((now) => toggledTick(now, key));
    const underWay = run !== null && !run.ended;
    const busy = followed !== null && !followed.ended;

    const clean = () => {
        const ask = { kind, items, keys: chosen, atRisk: shownAtRisk(items, chosen) };
        void useStore.getState().cleanUp(api, ask);
    };

    // Opened from the settings, over them: Esc closes this one and leaves them open. What is
    // ticked is the user's choice, so a click beside it closes nothing. No main button, so the
    // keyboard starts on the first item and a stray Enter deletes nothing.
    return (
        <Dialog
            title={title}
            badge={<span className="cleanup-badge">{kindFiguresSaid(items)}</span>}
            size="medium"
            onClose={onClose}
            // Once a clean-up it follows began, leaving it stops nothing, so it is no Cancel.
            dismiss={followed === null ? "Cancel" : "Close"}
            problem={followed?.ended ? runProblem(followed) : null}
            busy={underWay}
            actions={
                <button
                    type="button"
                    className="button button-danger"
                    disabled={chosen.length === 0 || underWay}
                    onClick={clean}
                >
                    {deleteLabel(kind, chosen.length, busy)}
                </button>
            }
        >
            {followed && !followed.ended ? (
                <RunStatus run={followed} items={items} />
            ) : (
                <p>{what}</p>
            )}
            {underWay && followed === null && (
                <p className="settings-hint">
                    Another clean-up is under way: this one can start once it has ended.
                </p>
            )}
            <Items
                kind={kind}
                items={safe}
                ticks={ticks}
                run={followed}
                locked={underWay}
                onToggle={toggle}
            />
            {atRisk.length > 0 && (
                <div className="cleanup-risk">
                    <h3>Would lose work found nowhere else</h3>
                    <p>Each is deleted only if you tick it.</p>
                    <Items
                        kind={kind}
                        items={atRisk}
                        ticks={ticks}
                        run={followed}
                        locked={underWay}
                        onToggle={toggle}
                    />
                </div>
            )}
        </Dialog>
    );
}

/**
 * The clean-up of `kind` the dialog follows: one that began after it opened, or that it saw
 * running; `null` for none. Once one it follows ends with everything gone as asked, the
 * dialog is closed.
 */
function useFollowed(
    run: CleanupRun | null,
    kind: CleanupKind,
    onClose: () => void,
): CleanupRun | null {
    const [opened] = useState(Date.now);
    const [seen, setSeen] = useState<number | null>(null);
    const ours = run !== null && run.kind === kind ? run : null;
    const runningBegan = ours !== null && !ours.ended ? ours.began : null;
    useEffect(() => {
        if (runningBegan !== null) {
            setSeen(runningBegan);
        }
    }, [runningBegan]);
    const followed = followedRun(ours, kind, opened, seen);
    const wentWell = followed?.ended === true && runProblem(followed) === null;
    const close = useRef(onClose);
    close.current = onClose;
    useEffect(() => {
        if (wentWell) {
            close.current();
        }
    }, [wentWell]);
    return followed;
}

interface ItemsProps {
    kind: CleanupKind;
    items: CleanupItem[];
    ticks: string[];
    /** The clean-up the dialog follows, to say where each item is in it. */
    run: CleanupRun | null;
    /** Whether ticks cannot change: a clean-up is under way. */
    locked: boolean;
    onToggle(key: string): void;
}

/**
 * Items to tick, each with what it is, why it is there, since when, its size, and where it is
 * in the clean-up the dialog follows.
 */
function Items({ kind, items, ticks, run, locked, onToggle }: ItemsProps) {
    const now = Date.now() / 1000;
    if (items.length === 0) {
        return null;
    }
    return (
        <ul className="cleanup-items">
            {items.map((item) => (
                <li key={item.key}>
                    <label className="cleanup-item">
                        <input
                            type="checkbox"
                            checked={ticks.includes(item.key)}
                            disabled={locked}
                            onChange={() => onToggle(item.key)}
                        />
                        <span className="cleanup-what">
                            <span className="cleanup-name" title={item.name}>
                                {itemTitle(kind, item)}
                            </span>
                            <span className="cleanup-detail">{itemDetail(kind, item, now)}</span>
                            <ItemProgress run={run} kind={kind} itemKey={item.key} />
                        </span>
                        <span className="cleanup-size">{itemSize(item)}</span>
                    </label>
                </li>
            ))}
        </ul>
    );
}

/** Where an item is in the clean-up the dialog follows, if it has come to it. */
function ItemProgress({
    run,
    kind,
    itemKey,
}: {
    run: CleanupRun | null;
    kind: CleanupKind;
    itemKey: string;
}) {
    const progress = itemProgress(run, kind, itemKey);
    if (progress === null) {
        return null;
    }
    const now = run?.current === itemKey && !run.ended;
    const kept = run?.cleaned.kept.some((one) => one.key === itemKey) === true;
    return (
        <span
            className={now ? "cleanup-progress cleanup-busy" : "cleanup-progress"}
            data-kept={kept}
        >
            {progress}
        </span>
    );
}
