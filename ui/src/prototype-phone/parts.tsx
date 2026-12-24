// PROTOTYPE: the parts every variant places in its own way.
import { type ReactNode, useEffect, useRef, useState } from "react";
import { Markdown } from "../components/Markdown";
import { StatusMark } from "../components/StatusMark";
import { type Ask, type ChangedFile, type Item, type Question, type Session, VIEW } from "./data";
import { answer, back, send, startTask, useHost, useP, useRefused, waits } from "./state";

const PATHS: Record<string, string> = {
    back: "M10 3 5 8l5 5",
    more: "M8 3.2v.1M8 8v.1M8 12.8v.1",
    menu: "M2.5 4.5h11M2.5 8h11M2.5 11.5h7",
    plus: "M8 3v10M3 8h10",
    send: "M8 13V3M4 7l4-4 4 4",
    stop: "M4.5 4.5h7v7h-7z",
    bell: "M4 11V7.5a4 4 0 0 1 8 0V11l1 1H3zM7 14h2",
    tree: "M3 3v9h4M3 7h4M9.5 7h4M9.5 12h4",
    search: "M7 11.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9zM10.5 10.5 14 14",
    diff: "M8 2.5v6M5 5.5h6M5 12.5h6",
    pin: "M6 2h4l-.5 4.5L12 9H4l2.5-2.5zM8 9v5",
    moon: "M13 9.5A5.5 5.5 0 1 1 6.5 3 4.5 4.5 0 0 0 13 9.5z",
    pen: "M3 13l.7-3L10.5 3.2l2.3 2.3L6 12.3z",
    close: "M4 4l8 8M12 4l-8 8",
    check: "M3 8.5l3.5 3.5L13 4.5",
    camera: "M2.5 5h2.7L6.4 3.3h3.2L10.8 5h2.7v7.5h-11zM8 11a2.3 2.3 0 1 0 0-4.6A2.3 2.3 0 0 0 8 11z",
    image: "M2.5 3h11v10h-11zM2.5 11l3.5-3.5 3 3 1.8-1.8 2.7 2.6",
    mac: "M2 3h12v8H2zM6 13.5h4",
    down: "M4 6l4 4 4-4",
    right: "M6 4l4 4-4 4",
    branch: "M5 4.5v7M5 11.5a1.5 1.5 0 1 0 0 .1M5 4.4a1.5 1.5 0 1 0 0-.1M11 5.5a1.5 1.5 0 1 0 0-.1M11 5.6C11 8.5 5 7.5 5 10",
};
export function Icon({ name }: { name: string }) {
    return (
        <svg className="p-icon" viewBox="0 0 16 16" aria-hidden="true">
            <path d={PATHS[name]} />
        </svg>
    );
}
export function IconBtn(props: {
    icon: string;
    label: string;
    onClick(): void;
    badge?: number;
    disabled?: boolean;
}) {
    return (
        <button
            type="button"
            className="p-iconbtn"
            aria-label={props.label}
            onClick={props.onClick}
            disabled={props.disabled}
        >
            <Icon name={props.icon} />
            {!!props.badge && <b className="p-badge">{props.badge}</b>}
        </button>
    );
}
export function Mark({ one }: { one: Session }) {
    return (
        <span className="p-mark">
            <StatusMark
                status={one.status}
                unread={one.unread ?? false}
                background={{ agents: one.agents ?? 0, commands: one.commands ?? 0 } as never}
            />
        </span>
    );
}
export function statusSaid(one: Session): string {
    if (one.snoozed) return `Snoozed until ${one.snoozed}`;
    if (one.status === "waiting") return one.ask?.kind === "question" ? "Asks you" : "Needs you";
    if (one.status === "working") return "Mutating";
    if (one.status === "errored") return "Stopped with an error";
    if (one.agents) return `${one.agents} sub-agents at work`;
    return one.unread ? "Hatched" : "Dormant";
}
export const kindOf = (one: Session) =>
    one.unread && one.status === "idle"
        ? "unread"
        : one.agents && one.status === "idle"
          ? "working"
          : one.status;

