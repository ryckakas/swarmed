// PROTOTYPE: the three variants, the phone's frame, and the switcher.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Session, Task } from "./data";
import {
    AskCard,
    Blocked,
    CommonSheets,
    Composer,
    DiffPage,
    FileList,
    GoOn,
    HostLine,
    Icon,
    IconBtn,
    kindOf,
    Mark,
    NewTask,
    ReviewBar,
    SheetFrame,
    statusSaid,
    Talk,
    usePress,
} from "./parts";
import {
    address,
    back,
    type Net,
    start,
    useHost,
    useP,
    type Variant,
    waits,
    wantsLook,
} from "./state";

const NAMES: Record<Variant, string> = {
    A: "Tabs: what waits is home",
    B: "Drawer: the conversation is home",
    C: "Board: tasks are home",
};
const useOne = () => {
    const host = useHost();
    const id = useP((state) => state.route.session);
    return host.sessions.find((one) => one.id === id) ?? null;
};
const taskOf = (tasks: Task[], one: Session) => tasks.find((task) => task.id === one.task);
function Place({ one }: { one: Session }) {
    const task = taskOf(useHost().tasks, one);
    return (
        <small className="p-place">
            {task?.project} / {task?.name}
        </small>
    );
}
/** The page of one changed file, the same everywhere: a diff wants the whole screen. */
function FilePage({ one }: { one: Session }) {
    const path = useP((state) => state.route.file);
    const go = useP((state) => state.go);
    const file = taskOf(useHost().tasks, one)?.files.find((each) => each.path === path);
    if (!file) return null;
    return (
        <div className="p-page p-over">
            <HostLine />
            <header className="p-head">
                <IconBtn icon="back" label="Back" onClick={back} />
                <div className="p-title">
                    <b>{file.path.split("/").at(-1)}</b>
                    <small className="p-place">{file.path}</small>
                </div>
            </header>
            <div className="p-scroll">
                <DiffPage one={one} file={file} />
            </div>
            <ReviewBar one={one} onSent={() => go({ file: null, page: "talk", sheet: null })} />
        </div>
    );
}
function SessionRow({ one, place }: { one: Session; place?: boolean }) {
    const go = useP((state) => state.go);
    return (
        <button
            type="button"
            className="p-session"
            data-kind={kindOf(one)}
            data-child={!!one.parent}
            data-off={!!one.closed}
            {...usePress(one.id)}
            onClick={() => go({ session: one.id, page: "talk", sheet: null })}
        >
            <Mark one={one} />
            <span>
                {one.title}
                {place ? (
                    <Place one={one} />
                ) : (
                    <small>{one.closed ? "Closed" : statusSaid(one)}</small>
                )}
            </span>
            {one.pinned && <Icon name="pin" />}
            <time>{one.since}</time>
        </button>
    );
}
function Tree() {
    const host = useHost();
    const { set, say, hosts } = useP();
    const [done, setDone] = useState(false);
    const projects = [...new Set(host.tasks.map((task) => task.project))];
    const doneTasks = host.tasks.filter((task) => task.done);
    const bring = (id: number) => {
        set({
            hosts: hosts.map((h) => ({
                ...h,
                tasks: h.tasks.map((t) => (t.id === id ? { ...t, done: false } : t)),
            })),
        });
        say("Brought back");
    };
    return (
        <div className="p-tree">
            {projects.map((project) => (
                <section key={project}>
                    <h2>{project}</h2>
                    {host.tasks
                        .filter((task) => task.project === project && !task.done)
                        .map((task) => (
                            <div key={task.id} className="p-task">
                                <h4>
                                    <Icon name="branch" /> {task.name}
                                </h4>
                                {host.sessions
                                    .filter((one) => one.task === task.id)
                                    .map((one) => (
                                        <SessionRow key={one.id} one={one} />
                                    ))}
                            </div>
                        ))}
                </section>
            ))}
            {doneTasks.length > 0 && (
                <section>
                    <button type="button" className="p-link" onClick={() => setDone(!done)}>
                        {doneTasks.length} done
                    </button>
                    {done &&
                        doneTasks.map((task) => (
                            <div key={task.id} className="p-doneline">
                                {task.name}
                                <button
                                    type="button"
                                    className="p-btn p-small"
                                    onClick={() => bring(task.id)}
                                >
                                    Bring back
                                </button>
                            </div>
                        ))}
                </section>
            )}
        </div>
    );
}
function SearchPage() {
    const host = useHost();
    const [text, setText] = useState("");
    const found = host.sessions.filter(
        (one) =>
            text &&
            (one.title + one.items.map((i) => i.text).join(" "))
                .toLowerCase()
                .includes(text.toLowerCase()),
    );
    return (
        <div className="p-tree">
            <input
                className="p-input"
                placeholder="Search what was said, in any session"
                value={text}
                onChange={(event) => setText(event.target.value)}
            />
            {found.map((one) => (
                <SessionRow key={one.id} one={one} place />
            ))}
            {text && found.length === 0 && <p className="p-none">Nothing found.</p>}
        </div>
    );
}
const useWaiting = () => useHost().sessions.filter(waits);

