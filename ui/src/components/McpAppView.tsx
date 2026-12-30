import { type RefObject, useEffect, useRef, useState } from "react";
import { sendOrQueue } from "../actions";
import { api } from "../api";
import type { AppShown, ViewRule } from "../api/types";
import type { AskedAddress } from "../askedAddress";
import { type FrameSize, INITIAL_FRAME, loadedFrom, nextFrameSize } from "../htmlview";
import { appearanceOf } from "../look";
import {
    type AppRoom,
    type AppTheme,
    answer,
    consentKey,
    type Decision,
    decide,
    displayMode,
    FIRST_APP_HEIGHT,
    failure,
    hostCapabilities,
    hostContext,
    initializeResult,
    MAX_APP_HEIGHT,
    notification,
    type Placement,
    type Pointer,
    REFUSED,
    type RpcId,
    readMessage,
    roomContext,
    startNotifications,
    stillRunning,
    teardown,
} from "../mcpApps";
import { useOffered } from "../phoneApp";
import { useStore } from "../store";
import type { AppItem } from "../transcript";
import { useViewRule } from "../viewRule";
import { AfterPress, here } from "./AfterPress";
import { AskedBar, LinkAsked } from "./AskedBar";
import { useFullView } from "./fullView";
import { DidNotLoad, useTries, useViewFailed } from "./LoadAgain";
import { NeedsHost } from "./NeedsHost";
import { OnTheMac, onMacOnly } from "./OnTheMac";
import { FrameAwaited, FullScreen, ViewBox } from "./ViewBox";

/** How often an app waiting on a tool call is told it still runs, in milliseconds. */
const STILL_RUNNING_EVERY = 20_000;

/** The app's colours and type, from the window's palette where the app is drawn. */
function themeOf(element: HTMLElement): AppTheme {
    const style = getComputedStyle(element);
    const names = ["panel", "raised", "dusk", "text", "muted", "faint", "line", "sky", "clay"];
    const tokens: Record<string, string> = {};
    for (const name of [...names, "moss", "pollen"]) {
        tokens[name] = style.getPropertyValue(`--${name}`).trim();
    }
    return {
        tokens,
        fontFamily: style.fontFamily,
        monoFamily: style.getPropertyValue("--font-mono").trim() || "ui-monospace, monospace",
        fontSize: style.fontSize,
        dark: style.colorScheme !== "light",
    };
}

/** How this device is used, as its browser says. */
function pointerHere(): Pointer {
    return {
        touch: window.matchMedia("(any-pointer: coarse)").matches,
        hover: window.matchMedia("(any-hover: hover)").matches,
    };
}

/** Where the app is drawn, as it is told: in `element`, and on the phone screens in `room`. */
function placementOf(element: HTMLElement, item: AppItem, room: AppRoom | null): Placement {
    return {
        toolUseId: item.toolUseId,
        tool: item.tool,
        width: element.clientWidth,
        room,
        pointer: room === null ? null : pointerHere(),
        locale: navigator.language,
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
    };
}

/** What an error says, for an app to be told. */
function said(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
}

/** What an app asked that waits for the user's yes. */
type Asked =
    { kind: "link"; id: RpcId; to: AskedAddress } | { kind: "message"; id: RpcId; text: string };

/** Everything the bridge needs to act on one message of an app's. */
interface Bridge {
    item: AppItem;
    sessionId: number;
    holder: RefObject<HTMLDivElement | null>;
    post: (message: unknown) => void;
    /**
     * The app (again) asks to be set up, and says which display modes it supports: a frame that
     * loaded anew is told everything again. Returns its room on the phone screens.
     */
    starting: (modes: string[] | null) => AppRoom | null;
    ready: () => void;
    resize: (height: number) => void;
    ask: (asked: Asked) => boolean;
}