/** Long press opens the tidying sheet, as a right click does on the desktop. */
export function usePress(about: number) {
    const go = useP((state) => state.go);
    const timer = useRef(0);
    const held = useRef(false);
    const open = () => {
        held.current = true;
        navigator.vibrate?.(12);
        go({ sheet: "tidy", about });
    };
    return {
        onPointerDown: () => {
            held.current = false;
            timer.current = window.setTimeout(open, 450);
        },
        onPointerUp: () => clearTimeout(timer.current),
        onPointerLeave: () => clearTimeout(timer.current),
        onPointerMove: (event: React.PointerEvent) => {
            if (Math.abs(event.movementX) + Math.abs(event.movementY) > 4)
                clearTimeout(timer.current);
        },
        onContextMenu: (event: React.MouseEvent) => event.preventDefault(),
        onClickCapture: (event: React.MouseEvent) => {
            if (held.current) {
                event.preventDefault();
                event.stopPropagation();
                held.current = false;
            }
        },
    };
}

/** Which host this is, and what is wrong with reaching it. Colour never stands alone: the name is there. */
export function HostLine() {
    const host = useHost();
    const { several, net, go, set } = useP();
    const said = {
        ok: null,
        offline: "Your phone is offline. You can read what is loaded.",
        silent: `Not answering since 14:02. It may be asleep or off, or Swarmed closed.`,
    }[net as "ok"];
    if (!(several || said)) return null;
    return (
        <div className="p-hostline" style={{ "--host": host.colour } as never}>
            {several && (
                <button type="button" onClick={() => go({ sheet: "hosts" })}>
                    <i /> {host.name} <Icon name="down" />
                </button>
            )}
            {said && (
                <span className="p-trouble">
                    {said}{" "}
                    <button type="button" onClick={() => set({ net: "ok" })}>
                        Retry
                    </button>
                </span>
            )}
        </div>
    );
}

function Tools({ item }: { item: Item }) {
    return (
        <details className="p-tools">
            <summary>
                {item.text} <Icon name="right" />
            </summary>
            {item.more?.map((one) => (
                <code key={one}>{one}</code>
            ))}
        </details>
    );
}
function AgentFrame({ item }: { item: Item }) {
    const [full, setFull] = useState(false);
    const frame = <iframe title={item.text} sandbox="allow-scripts" srcDoc={VIEW} />;
    return (
        <figure className="p-view" data-full={full}>
            <figcaption>
                <span>
                    {item.text}{" "}
                    <small>
                        {item.who === "app" ? "App of an MCP server" : "View by the agent"}
                    </small>
                </span>
                <button type="button" onClick={() => setFull(!full)}>
                    {full ? "Close" : "Full screen"}
                </button>
            </figcaption>
            {frame}
        </figure>
    );
}
function Line({ item }: { item: Item }) {
    if (item.who === "me")
        return (
            <div className="p-me">
                {!!item.images && <span className="p-thumbs">{"▣ ".repeat(item.images)}</span>}
                {item.text}
            </div>
        );
    if (item.who === "tools") return <Tools item={item} />;
    if (item.who === "view" || item.who === "app") return <AgentFrame item={item} />;
    if (item.who === "host")
        return (
            <div className="p-onhost">
                <Icon name="mac" /> {item.text}: this is on the host, not on the phone.
            </div>
        );
    if (item.who === "error") return <div className="p-error">{item.text}</div>;
    return <Markdown text={item.text} />;
}

/** The words of a conversation, from its end. `ask` is drawn at its end where a variant wants it so. */
export function Talk({ one, ask }: { one: Session; ask?: ReactNode }) {
    const end = useRef<HTMLDivElement>(null);
    const edit = useP((state) => state.edit);
    const count = one.items.length + one.queue.length + (one.ask ? 1 : 0);
    // biome-ignore lint/correctness/useExhaustiveDependencies: as it grows
    useEffect(() => {
        end.current?.scrollIntoView({ block: "end" });
        if (one.unread) edit(one.id, () => ({ unread: false }));
    }, [count, one.id]);
    return (
        <div className="p-talk">
            {one.items.map((item, at) => (
                <Line key={`${one.id}-${at}`} item={item} />
            ))}
            {one.status === "working" && (
                <div className="p-now">
                    <Mark one={one} /> Mutating…
                </div>
            )}
            {one.status === "errored" && <GoOn one={one} />}
            {ask}
            {one.queue.map((text) => (
                <div key={text} className="p-me p-queued">
                    {text}
                    <small>
                        Queued, sent when the turn ends{" "}
                        <button
                            type="button"
                            onClick={() =>
                                edit(one.id, (now) => ({
                                    queue: now.queue.filter((q) => q !== text),
                                    draft: text,
                                }))
                            }
                        >
                            Take back
                        </button>
                    </small>
                </div>
            ))}
            <div ref={end} className="p-end" />
        </div>
    );
}
export function GoOn({ one }: { one: Session }) {
    const refused = useRefused();
    return (
        <button
            type="button"
            className="p-btn"
            disabled={refused !== null}
            onClick={() => send({ ...one, status: "idle" }, "Go on")}
        >
            Go on
        </button>
    );
}