/** Another session that waits, seen from inside a conversation: one tap goes to it. */
function NextStrip({ one }: { one: Session | null }) {
    const go = useP((state) => state.go);
    const others = useWaiting().filter((each) => each.id !== one?.id);
    const next = others[0];
    if (!next) return null;
    return (
        // In place of this conversation, so that going back leads to the list, not through each.
        <button
            type="button"
            className="p-next"
            onClick={() => go({ session: next.id, page: "talk" }, true)}
        >
            <Mark one={next} />
            <span>{next.title}</span>
            <b>{others.length === 1 ? "Go" : `1 of ${others.length}`}</b>
            <Icon name="right" />
        </button>
    );
}

/* A: four tabs at the thumb. Requests are answered on the first one, without opening anything. */
function WaitingCard({ one }: { one: Session }) {
    const go = useP((state) => state.go);
    // Once answered it keeps its place and height until the tab is left, so that the next card's
    // Allow never slides under the finger that just tapped this one.
    const card = useRef<HTMLElement>(null);
    const [height, setHeight] = useState(0);
    const open = one.ask !== undefined || one.status === "errored";
    // biome-ignore lint/correctness/useExhaustiveDependencies: measured while it still asks
    useLayoutEffect(() => {
        if (open) setHeight(card.current?.offsetHeight ?? 0);
    });
    return (
        <article
            ref={card}
            className="p-card"
            data-kind={kindOf(one)}
            style={open ? {} : { minHeight: height, boxSizing: "border-box" }}
        >
            <button
                type="button"
                className="p-cardhead"
                {...usePress(one.id)}
                onClick={() => go({ session: one.id, page: "talk" })}
            >
                <Mark one={one} />
                <span>
                    {one.title}
                    <Place one={one} />
                </span>
                <time>{one.since}</time>
                <Icon name="right" />
            </button>
            {!open && (
                <p className="p-settled">
                    {one.items.findLast((item) => item.who === "tools" || item.who === "me")?.text}
                </p>
            )}
            <AskCard one={one} />
            {one.status === "errored" && (
                <div className="p-ask">
                    <p className="p-error">{one.items.at(-1)?.text}</p>
                    <GoOn one={one} />
                </div>
            )}
        </article>
    );
}
function WaitingPage() {
    const all = useHost().sessions.filter(wantsLook);
    const [kept, setKept] = useState<number[]>([]);
    const asking = all.filter((one) => one.status !== "idle").map((one) => one.id);
    const added = asking.filter((id) => !kept.includes(id));
    if (added.length > 0) setKept([...kept, ...added]);
    const sessions = useHost().sessions;
    const loud = sessions.filter((one) => kept.includes(one.id) && !one.closed && !one.snoozed);
    const fresh = all.filter((one) => one.status === "idle" && !kept.includes(one.id));
    return (
        <div className="p-tree">
            <h1>{asking.length ? "Awaiting you" : "Nothing awaits you"}</h1>
            {loud.map((one) => (
                <WaitingCard key={one.id} one={one} />
            ))}
            {fresh.length > 0 && <h2>Hatched</h2>}
            {fresh.map((one) => (
                <SessionRow key={one.id} one={one} place />
            ))}
        </div>
    );
}
function VariantA() {
    const { route, go } = useP();
    const one = useOne();
    const waiting = useWaiting().length;
    if (one) return <SessionA one={one} />;
    const tabs = [
        ["waiting", "bell", "Waiting"],
        ["tasks", "tree", "Tasks"],
        ["new", "plus", "New"],
        ["search", "search", "Search"],
    ] as const;
    return (
        <div className="p-page">
            <HostLine />
            <div className="p-scroll">
                {route.tab === "waiting" && <WaitingPage />}
                {route.tab === "tasks" && <Tree />}
                {route.tab === "search" && <SearchPage />}
                {route.tab === "new" && (
                    <NewTask onStarted={(id) => go({ session: id, tab: "tasks" })} />
                )}
            </div>
            <nav className="p-tabs">
                {tabs.map(([tab, icon, label]) => (
                    <button
                        key={tab}
                        type="button"
                        aria-current={route.tab === tab}
                        onClick={() => go({ tab })}
                    >
                        <Icon name={icon} />
                        {label}
                        {tab === "waiting" && waiting > 0 && <b className="p-badge">{waiting}</b>}
                    </button>
                ))}
            </nav>
        </div>
    );
}
function SessionA({ one }: { one: Session }) {
    const { route, go } = useP();
    const files = taskOf(useHost().tasks, one)?.files.length ?? 0;
    return (
        <div className="p-page">
            <HostLine />
            <header className="p-head">
                <IconBtn icon="back" label="Back" onClick={back} />
                <div className="p-title">
                    <b>{one.title}</b>
                    <Place one={one} />
                </div>
                <IconBtn
                    icon="more"
                    label="More"
                    onClick={() => go({ sheet: "tidy", about: one.id })}
                />
            </header>
            <NextStrip one={one} />
            <div className="p-seg p-pages">
                <button
                    type="button"
                    aria-pressed={route.page === "talk"}
                    onClick={() => go({ page: "talk" }, true)}
                >
                    Conversation
                </button>
                <button
                    type="button"
                    aria-pressed={route.page === "changes"}
                    onClick={() => go({ page: "changes" }, true)}
                >
                    Changes {files > 0 && files}
                </button>
            </div>
            <div className="p-scroll">
                {route.page === "talk" ? <Talk one={one} /> : <FileList one={one} />}
            </div>
            {route.page === "talk" ? (
                <>
                    {one.ask && (
                        <div className="p-dock">
                            <AskCard one={one} />
                        </div>
                    )}
                    <Composer one={one} />
                </>
            ) : (
                <ReviewBar one={one} onSent={() => go({ page: "talk" }, true)} />
            )}
        </div>
    );
}