/** Calls a tool for the app through the agent, telling the app meanwhile that it still runs. */
function callTool(bridge: Bridge, decision: Extract<Decision, { kind: "call" }>) {
    const { id, name, progress } = decision;
    let count = 0;
    const telling =
        progress === null
            ? undefined
            : setInterval(() => {
                  count += 1;
                  bridge.post(stillRunning(progress, count));
              }, STILL_RUNNING_EVERY);
    api.sessionAppCall(bridge.sessionId, bridge.item.toolUseId, name, decision.arguments)
        .then(
            (result) => bridge.post(answer(id, result)),
            (error: unknown) => bridge.post(failure(id, REFUSED, said(error))),
        )
        .finally(() => clearInterval(telling));
}

/** Answers the app's handshake with the host's context. */
function initialize(bridge: Bridge, decision: Extract<Decision, { kind: "initialize" }>) {
    const { id, version, modes } = decision;
    const room = bridge.starting(modes);
    const element = bridge.holder.current;
    if (element === null) {
        return;
    }
    const capabilities = hostCapabilities(bridge.item.callable.length > 0);
    const placement = placementOf(element, bridge.item, room);
    bridge.post(answer(id, initializeResult(version, themeOf(element), placement, capabilities)));
}

/** Does what `decision` says about one message of the app's. */
function act(bridge: Bridge, decision: Decision) {
    const { post, item, sessionId } = bridge;
    switch (decision.kind) {
        case "initialize":
            return initialize(bridge, decision);
        case "initialized":
            return bridge.ready();
        case "size":
            return bridge.resize(decision.height);
        case "answer":
            return post(answer(decision.id, decision.result));
        case "refuse":
            return post(failure(decision.id, decision.code, decision.message));
        case "context": {
            const { text } = decision;
            const context =
                text === null ? null : { toolUseId: item.toolUseId, server: item.server, text };
            useStore.getState().keepAppContext(sessionId, item.toolUseId, context);
            return post(answer(decision.id, {}));
        }
        case "call":
            return callTool(bridge, decision);
        case "link":
        case "message":
            if (!bridge.ask(decision)) {
                post(
                    failure(
                        decision.id,
                        REFUSED,
                        "Another request of this app waits for the user.",
                    ),
                );
            }
            return;
        case "ignore":
            return;
    }
}

/** What the bridge keeps between messages of an app's. */
interface Kept {
    /** The app as the transcript has it now: drawn again with every event, so not a dependency. */
    item: RefObject<AppItem>;
    /** Whether the app said it is ready. */
    ready: RefObject<boolean>;
    /** What it asked that waits for the user. */
    waiting: RefObject<Asked | null>;
    /** Whether it fills the screen; `null` where no app can. */
    full: RefObject<boolean | null>;
    /** The display modes it says it supports; `null` if it names none. */
    modes: RefObject<string[] | null>;
    /** What it was last told of its room on the phone screens, as it was written. */
    told: RefObject<string>;
}

/** The room of the app in `frame` on the phone screens; `null` anywhere else. */
function roomOf(frame: HTMLIFrameElement | null, { full, modes }: Kept): AppRoom | null {
    if (frame === null || full.current === null) {
        return null;
    }
    const mode = displayMode(full.current, modes.current);
    return { mode, width: frame.clientWidth, height: frame.clientHeight };
}

/** Tells the app in `frame` its room, if it is ready to hear it and has another than it was told. */
function tellRoom(frame: HTMLIFrameElement | null, kept: Kept) {
    const room = roomOf(frame, kept);
    // Folded away it has none, which says nothing of the room it has once it is back.
    if (room === null || room.width === 0 || !kept.ready.current) {
        return;
    }
    const context = roomContext(room);
    const written = JSON.stringify(context);
    if (written !== kept.told.current) {
        kept.told.current = written;
        const changed = notification("ui/notifications/host-context-changed", context);
        frame?.contentWindow?.postMessage(changed, "*");
    }
}

/**
 * Tells an app on the phone screens its room each time that changes: as it fills the screen and as
 * that is over, as the phone is turned, and as the on-screen keyboard comes and goes.
 */