/** What the agent asks. `where` it stands decides only how much room it takes. */
export function AskCard({ one, onDone }: { one: Session; onDone?: (() => void) | undefined }) {
    if (!one.ask) return null;
    return one.ask.kind === "question" ? (
        <Questions key={one.id} one={one} questions={one.ask.questions} onDone={onDone} />
    ) : (
        <Permission one={one} ask={one.ask} onDone={onDone} />
    );
}
function Refusal() {
    const refused = useRefused();
    return refused ? <p className="p-refused">{refused}, so answers cannot be sent.</p> : null;
}
function Permission({
    one,
    ask,
    onDone,
}: {
    one: Session;
    ask: Exclude<Ask, { kind: "question" }>;
    onDone?: (() => void) | undefined;
}) {
    const refused = useRefused();
    const settle = (allow: boolean) => {
        const tool = ask.kind === "permission" ? ask.tool : "the plan";
        answer(
            one.id,
            allow ? `Allowed: ${tool}` : `Denied: ${tool}`,
            allow
                ? "All 14 tests pass, the new one among them. The loop is gone."
                : "Understood, I leave the tests to you. The change itself is ready to look at.",
        );
        onDone?.();
    };
    return (
        <section className="p-ask">
            <h3>Allow {ask.kind === "permission" ? ask.tool : "this plan"}?</h3>
            {ask.kind === "permission" && <p>{ask.why}</p>}
            <pre>{ask.what}</pre>
            <Refusal />
            <div className="p-two">
                <button
                    type="button"
                    className="p-btn"
                    disabled={refused !== null}
                    onClick={() => settle(false)}
                >
                    Deny
                </button>
                <button
                    type="button"
                    className="p-btn p-yes"
                    disabled={refused !== null}
                    onClick={() => settle(true)}
                >
                    Allow
                </button>
            </div>
        </section>
    );
}
function Questions({
    one,
    questions,
    onDone,
}: {
    one: Session;
    questions: Question[];
    onDone?: (() => void) | undefined;
}) {
    const refused = useRefused();
    const [at, setAt] = useState(0);
    const [picked, setPicked] = useState<string[][]>(questions.map(() => []));
    const [own, setOwn] = useState("");
    const question = questions[at] as Question;
    const mine = picked[at] ?? [];
    const last = at === questions.length - 1;
    const put = (next: string[]) => setPicked(picked.map((was, i) => (i === at ? next : was)));
    const choose = (label: string) => {
        if (question.multi) {
            put(mine.includes(label) ? mine.filter((was) => was !== label) : [...mine, label]);
        } else {
            put([label]);
            if (!last) setTimeout(() => setAt(at + 1), 180);
        }
    };
    const next = () => {
        const all = own.trim() ? [...mine, own.trim()] : mine;
        put(all);
        setOwn("");
        if (!last) return setAt(at + 1);
        const said = picked.map(
            (p, i) => `${questions[i]?.short}: ${(i === at ? all : p).join(", ") || "skipped"}`,
        );
        answer(one.id, said.join(" · "), "Thank you, that settles it. I am writing the plan.");
        onDone?.();
    };
    return (
        <section className="p-ask">
            {questions.length > 1 && (
                <div className="p-steps">
                    {questions.map((q, i) => (
                        <button
                            key={q.short}
                            type="button"
                            aria-current={i === at}
                            onClick={() => setAt(i)}
                        >
                            {picked[i]?.length ? "✓" : i + 1} {q.short}
                        </button>
                    ))}
                </div>
            )}
            <h3>{question.ask}</h3>
            <div className="p-options">
                {question.options.map((option) => (
                    <button
                        key={option.label}
                        type="button"
                        aria-pressed={mine.includes(option.label)}
                        data-multi={question.multi}
                        onClick={() => choose(option.label)}
                    >
                        <i />
                        <span>
                            {option.label}
                            <small>{option.note}</small>
                        </span>
                    </button>
                ))}
                <input
                    value={own}
                    onChange={(event) => setOwn(event.target.value)}
                    placeholder="Something else…"
                />
            </div>
            <Refusal />
            <div className="p-two">
                <button
                    type="button"
                    className="p-btn"
                    disabled={last && refused !== null}
                    onClick={next}
                >
                    Skip
                </button>
                <button
                    type="button"
                    className="p-btn p-yes"
                    disabled={(last && refused !== null) || !(mine.length || own.trim())}
                    onClick={next}
                >
                    {last ? "Send answers" : "Next"}
                </button>
            </div>
        </section>
    );
}

