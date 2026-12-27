import { type KeyboardEvent, useCallback, useEffect, useRef, useState } from "react";
import type { SiteChoice } from "../api/types";
import { SITE_WAIT_MINUTES, siteAnswerSaid, siteChoiceSaid } from "../browserSites";
import type { SiteItem } from "../transcript";
import { useDismiss } from "../useDismiss";
import { useWords } from "../useWords";
import { PressSaid } from "./PressSaid";
import { useAnswer } from "./useAnswer";

/**
 * A site a navigation of the agent's waits on in the task's browser, which is on no list: the
 * host, the address under it, and whether it is on the local network. While it is open it
 * offers Allow once, For this task, Always (this repository, or everywhere) and Refuse; once
 * answered, by the user or without them, it says in a line what came of it. The core holds the
 * navigation and keeps the session waiting meanwhile; this only sends the answer.
 */
export function SiteAsked({ sessionId, item }: { sessionId: number; item: SiteItem }) {
    const words = useWords();
    if (item.answer !== null) {
        return <p className="asked">{siteAnswerSaid(item.host, item.answer, words)}</p>;
    }
    return <SiteQuestion sessionId={sessionId} item={item} />;
}

function SiteQuestion({ sessionId, item }: { sessionId: number; item: SiteItem }) {
    const words = useWords();
    const needYou = words.status.waiting[0] ?? "Needs you";
    const { sent, sought, answer } = useAnswer<SiteChoice>(sessionId, item.requestId);
    const choose = (choice: SiteChoice) => answer(choice, { kind: "site", choice });
    const said = (choice: SiteChoice) => {
        const { label, sending } = siteChoiceSaid(choice, words);
        const pressed = sent === choice;
        return <PressSaid label={label} going={sending} pressed={pressed} sought={sought} />;
    };
    const { agent, task } = words.terms;
    return (
        <section
            className="permission site-asked"
            aria-label={`${needYou}: a new site`}
            aria-busy={sent !== null}
        >
            <div className="permission-head">
                <svg className="permission-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <circle cx="8" cy="8" r="6.25" />
                    <path d="M1.75 8h12.5M8 1.75c-2 2-2.6 4.2-2.6 6.25S6 12.25 8 14.25M8 1.75c2 2 2.6 4.2 2.6 6.25S10 12.25 8 14.25" />
                </svg>
                <div className="permission-title">
                    <p className="permission-ask site-host">{item.host}</p>
                    <p className="site-url mono">{item.url}</p>
                    {item.local && <p className="site-local">On your local network</p>}
                </div>
            </div>
            <p className="permission-why">
                The {agent}'s browser tools are opening a site that is on no list, in the {task}'s
                browser. The page waits until you answer, up to {SITE_WAIT_MINUTES} minutes, and
                does not open if you refuse.
            </p>
            <div className="permission-actions">
                <button
                    type="button"
                    className="button button-primary"
                    onClick={() => choose("once")}
                    disabled={sent !== null}
                >
                    {said("once")}
                </button>
                <button
                    type="button"
                    className="button"
                    onClick={() => choose("task")}
                    disabled={sent !== null}
                >
                    {said("task")}
                </button>
                <AlwaysMenu sent={sent} sought={sought} onChoose={choose} />
                <button
                    type="button"
                    className="button permission-deny"
                    onClick={() => choose("refuse")}
                    disabled={sent !== null}
                >
                    {said("refuse")}
                </button>
            </div>
        </section>
    );
}

/** What Always offers: the site allowed in this repository's tasks, or everywhere. */
const ALWAYS: SiteChoice[] = ["repository", "everywhere"];

/**
 * Always, with what it allows the site for chosen from a menu laid over the card: this
 * repository's tasks, or everywhere. The arrows move between the two, Escape closes it.
 */
function AlwaysMenu({
    sent,
    sought,
    onChoose,
}: {
    sent: SiteChoice | null;
    sought: boolean;
    onChoose(choice: SiteChoice): void;
}) {
    const words = useWords();
    const [open, setOpen] = useState(false);
    const wrap = useRef<HTMLSpanElement>(null);
    const button = useRef<HTMLButtonElement>(null);
    const menu = useRef<HTMLDivElement>(null);
    const close = useCallback((shown: boolean) => setOpen(shown), []);
    useDismiss(wrap, open, close);
    useEffect(() => {
        if (open) {
            menu.current?.querySelector<HTMLElement>("[role='menuitem']")?.focus();
        }
    }, [open]);
    const choose = (choice: SiteChoice) => {
        setOpen(false);
        onChoose(choice);
    };
    const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
        const items = [...(menu.current?.querySelectorAll<HTMLElement>("[role='menuitem']") ?? [])];
        const at = items.indexOf(document.activeElement as HTMLElement);
        const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
        if (event.key === "Escape") {
            event.stopPropagation();
            setOpen(false);
            button.current?.focus();
        } else if (step !== undefined) {
            event.preventDefault();
            items[(at + step + items.length) % items.length]?.focus();
        }
    };
    const sending = sent !== null && ALWAYS.includes(sent);
    const arrow = (
        <svg className="button-icon" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4.5 6.5 8 10l3.5-3.5" />
        </svg>
    );
    return (
        <span className="site-always" ref={wrap}>
            <button
                ref={button}
                type="button"
                className="button"
                aria-haspopup="menu"
                aria-expanded={open}
                onClick={() => setOpen(!open)}
                disabled={sent !== null}
            >
                <PressSaid
                    label={
                        <>
                            Always
                            {arrow}
                        </>
                    }
                    going="Allowing…"
                    pressed={sending}
                    sought={sought}
                />
                {/* Where the label's room is kept the arrow's is in it, and is the words' (app.css). */}
                {sending && arrow}
            </button>
            {open && (
                <div
                    ref={menu}
                    className="site-always-menu"
                    role="menu"
                    aria-label="Allow it always"
                    onKeyDown={onKeyDown}
                >
                    {ALWAYS.map((choice) => (
                        <button
                            key={choice}
                            type="button"
                            role="menuitem"
                            className="site-always-item"
                            onClick={() => choose(choice)}
                        >
                            {siteChoiceSaid(choice, words).label}
                        </button>
                    ))}
                </div>
            )}
        </span>
    );
}