function useRoomTold(frame: RefObject<HTMLIFrameElement | null>, kept: Kept, full: boolean | null) {
    // biome-ignore lint/correctness/useExhaustiveDependencies: what is kept is the same for the app's life
    useEffect(() => {
        const element = frame.current;
        if (full === null || element === null) {
            return;
        }
        // Tells the size there is as it begins too, and so what `full` made of it.
        const observer = new ResizeObserver(() => tellRoom(element, kept));
        observer.observe(element);
        return () => observer.disconnect();
    }, [frame, full]);
}

/** The bridge for the app in `frame`, which answers it and keeps what it needs in `kept`. */
function bridgeTo(
    frame: HTMLIFrameElement | null,
    kept: Kept,
    shown: { holder: RefObject<HTMLDivElement | null>; sessionId: number },
    set: { size: (change: (now: FrameSize) => FrameSize) => void; asked: (one: Asked) => void },
): Bridge {
    const post = (message: unknown) => frame?.contentWindow?.postMessage(message, "*");
    const item = kept.item.current;
    return {
        item,
        sessionId: shown.sessionId,
        holder: shown.holder,
        post,
        starting: (modes) => {
            kept.ready.current = false;
            kept.modes.current = modes;
            const room = roomOf(frame, kept);
            kept.told.current = room === null ? "" : JSON.stringify(roomContext(room));
            return room;
        },
        ready: () => {
            if (!kept.ready.current) {
                kept.ready.current = true;
                startNotifications(item.input, item.result).forEach(post);
                // It may have changed since the handshake.
                tellRoom(frame, kept);
            }
        },
        resize: (height) =>
            set.size((now) => nextFrameSize(now, height, MAX_APP_HEIGHT, performance.now())),
        ask: (one) => {
            if (kept.waiting.current !== null) {
                return false;
            }
            kept.waiting.current = one;
            set.asked(one);
            return true;
        },
    };
}

/** Tells an app that is ready a new theme or text size. */
function useThemeTold(
    frame: RefObject<HTMLIFrameElement | null>,
    holder: RefObject<HTMLDivElement | null>,
    kept: Kept,
) {
    const look = useStore(appearanceOf);
    // biome-ignore lint/correctness/useExhaustiveDependencies: told again when the theme or text size changes
    useEffect(() => {
        const element = holder.current;
        if (!kept.ready.current || element === null) {
            return;
        }
        const placement = placementOf(element, kept.item.current, roomOf(frame.current, kept));
        const context = hostContext(themeOf(element), placement);
        const changed = notification("ui/notifications/host-context-changed", context);
        frame.current?.contentWindow?.postMessage(changed, "*");
    }, [look?.theme, look?.text_scale, look?.palette]);
}

/**
 * Listens to the app in `frame`, the only one whose messages are taken, and answers it. Once
 * it says it is ready it is told what its call was given and what came of it, and later any
 * change of the window's theme, and on the phone screens of its room; before it goes, that it is
 * going. `full` says whether it fills the screen, `null` where no app can.
 */
function useAppBridge(
    frame: RefObject<HTMLIFrameElement | null>,
    holder: RefObject<HTMLDivElement | null>,
    item: AppItem,
    { sessionId, full }: { sessionId: number; full: boolean | null },
) {
    const [size, setSize] = useState<FrameSize>({ ...INITIAL_FRAME, height: FIRST_APP_HEIGHT });
    const [asked, setAsked] = useState<Asked | null>(null);
    const latest = useRef(item);
    latest.current = item;
    const fills = useRef(full);
    fills.current = full;
    const kept: Kept = {
        item: latest,
        ready: useRef(false),
        waiting: useRef<Asked | null>(null),
        full: fills,
        modes: useRef<string[] | null>(null),
        told: useRef(""),
    };
    const { ready } = kept;
    const { toolUseId } = item;

    // biome-ignore lint/correctness/useExhaustiveDependencies: one listener for the app's life, whatever the transcript draws again
    useEffect(() => {
        const target = frame.current?.contentWindow ?? null;
        const set = { size: setSize, asked: setAsked };
        const bridge = bridgeTo(frame.current, kept, { holder, sessionId }, set);
        const onMessage = (event: MessageEvent) => {
            // Only this app's own frame is heard: no other app, view or page can speak for it.
            if (target === null || event.source !== target) {
                return;
            }
            const incoming = readMessage(event.data);
            if (incoming !== null) {
                const mode = displayMode(kept.full.current === true, kept.modes.current);
                act(bridge, decide(incoming, { callable: latest.current.callable, mode }));
            }
        };
        window.addEventListener("message", onMessage);
        return () => {
            window.removeEventListener("message", onMessage);
            if (ready.current) {
                target?.postMessage(teardown("swarmed-teardown"), "*");
            }
        };
    }, [frame, holder, sessionId, toolUseId]);
    useThemeTold(frame, holder, kept);
    useRoomTold(frame, kept, full);

    const settle = (yes: boolean) => {
        const one = kept.waiting.current;
        kept.waiting.current = null;
        setAsked(null);
        if (one !== null) {
            answerAsked(one, yes, sessionId, (message) =>
                frame.current?.contentWindow?.postMessage(message, "*"),
            );
        }
    };
    return { size, asked, settle };
}