export function Composer({ one }: { one: Session }) {
    const { edit, go } = useP();
    const refused = useRefused();
    const busy = one.status === "working" || one.status === "waiting";
    const box = useRef<HTMLTextAreaElement>(null);
    const empty = !(one.draft.trim() || one.images);
    // biome-ignore lint/correctness/useExhaustiveDependencies: grows with the draft
    useEffect(() => {
        if (box.current) {
            box.current.style.height = "0";
            box.current.style.height = `${Math.min(box.current.scrollHeight, 160)}px`;
        }
    }, [one.draft]);
    return (
        <div className="p-composer">
            {refused && !one.ask && <p className="p-refused">{refused}. Your draft is kept.</p>}
            {one.images > 0 && (
                <div className="p-attached">
                    {Array.from({ length: one.images }, (_, i) => (
                        // biome-ignore lint/suspicious/noArrayIndexKey: alike
                        <button
                            key={i}
                            type="button"
                            aria-label="Remove image"
                            onClick={() => edit(one.id, (now) => ({ images: now.images - 1 }))}
                        >
                            <Icon name="image" />
                            <b>×</b>
                        </button>
                    ))}
                    <small>made smaller, 1.1 MB of 6</small>
                </div>
            )}
            <div className="p-box">
                <IconBtn
                    icon="plus"
                    label="Add"
                    onClick={() => go({ sheet: "attach", about: one.id })}
                />
                <textarea
                    ref={box}
                    rows={1}
                    value={one.draft}
                    placeholder={busy ? "Queue a message" : "Message"}
                    onChange={(event) => edit(one.id, () => ({ draft: event.target.value }))}
                />
                {one.status === "working" && empty ? (
                    <IconBtn
                        icon="stop"
                        label="Stop the turn"
                        disabled={refused !== null}
                        onClick={() => edit(one.id, () => ({ status: "idle" }))}
                    />
                ) : (
                    <button
                        type="button"
                        className="p-send"
                        aria-label="Send"
                        disabled={empty || refused !== null}
                        onClick={() => send(one, one.draft.trim() || "See the images")}
                    >
                        <Icon name="send" />
                    </button>
                )}
            </div>
        </div>
    );
}