/* B: always in a conversation; everything else comes over it from the side or below. */
function VariantB() {
    const { route, go } = useP();
    const host = useHost();
    const one = useOne();
    const others = useWaiting().filter((each) => each.id !== one?.id);
    const task = one && taskOf(host.tasks, one);
    const added = task?.files.reduce((sum, file) => sum + file.added, 0) ?? 0;
    return (
        <div className="p-page">
            <HostLine />
            <header className="p-head">
                <IconBtn
                    icon="menu"
                    label="Sessions"
                    badge={others.length}
                    onClick={() => go({ sheet: "drawer" })}
                />
                <div className="p-title">
                    <b>{one ? one.title : "New task"}</b>
                    {one && <Place one={one} />}
                </div>
                {one && added > 0 && (
                    <button
                        type="button"
                        className="p-changes"
                        onClick={() => go({ sheet: "changes" })}
                    >
                        ±{added}
                    </button>
                )}
                {one && (
                    <IconBtn
                        icon="more"
                        label="More"
                        onClick={() => go({ sheet: "tidy", about: one.id })}
                    />
                )}
            </header>
            <NextStrip one={one} />
            <div className="p-scroll">
                {one ? (
                    <Talk one={one} ask={<AskCard one={one} />} />
                ) : (
                    <NewTask onStarted={(id) => go({ session: id })} />
                )}
            </div>
            {one && <Composer one={one} />}
            {route.sheet === "drawer" && (
                <SheetFrame side>
                    <HostLine />
                    <div className="p-drawertop">
                        <button
                            type="button"
                            className="p-btn"
                            onClick={() => go({ session: null, sheet: null })}
                        >
                            <Icon name="plus" /> New task
                        </button>
                    </div>
                    <div className="p-scroll">
                        <SearchPage />
                        <Tree />
                    </div>
                </SheetFrame>
            )}
            {route.sheet === "changes" && one && (
                <SheetFrame tall>
                    <div className="p-scroll">
                        <FileList one={one} />
                    </div>
                    <ReviewBar one={one} onSent={() => go({ sheet: null })} />
                </SheetFrame>
            )}
        </div>
    );
}