/** Does what the user said to what an app asked, and tells the app. */
function answerAsked(asked: Asked, yes: boolean, sessionId: number, post: (m: unknown) => void) {
    if (!yes) {
        const what = asked.kind === "link" ? "open the link" : "send the message";
        post(failure(asked.id, REFUSED, `The user chose not to ${what}.`));
        return;
    }
    const { report } = useStore.getState();
    if (asked.kind === "link") {
        api.openLink(asked.to.whole).then(
            () => post(answer(asked.id, {})),
            (error: unknown) => {
                report(error);
                post(failure(asked.id, REFUSED, said(error)));
            },
        );
        return;
    }
    // Sent as shown, and alone: what apps left for the agent goes with the user's own next
    // message, where its chips are in view.
    sendOrQueue(sessionId, asked.text).then(
        () => post(answer(asked.id, {})),
        (error: unknown) => {
            report(error);
            post(failure(asked.id, REFUSED, said(error)));
        },
    );
}

/** The frame an app runs in, with what it asks the user under its head. */
function AppFrame(props: {
    item: AppItem;
    sessionId: number;
    address: string;
    hidden: boolean;
    holder: RefObject<HTMLDivElement | null>;
    /** Whether it fills the screen; `null` where no app can. */
    full: boolean | null;
}) {
    const { item, sessionId, address, hidden, holder, full } = props;
    const frame = useRef<HTMLIFrameElement>(null);
    const { size, asked, settle } = useAppBridge(frame, holder, item, { sessionId, full });
    return (
        <>
            {!hidden && asked !== null && (
                <AskedNote asked={asked} moved={`${full} ${asked.id}`} settle={settle} />
            )}
            <iframe
                ref={frame}
                className="html-view-frame"
                title={`App from ${item.server}`}
                // Scripts only: no origin of its own to keep anything in, no forms, no pop-ups,
                // and no way to send the window anywhere. The user's choice.
                sandbox="allow-scripts"
                referrerPolicy="no-referrer"
                src={address}
                hidden={hidden}
                // On the phone screens the stylesheet says it.
                style={full === null ? { height: size.height } : undefined}
            />
        </>
    );
}

/** What an app asks the user: whether to open an address, or to send what it says to the agent. */
function AskedNote(props: { asked: Asked; moved: string; settle: (yes: boolean) => void }) {
    const { asked, moved, settle } = props;
    if (asked.kind === "link") {
        return <LinkAsked by="app" to={asked.to} moved={moved} onAnswer={settle} />;
    }
    // Opening an address is this browser's own to do; sending needs the Mac.
    const send = (
        <NeedsHost>
            <button type="button" className="changes-refresh" onClick={() => settle(true)}>
                Send
            </button>
        </NeedsHost>
    );
    return (
        <AskedBar moved={moved} yes={send} onDismiss={() => settle(false)}>
            <span>This app asks to send this to the agent:</span>
            <blockquote>{asked.text}</blockquote>
        </AskedBar>
    );
}