export function FileList({ one }: { one: Session }) {
    const host = useHost();
    const { go, comments } = useP();
    const [turn, setTurn] = useState(false);
    const files = host.tasks.find((task) => task.id === one.task)?.files ?? [];
    const shown = files.filter((file) => !turn || file.turn);
    if (files.length === 0) return <p className="p-none">Nothing changed yet.</p>;
    return (
        <div className="p-files">
            <div className="p-seg">
                <button type="button" aria-pressed={!turn} onClick={() => setTurn(false)}>
                    Whole task
                </button>
                <button type="button" aria-pressed={turn} onClick={() => setTurn(true)}>
                    Last turn
                </button>
            </div>
            {shown.map((file) => {
                const said = comments.filter(
                    (c) => c.session === one.id && c.path === file.path,
                ).length;
                return (
                    <button
                        key={file.path}
                        type="button"
                        className="p-file"
                        onClick={() => go({ file: file.path })}
                    >
                        <span>
                            {file.path.split("/").at(-1)}
                            <small>{file.path.split("/").slice(0, -1).join("/")}</small>
                        </span>
                        {said > 0 && <b className="p-badge p-still">{said}</b>}
                        <em>+{file.added}</em>
                        <s>−{file.removed}</s>
                        <Icon name="right" />
                    </button>
                );
            })}
            <p className="p-none">Commit, push and pull requests are on the host.</p>
        </div>
    );
}
export function DiffPage({ one, file }: { one: Session; file: ChangedFile }) {
    const { comments, set } = useP();
    const [line, setLine] = useState<number | null>(null);
    const [said, setSaid] = useState("");
    const mine = comments.filter((c) => c.session === one.id && c.path === file.path);
    const save = (code: string) => {
        const rest = comments.filter(
            (c) => !(c.session === one.id && c.path === file.path && c.line === line),
        );
        set({
            comments: said.trim()
                ? [
                      ...rest,
                      {
                          session: one.id,
                          path: file.path,
                          line: line ?? 0,
                          code,
                          said: said.trim(),
                      },
                  ]
                : rest,
        });
        setLine(null);
    };
    return (
        <div className="p-diff">
            <p className="p-hint">Tap a line to comment on it.</p>
            {file.diff.split("\n").map((text, at) => {
                const own = mine.find((c) => c.line === at);
                const kind = text.startsWith("@@")
                    ? "hunk"
                    : text.startsWith("+")
                      ? "added"
                      : text.startsWith("-")
                        ? "removed"
                        : "same";
                return (
                    // biome-ignore lint/suspicious/noArrayIndexKey: lines never move
                    <div key={at}>
                        <button
                            type="button"
                            className="p-line"
                            data-kind={kind}
                            data-on={line === at}
                            disabled={kind === "hunk"}
                            onClick={() => {
                                setLine(line === at ? null : at);
                                setSaid(own?.said ?? "");
                            }}
                        >
                            {text || " "}
                        </button>
                        {own && line !== at && <div className="p-comment">{own.said}</div>}
                        {line === at && (
                            <div className="p-comment">
                                <textarea
                                    ref={(box) => box?.focus()}
                                    rows={2}
                                    value={said}
                                    placeholder="Comment for the agent"
                                    onChange={(event) => setSaid(event.target.value)}
                                />
                                <button
                                    type="button"
                                    className="p-btn p-small"
                                    onClick={() => save(text)}
                                >
                                    {said.trim() || !own ? "Keep comment" : "Remove"}
                                </button>
                            </div>
                        )}
                    </div>
                );
            })}
        </div>
    );
}
/** The comments gathered on any file, sent as one ordinary message. */
export function ReviewBar({ one, onSent }: { one: Session; onSent(): void }) {
    const { comments, set, say } = useP();
    const refused = useRefused();
    const mine = comments.filter((c) => c.session === one.id);
    if (mine.length === 0) return null;
    return (
        <div className="p-review">
            <span>{mine.length === 1 ? "1 comment" : `${mine.length} comments`}</span>
            <button
                type="button"
                className="p-btn p-yes p-small"
                disabled={refused !== null}
                onClick={() => {
                    send(one, mine.map((c) => `${c.path}: ${c.said}`).join("\n"));
                    set({ comments: comments.filter((c) => c.session !== one.id) });
                    say(one.status === "idle" ? "Sent to the agent" : "Queued for the agent");
                    onSent();
                }}
            >
                Send to the agent
            </button>
        </div>
    );
}

export function NewTask({ onStarted }: { onStarted(id: number): void }) {
    const host = useHost();
    const refused = useRefused();
    const projects = [...new Set(host.tasks.map((task) => task.project))].filter(
        (name) => name !== "Chats",
    );
    const [project, setProject] = useState(projects[0] ?? "");
    const [agent, setAgent] = useState("Claude Code");
    const [text, setText] = useState("");
    return (
        <div className="p-new">
            <h2>What should the swarm work on?</h2>
            <textarea
                rows={5}
                value={text}
                placeholder="Ask anything"
                onChange={(event) => setText(event.target.value)}
            />
            <h4>Where</h4>
            <div className="p-chips">
                {[...projects, "No repository"].map((name) => (
                    <button
                        key={name}
                        type="button"
                        aria-pressed={project === name}
                        onClick={() => setProject(name)}
                    >
                        {name}
                    </button>
                ))}
            </div>
            <h4>Agent</h4>
            <div className="p-chips">
                {["Claude Code", "Codex", "Cursor"].map((name) => (
                    <button
                        key={name}
                        type="button"
                        aria-pressed={agent === name}
                        onClick={() => setAgent(name)}
                    >
                        {name}
                    </button>
                ))}
            </div>
            <details className="p-tools">
                <summary>
                    Model, permissions, caste, base branch <Icon name="right" />
                </summary>
                <p>As the host's defaults say, each changed here if need be.</p>
            </details>
            {refused && <p className="p-refused">{refused}. Your draft is kept.</p>}
            <button
                type="button"
                className="p-btn p-yes"
                disabled={!text.trim() || refused !== null}
                onClick={() =>
                    onStarted(
                        startTask(
                            project === "No repository" ? "Chats" : project,
                            text.trim(),
                            agent,
                        ),
                    )
                }
            >
                {project === "No repository" ? "Start chat" : "Start task"}
            </button>
        </div>
    );
}