/* C: a board of tasks; what waits is answered one after another in a deck that comes up from below. */
function Deck() {
    const waiting = useWaiting();
    const go = useP((state) => state.go);
    const open = useP((state) => state.route.session);
    // Opened from a conversation, it starts with that one.
    const [at, setAt] = useState(
        Math.max(
            0,
            waiting.findIndex((each) => each.id === open),
        ),
    );
    const one = waiting[Math.min(at, waiting.length - 1)];
    const said = one?.items.filter((item) => item.who === "agent").at(-1)?.text;
    if (!one)
        return (
            <SheetFrame>
                <div className="p-empty">
                    <Mark one={{ status: "idle" } as Session} />
                    <h3>Nothing awaits you</h3>
                    <button type="button" className="p-btn" onClick={back}>
                        Back to the board
                    </button>
                </div>
            </SheetFrame>
        );
    return (
        <SheetFrame>
            <div className="p-deckhead">
                <Mark one={one} />
                <button
                    type="button"
                    onClick={() => go({ session: one.id, sheet: null, page: "talk" })}
                >
                    <b>{one.title}</b>
                    <Place one={one} />
                </button>
                {waiting.length > 1 && (
                    <button
                        type="button"
                        className="p-btn p-small"
                        onClick={() => setAt((at + 1) % waiting.length)}
                    >
                        {(at % waiting.length) + 1} of {waiting.length} <Icon name="right" />
                    </button>
                )}
            </div>
            {said && <p className="p-context">{said}</p>}
            <AskCard key={one.id} one={one} />
        </SheetFrame>
    );
}
function VariantC() {
    const { route, go } = useP();
    const host = useHost();
    const one = useOne();
    const waiting = useWaiting();
    const tasks = host.tasks.filter((task) => !task.done);
    const of = (task: Task) =>
        host.sessions.filter((each) => each.task === task.id && !each.closed);
    const weight = (task: Task) =>
        Math.max(
            0,
            ...of(task).map((each) =>
                waits(each)
                    ? 4
                    : each.status === "errored"
                      ? 3
                      : each.unread
                        ? 2
                        : each.status === "working"
                          ? 1
                          : 0,
            ),
        );
    if (one) return <SessionC one={one} />;
    if (route.tab === "new" || route.tab === "search")
        return (
            <div className="p-page">
                <HostLine />
                <header className="p-head">
                    <IconBtn icon="back" label="Back" onClick={back} />
                    <div className="p-title">
                        <b>{route.tab === "new" ? "New task" : "Everything"}</b>
                    </div>
                </header>
                <div className="p-scroll">
                    {route.tab === "new" ? (
                        <NewTask onStarted={(id) => go({ session: id, tab: "tasks" })} />
                    ) : (
                        <>
                            <SearchPage />
                            <Tree />
                        </>
                    )}
                </div>
            </div>
        );
    return (
        <div className="p-page">
            <HostLine />
            <header className="p-head">
                <div className="p-title p-wide">
                    <b>Hive</b>
                </div>
                <IconBtn
                    icon="search"
                    label="Search and all sessions"
                    onClick={() => go({ tab: "search" })}
                />
            </header>
            <div className="p-scroll p-board">
                {[...tasks]
                    .sort((a, b) => weight(b) - weight(a))
                    .map((task) => (
                        <article key={task.id} className="p-tile" data-weight={weight(task)}>
                            <small>{task.project}</small>
                            <h3>{task.name}</h3>
                            {of(task).map((each) => (
                                <SessionRow key={each.id} one={each} />
                            ))}
                        </article>
                    ))}
            </div>
            <div className="p-dockbar">
                <button
                    type="button"
                    className="p-await"
                    data-none={waiting.length === 0}
                    onClick={() => go({ sheet: "deck" })}
                >
                    {waiting.length
                        ? `${waiting.length} await${waiting.length === 1 ? "s" : ""} you`
                        : "Nothing awaits you"}
                </button>
                <button
                    type="button"
                    className="p-fab"
                    aria-label="New task"
                    onClick={() => go({ tab: "new" })}
                >
                    <Icon name="plus" />
                </button>
            </div>
            {route.sheet === "deck" && <Deck />}
        </div>
    );
}
function SessionC({ one }: { one: Session }) {
    const { route, go } = useP();
    const swipe = (event: React.UIEvent<HTMLDivElement>) => {
        const box = event.currentTarget;
        const page = box.scrollLeft > box.clientWidth / 2 ? "changes" : "talk";
        if (page !== useP.getState().route.page) go({ page }, true);
    };
    return (
        <div className="p-page">
            <HostLine />
            <header className="p-head">
                <IconBtn icon="back" label="Back" onClick={back} />
                <div className="p-title">
                    <b>{one.title}</b>
                    <small className="p-dots">
                        <i data-on={route.page === "talk"} />
                        <i data-on={route.page === "changes"} />
                        {route.page === "talk" ? "Conversation, swipe for changes" : "Changes"}
                    </small>
                </div>
                <IconBtn
                    icon="more"
                    label="More"
                    onClick={() => go({ sheet: "tidy", about: one.id })}
                />
            </header>
            <div className="p-swipe" onScroll={swipe}>
                <div>
                    <div className="p-scroll">
                        <Talk one={one} />
                    </div>
                    {one.ask ? (
                        <button
                            type="button"
                            className="p-await p-answer"
                            onClick={() => go({ sheet: "deck" })}
                        >
                            {one.ask.kind === "question" ? "Answer its questions" : "Allow or deny"}
                        </button>
                    ) : null}
                    <Composer one={one} />
                </div>
                <div>
                    <div className="p-scroll">
                        <FileList one={one} />
                    </div>
                    <ReviewBar
                        one={one}
                        onSent={() =>
                            document
                                .querySelector(".p-swipe")
                                ?.scrollTo({ left: 0, behavior: "smooth" })
                        }
                    />
                </div>
            </div>
            {route.sheet === "deck" && <Deck />}
        </div>
    );
}