/** What the user is told about an app before or beside it: what was not kept, left out or given. */
function AppNotes({ item, shown }: { item: AppItem; shown: AppShown | null }) {
    const refused = shown?.refused ?? [];
    return (
        <>
            {item.note !== null && <p className="html-view-note">{item.note}</p>}
            {refused.length > 0 && (
                <p className="html-view-note">
                    Left out of what its server declared: {refused.join(", ")}.
                </p>
            )}
            {item.permissions.length > 0 && (
                <p className="html-view-note">
                    It asked for {item.permissions.join(", ")}, which apps are not given here.
                </p>
            )}
        </>
    );
}

/** What Consent says of an app that this page keeps to the addresses it names. */
function keptToThem(): string {
    return `Showing it lets it reach these addresses, and nothing else. Your yes holds for this server's apps that reach the same addresses, ${here().until}.`;
}

/** What it says where this page cannot. */
function notKeptToThem(): string {
    const { cannot, until } = here();
    return `${cannot} keep an app to the addresses it names: one that wants to can send out what is in it to others too. Your yes holds for this server's apps that name the same addresses, ${until}.`;
}

/** How far a yes to an app that names no address goes. */
function holdsFor(): string {
    return `Your yes holds for this server's apps that name no address they load from or connect to, ${here().until}.`;
}

/**
 * Asks before an app is loaded that reaches the network, and names where it reaches; and before any
 * app where this page cannot keep one off it (`held`), in the room the app starts with, `height`
 * pixels high.
 */
function Consent(props: {
    server: string;
    reaches: string[];
    held: boolean;
    height: number | null;
}) {
    const { server, reaches, held, height } = props;
    const allowApps = useStore((state) => state.allowApps);
    const show = () => allowApps(consentKey(server, reaches));
    if (reaches.length === 0) {
        return (
            <AfterPress what="an app" height={height} onShow={show}>
                <p className="mcp-app-consent-note">{holdsFor()}</p>
            </AfterPress>
        );
    }
    // The room the app starts with, so that nothing moves as it is shown.
    const room = held
        ? undefined
        : { "data-room": true, style: { minHeight: height ?? undefined } };
    return (
        <div className="mcp-app-consent" {...room}>
            <p>
                This app from the <strong>{server}</strong> server loads files from or connects to:
            </p>
            <ul>
                {reaches.map((origin) => (
                    <li key={origin}>
                        <code>{origin}</code>
                    </li>
                ))}
            </ul>
            <p className="mcp-app-consent-note">{held ? keptToThem() : notKeptToThem()}</p>
            <button type="button" className="changes-refresh" onClick={show}>
                Show
            </button>
        </div>
    );
}

/**
 * The app an MCP server attached to a tool call, drawn under the call. Its HTML is a third
 * party's: it is served from an address of its own, sandboxed, under a policy built from what
 * its server declared, and speaks to Swarmed only through the messages `mcpApps.ts` decides on.
 * One that reaches the network loads only once the user says so, and so does every one where this
 * page cannot keep an app off it (`viewRule.ts`). In a window elsewhere it loads from the Mac's port
 * for agents' documents, an origin of its own there too (`http.ts`); one whose Mac does not serve
 * apps only says it shows on the Mac, and so does one inside a phone app from before those showed
 * any. On the phone screens it stands at one height, in which it scrolls by itself, and can fill the
 * screen (`fullView.ts`).
 */
export function McpAppView({ item, sessionId }: { item: AppItem; sessionId: number }) {
    const offered = useOffered("views");
    const rule = useViewRule();
    if (onMacOnly("app_put") || (offered && rule === "not_shown")) {
        return <AppOnTheMac item={item} said="This app shows in Swarmed on the Mac." />;
    }
    if (!offered) {
        return (
            <AppOnTheMac
                item={item}
                said="This app needs a newer version of the phone app. Until then it shows in Swarmed on the Mac."
            />
        );
    }
    return <AppHere item={item} sessionId={sessionId} rule={rule} />;
}