export function SheetFrame({
    children,
    tall,
    side,
}: {
    children: ReactNode;
    tall?: boolean;
    side?: boolean;
}) {
    return (
        <div className="p-sheetwrap">
            <button type="button" className="p-scrim" aria-label="Close" onClick={back} />
            <div className="p-sheet" data-tall={tall} data-side={side} role="dialog">
                {!side && <i className="p-grip" />}
                {children}
            </div>
        </div>
    );
}
function Row(props: {
    icon: string;
    label: string;
    note?: string;
    onClick(): void;
    off?: boolean;
    warn?: boolean;
}) {
    return (
        <button
            type="button"
            className="p-row"
            data-warn={props.warn}
            disabled={props.off}
            onClick={props.onClick}
        >
            <Icon name={props.icon} />
            <span>
                {props.label}
                {props.note && <small>{props.note}</small>}
            </span>
        </button>
    );
}
/** The sheets all variants share: tidying, adding images, choosing the host. */
export function CommonSheets() {
    const { route, go, edit, say, set } = useP();
    const all = useP((state) => state.hosts);
    const host = useHost();
    const refused = useRefused();
    const one = host.sessions.find((session) => session.id === route.about);
    const [name, setName] = useState("");
    if (route.sheet === "hosts")
        return (
            <SheetFrame>
                <h3>Host</h3>
                {all.map((each) => (
                    <button
                        key={each.id}
                        type="button"
                        className="p-row p-host"
                        style={{ "--host": each.colour } as never}
                        aria-pressed={each.id === host.id}
                        onClick={() => {
                            set({ host: each.id, net: "ok" });
                            go({ sheet: null, session: null, tab: "waiting", file: null }, true);
                        }}
                    >
                        <i />
                        <span>
                            {each.name}
                            <small>
                                {each.id === host.id
                                    ? "Shown now"
                                    : "Switch to see what waits there"}
                            </small>
                        </span>
                        {each.id === host.id && <Icon name="check" />}
                    </button>
                ))}
                <Row
                    icon="plus"
                    label="Pair another host"
                    note="Scan the code Swarmed shows in Settings"
                    onClick={() => say("Opens the camera to scan")}
                />
            </SheetFrame>
        );
    if (!one) return null;
    const done = (toast: string, change: Partial<Session>) => {
        edit(one.id, () => change);
        go({ sheet: null }, true);
        say(toast);
    };
    if (route.sheet === "attach")
        return (
            <SheetFrame>
                <div className="p-big">
                    {[
                        ["image", "Gallery"],
                        ["camera", "Camera"],
                    ].map(([icon, label]) => (
                        <button
                            key={label}
                            type="button"
                            onClick={() =>
                                done(`From the ${label?.toLowerCase()}`, { images: one.images + 1 })
                            }
                        >
                            <Icon name={icon ?? ""} />
                            {label}
                        </button>
                    ))}
                </div>
                <p className="p-hint">You can also paste an image into the message.</p>
            </SheetFrame>
        );
    if (route.sheet === "snooze")
        return (
            <SheetFrame>
                <h3>Snooze until</h3>
                <p className="p-hint">
                    It comes back early when it needs you. Its agent is not stopped.
                </p>
                {[
                    ["In an hour", "15:20"],
                    ["This evening", "18:00"],
                    ["Tomorrow", "Fri 09:00"],
                    ["Next week", "Mon 09:00"],
                ].map(([label, at]) => (
                    <Row
                        key={label}
                        icon="moon"
                        label={label ?? ""}
                        note={at ?? ""}
                        onClick={() => done(`Snoozed until ${at}`, { snoozed: at ?? "" })}
                    />
                ))}
            </SheetFrame>
        );
    if (route.sheet === "rename")
        return (
            <SheetFrame>
                <h3>Rename</h3>
                <input
                    className="p-input"
                    defaultValue={one.title}
                    ref={(box) => box?.focus()}
                    onChange={(event) => setName(event.target.value)}
                />
                <button
                    type="button"
                    className="p-btn p-yes"
                    onClick={() => done("Renamed", { title: name || one.title })}
                >
                    Rename
                </button>
            </SheetFrame>
        );
    const running = one.status === "working" || !!one.agents || !!one.commands;
    if (route.sheet === "close" || route.sheet === "done") {
        const task = host.tasks.find((each) => each.id === one.task);
        const whole = route.sheet === "done";
        const finish = () => {
            if (!whole)
                return done("Closed. Reopen it under Tasks.", { closed: true, status: "idle" });
            set({
                hosts: all.map((h) => ({
                    ...h,
                    tasks: h.tasks.map((t) => (t.id === one.task ? { ...t, done: true } : t)),
                })),
            });
            go({ sheet: null, session: null }, true);
            say("Task done. Bring it back under Tasks.");
        };
        return (
            <SheetFrame>
                <h3>{whole ? `Mark ${task?.name} done?` : "Close this session?"}</h3>
                <p>
                    {running
                        ? "Something still runs here, and it will be stopped."
                        : "Nothing runs here. You can undo this."}
                </p>
                <div className="p-two">
                    <button type="button" className="p-btn" onClick={back}>
                        Cancel
                    </button>
                    <button type="button" className="p-btn p-yes" onClick={finish}>
                        {running ? "Stop and " : ""}
                        {whole ? "mark done" : "close"}
                    </button>
                </div>
            </SheetFrame>
        );
    }
    if (route.sheet !== "tidy") return null;
    return (
        <SheetFrame>
            <h3>{one.title}</h3>
            {refused && <p className="p-refused">{refused}, so nothing can be changed.</p>}
            <Row
                icon="pin"
                off={!!refused}
                label={one.pinned ? "Unpin" : "Pin"}
                onClick={() => done(one.pinned ? "Unpinned" : "Pinned", { pinned: !one.pinned })}
            />
            <Row
                icon="moon"
                off={!!refused}
                label={one.snoozed ? "Wake now" : "Snooze…"}
                onClick={() =>
                    one.snoozed ? done("Awake", { snoozed: "" }) : go({ sheet: "snooze" }, true)
                }
            />
            <Row
                icon="pen"
                off={!!refused}
                label="Rename…"
                onClick={() => go({ sheet: "rename" }, true)}
            />
            {one.closed ? (
                <Row
                    icon="tree"
                    off={!!refused}
                    label="Reopen session"
                    onClick={() => done("Reopened", { closed: false })}
                />
            ) : (
                <Row
                    icon="close"
                    off={!!refused}
                    label="Close session…"
                    onClick={() => go({ sheet: "close" }, true)}
                />
            )}
            <Row
                icon="check"
                off={!!refused}
                label="Mark task done…"
                note={host.tasks.find((t) => t.id === one.task)?.name ?? ""}
                onClick={() => go({ sheet: "done" }, true)}
            />
            <p className="p-hint">Deleting is on the host: it cannot be undone.</p>
        </SheetFrame>
    );
}