function Phone() {
    const { variant, net, toast } = useP();
    const one = useOne();
    const route = useP((state) => state.route);
    const blocked = net === "cold" || net === "revoked" || net === "version";
    return (
        <div className="p-phone">
            {blocked ? (
                <div className="p-page">
                    <HostLine />
                    <Blocked />
                </div>
            ) : (
                <>
                    {variant === "A" && <VariantA />}
                    {variant === "B" && <VariantB />}
                    {variant === "C" && <VariantC />}
                    {one && route.file && <FilePage one={one} />}
                </>
            )}
            <CommonSheets />
            {toast && (
                <div className="p-toast" role="status">
                    {toast}
                </div>
            )}
        </div>
    );
}
const NETS: [Net, string][] = [
    ["ok", "Connected"],
    ["offline", "Phone offline"],
    ["silent", "Host not answering"],
    ["cold", "Cold start, no host"],
    ["revoked", "Unpaired"],
    ["version", "Versions do not fit"],
];

/** Not part of the design: which variant, and which state of the world. */
function Switcher() {
    const { variant, net, several, set } = useP();
    const step = (by: number) => {
        const all: Variant[] = ["A", "B", "C"];
        start(all[(all.indexOf(variant) + by + 3) % 3] ?? "A");
    };
    // biome-ignore lint/correctness/useExhaustiveDependencies: keeps the address true
    useEffect(() => history.replaceState(history.state, "", address()), [net, several, variant]);
    useEffect(() => {
        const key = (event: KeyboardEvent) => {
            if ((event.target as HTMLElement).matches("input,textarea,select")) return;
            if (event.key === "ArrowLeft") step(-1);
            if (event.key === "ArrowRight") step(1);
        };
        window.addEventListener("keydown", key);
        return () => window.removeEventListener("keydown", key);
    });
    return (
        <div className="p-switcher">
            <button type="button" onClick={() => step(-1)} aria-label="Previous variant">
                ←
            </button>
            <b>
                {variant}
                <span> {NAMES[variant]}</span>
            </b>
            <button type="button" onClick={() => step(1)} aria-label="Next variant">
                →
            </button>
            <select
                value={net}
                aria-label="Connection"
                onChange={(event) => set({ net: event.target.value as Net })}
            >
                {NETS.map(([value, label]) => (
                    <option key={value} value={value}>
                        {label}
                    </option>
                ))}
            </select>
            <button type="button" onClick={() => set({ several: !several })}>
                {several ? "2 hosts" : "1 host"}
            </button>
        </div>
    );
}
export function Prototype() {
    return (
        <div className="p-stage">
            <Phone />
            <Switcher />
        </div>
    );
}