/** An MCP app in a window elsewhere that cannot show it: its head, and where it shows (`said`). */
function AppOnTheMac({ item, said }: { item: AppItem; said: string }) {
    return (
        <div className="html-view mcp-app">
            <div className="html-view-head">
                <span className="html-view-name">App from the {item.server} server</span>
            </div>
            <OnTheMac said={said} className="view-on-the-mac" />
        </div>
    );
}

/**
 * What the host made of an app's document, with the address a frame loads it from; `null` before it
 * has, and once that did not come into the frame (`LoadAgain.tsx`).
 */
function useHandedOver({ document, toolUseId, csp }: AppItem, sessionId: number) {
    const [shown, setShown] = useState<(AppShown & { address: string }) | null>(null);
    const { at, failed, begun, fail, again } = useTries();
    // The transcript draws its items again with every event: what the server declared is the
    // same app only by what it says.
    const declared = JSON.stringify(csp);
    const gone = () => {
        setShown(null);
        fail();
    };

    // biome-ignore lint/correctness/useExhaustiveDependencies: handed over again with each try
    useEffect(() => {
        if (document === null) {
            return;
        }
        let current = true;
        begun();
        api.appUrl(sessionId, toolUseId, document, JSON.parse(declared))
            .then((made) => {
                if (current) {
                    // Again, as an older one may have failed meanwhile.
                    begun();
                    setShown(made);
                }
            })
            .catch((problem: unknown) => {
                if (current) {
                    gone();
                }
                useStore.getState().report(problem);
            });
        return () => {
            current = false;
        };
    }, [sessionId, toolUseId, document, declared, at]);
    useViewFailed((view) => {
        if (shown !== null && loadedFrom(shown.address, view)) {
            gone();
        }
    });
    return { shown, failed, again, tried: at > 0 };
}

/** An MCP app drawn in its frame: in the Mac's own window, or one elsewhere served apps. */
function AppHere(props: { item: AppItem; sessionId: number; rule: ViewRule | null }) {
    const { item, sessionId, rule } = props;
    const view = useFullView();
    const holder = useRef<HTMLDivElement>(null);
    const [folded, setFolded] = useState(false);
    const { shown, failed, again, tried } = useHandedOver(item, sessionId);
    const { document, server } = item;

    const held = rule === "held";
    const allowed = useStore(
        (state) =>
            shown !== null &&
            rule !== null &&
            ((held && shown.reaches.length === 0) ||
                state.appsAllowed.includes(consentKey(server, shown.reaches))),
    );
    const height = view === null ? FIRST_APP_HEIGHT : null;
    // In the full window its room is kept only once it was said there that it did not load.
    const awaited = !failed && (shown === null ? view !== null || tried : rule === null);

    const name = `App from the ${server} server, sandboxed`;
    const fill = () => {
        setFolded(false);
        view?.open();
    };

    return (
        <ViewBox className="html-view mcp-app" holder={holder} view={view} name={name}>
            <div className="html-view-head">
                <button
                    type="button"
                    className="html-view-fold"
                    aria-expanded={!folded}
                    onClick={() => setFolded(!folded)}
                >
                    <svg className="fold-chevron" viewBox="0 0 10 10" aria-hidden="true">
                        <path d="M3.5 1.5 7 5 3.5 8.5" />
                    </svg>
                    {name}
                </button>
                {view && allowed && <FullScreen onPress={fill} />}
            </div>
            {!folded && <AppNotes item={item} shown={shown} />}
            {!folded && shown !== null && rule !== null && !allowed && (
                <Consent server={server} reaches={shown.reaches} held={held} height={height} />
            )}
            {!folded && failed && <DidNotLoad what="app" height={height} onAgain={again} />}
            {!folded && document !== null && awaited && <FrameAwaited height={height} />}
            {/* Kept while folded, so an app the user has worked in is as they left it. */}
            {shown !== null && allowed && (
                <AppFrame
                    item={item}
                    sessionId={sessionId}
                    address={shown.address}
                    hidden={folded}
                    holder={holder}
                    full={view?.full ?? null}
                />
            )}
        </ViewBox>
    );
}