/** In place of the whole app: nothing was loaded, or nothing may be. */
export function Blocked() {
    const { net, set, say } = useP();
    const host = useHost();
    const texts: Record<string, [string, string, string]> = {
        cold: [
            `${host.name} is not answering`,
            "Last seen today at 14:02. It may be asleep or off, Swarmed may be closed, or remote access turned off. Conversations are not kept on the phone, so there is nothing to show until it answers.",
            "Try again",
        ],
        revoked: [
            "This phone was unpaired",
            `${host.name} no longer lets this phone in. Pair it again to go on: in Swarmed on the host, open Settings, Remote access.`,
            "Scan a code",
        ],
        version: [
            "The versions do not fit",
            `${host.name} runs Swarmed 0.6, and this app needs 0.7 or newer. Update Swarmed on the host.`,
            "Try again",
        ],
    };
    const [title, text, action] = texts[net] ?? ["", "", ""];
    return (
        <div className="p-blocked">
            <Mark one={{ status: net === "cold" ? "idle" : "errored" } as Session} />
            <h2>{title}</h2>
            <p>{text}</p>
            {net === "cold" && <p className="p-hint">Trying again by itself while this is open.</p>}
            <button
                type="button"
                className="p-btn p-yes"
                onClick={() =>
                    net === "revoked" ? say("Opens the camera to scan") : set({ net: "ok" })
                }
            >
                {action}
            </button>
        </div>
    );
}
export { waits };
