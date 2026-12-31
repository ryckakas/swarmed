import { type ReactNode, type RefObject, useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { ViewRule } from "../api/types";
import type { AskedAddress } from "../askedAddress";
import {
    afterLoad,
    type BuiltView,
    type DataMessage,
    dataGoesToShown,
    type FrameSize,
    holdsBack,
    INITIAL_FRAME,
    linksOut,
    loadedFrom,
    type MeasureMessage,
    needsNetwork,
    nextFrameSize,
    requestedHeight,
    requestedLink,
    type ScrollsMessage,
    type ViewTheme,
    viewDocument,
    viewHeading,
    withBuilt,
    withoutFailed,
} from "../htmlview";
import { appearanceOf } from "../look";
import { useOffered } from "../phoneApp";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { useViewRule, viewKey } from "../viewRule";
import { AfterPress, useMayShow } from "./AfterPress";
import { LinkAsked } from "./AskedBar";
import { type FullView, useFullView, VIEW_HEIGHT } from "./fullView";
import { DidNotLoad, NewerDidNotLoad, useTries, useViewFailed } from "./LoadAgain";
import { macOnly, OnTheMac, onMacOnly } from "./OnTheMac";
import { Spawning } from "./Spawning";
import { FrameAwaited, FullScreen, ViewBox } from "./ViewBox";

/**
 * A view is as tall as its content, so it never scrolls inside the conversation. This only
 * stops one that keeps asking for more, such as content sized to the frame plus a margin. On the
 * phone screens its height only says whether it is cut (`fullView.ts`).
 */
const MAX_HEIGHT = 12_000;

/** The app's current colours and type, for a view to start from. */
function currentTheme(element: HTMLElement): ViewTheme {
    const style = getComputedStyle(element);
    const token = (name: string) => style.getPropertyValue(name).trim();
    return {
        text: token("--text"),
        muted: token("--muted"),
        background: token("--panel"),
        line: token("--line"),
        accent: token("--sky"),
        fontFamily: style.fontFamily,
        fontSize: style.fontSize,
        dark: style.colorScheme !== "light",
    };
}

/** What a view has told its host: how tall it is, and the link it asks to have opened. */
interface Heard {
    size: FrameSize;
    /** The address the view asks for, until the user has opened or dismissed it. */
    asked: AskedAddress | null;
    /** Answers what it asks for: opens it, if that is what the user said. */
    settle: (open: boolean) => void;
    /** Starts sizing anew, from the height the frame has, for a new document in it. */
    resize: () => void;
}

/** Hears what a view tells its host. */
function useViewMessages(frame: RefObject<HTMLIFrameElement | null>): Heard {
    const [size, setSize] = useState(INITIAL_FRAME);
    const [asked, setAsked] = useState<AskedAddress | null>(null);
    useEffect(() => {
        const onMessage = (event: MessageEvent) => {
            // Only this view's own frame may size it, or ask for one of its links to be opened.
            if (event.source !== frame.current?.contentWindow) {
                return;
            }
            const wanted = requestedHeight(event.data);
            if (wanted !== null) {
                const now = performance.now();
                setSize((current) => nextFrameSize(current, wanted, MAX_HEIGHT, now));
            }
            // A view's own script can send this without a press, with anything in the address:
            // the link is only shown, and opened when the user says so outside the view. The one
            // shown stays until then, or the view could change it under the press that opens it.
            const link = requestedLink(event.data);
            setAsked((shown) => shown ?? link);
        };
        window.addEventListener("message", onMessage);
        return () => window.removeEventListener("message", onMessage);
    }, [frame]);
    return {
        size,
        asked,
        settle: (open) => {
            if (open && asked !== null) {
                api.openLink(asked.whole).catch(useStore.getState().report);
            }
            setAsked(null);
        },
        resize: () => setSize((current) => ({ ...INITIAL_FRAME, height: current.height })),
    };
}

/**
 * The documents a view's frames load: the one shown first, then a newer one, if any, loading
 * out of sight until it can take its place, so that the view never goes blank between the two
 * (`withBuilt`, `afterLoad`). Built again when the HTML, the theme or the text size changes, and
 * not at all before it `may` be shown. Where the newest did not come (`failed`), what was shown
 * stays, and the next try builds it again (`LoadAgain.tsx`).
 */
function useBuilt(holder: RefObject<HTMLDivElement | null>, html: string, may: boolean) {
    const look = useStore(appearanceOf);
    const [frames, setFrames] = useState<BuiltView[]>([]);
    const { at, failed, begun, fail, again } = useTries();
    // biome-ignore lint/correctness/useExhaustiveDependencies: built again when the theme or text size changes, and with each try
    useEffect(() => {
        const element = holder.current;
        if (!(element && may)) {
            return;
        }
        let current = true;
        begun();
        const add = (address: string) => {
            // Again, as an older one may have failed meanwhile.
            begun();
            setFrames((built) => withBuilt(built, { html, address, loaded: false }));
        };
        api.viewUrl(viewDocument(html, currentTheme(element)))
            .then((address) => current && add(address))
            .catch((problem: unknown) => {
                if (current) {
                    fail();
                }
                useStore.getState().report(problem);
            });
        return () => {
            current = false;
        };
    }, [html, may, look?.theme, look?.text_scale, at]);
    useViewFailed((view) => {
        const newest = frames.at(-1);
        if (newest !== undefined && loadedFrom(newest.address, view)) {
            fail();
        }
        setFrames((built) => withoutFailed(built, view));
    });
    const loaded = (address: string) => setFrames((built) => afterLoad(built, address));
    return { frames, loaded, failed, again };
}

/** Hands a view the data the agent last sent it, if it was sent any. */
function postData(frame: HTMLIFrameElement | null, data: unknown, dataKey: number | null) {
    if (dataKey !== null) {
        const message: DataMessage = { swarmedViewData: data };
        frame?.contentWindow?.postMessage(message, "*");
    }
}

/** Tells a view whether it scrolls inside its frame, where it needs to be told (`Told`). */
function postScrolls(frame: HTMLIFrameElement | null, scrolls: boolean | null) {
    if (scrolls !== null) {
        const message: ScrollsMessage = { swarmedViewScrolls: scrolls };
        frame?.contentWindow?.postMessage(message, "*");
    }
}

/** What the host tells the view shown, and when. */
interface Told {
    shown: BuiltView | undefined;
    html: string;
    data: unknown;
    dataKey: number | null;
    /**
     * Whether it scrolls inside its frame. `null` where it needs no word: a view starts as one that
     * does not.
     */
    scrolls: boolean | null;
}

/**
 * Tells the view shown what it needs as that changes: whether to scroll inside its frame, the data
 * as it is sent, and its height again when it took another's place.
 */
function useTellView(frame: RefObject<HTMLIFrameElement | null>, told: Told) {
    const { shown, html, data, dataKey, scrolls } = told;
    const address = shown?.address;
    // Said again to a newer document that takes the place of the one shown.
    useEffect(() => {
        if (address !== undefined) {
            postScrolls(frame.current, scrolls);
        }
    }, [frame, scrolls, address]);

    // Each update of the data is handed to the view shown as it comes, without loading it again
    // (`dataGoesToShown`); a frame is handed it as it loads. Once each: a conversation read again
    // holds the same data as another object, which the view has already.
    // biome-ignore lint/correctness/useExhaustiveDependencies: posted when the data changes; a frame is handed it as it loads
    useEffect(() => {
        if (dataGoesToShown(shown, html)) {
            postData(frame.current, data, dataKey);
        }
    }, [dataKey]);

    // A document that loaded out of sight said its height while nobody listened: it is asked
    // again once it is the one shown. A first one has not loaded yet, and says it when it has.
    useEffect(() => {
        if (address !== undefined) {
            const message: MeasureMessage = { swarmedViewMeasure: true };
            frame.current?.contentWindow?.postMessage(message, "*");
        }
    }, [frame, address]);
}

/**
 * Opens a copy of a view in the user's browser. It has no host there to send it data, so it is
 * built with the data last sent written in.
 */
function openInBrowser(
    holder: HTMLElement | null,
    html: string,
    data: unknown,
    dataKey: number | null,
) {
    if (holder) {
        const sent = dataKey === null ? undefined : { sent: data };
        api.viewOpen(viewDocument(html, currentTheme(holder), sent)).catch(
            useStore.getState().report,
        );
    }
}

/** What a view is drawn from besides its HTML: its heading, and the data the agent sent it. */
interface ViewProps {
    html: string;
    /** What its head says, in place of the default words. */
    label?: string;
    /** The heading the agent gave it, which its head says unless `label` is given. */
    title?: string | null;
    /** The data the agent last sent it, handed to its script (`swarmed.onData`). */
    data?: unknown;
    /** The number of the event that last set `data` (`rowNumbers`); `null` while none was sent. */
    dataKey?: number | null;
    /**
     * Whether it is a changed page previewed in the Changes tab rather than an agent's view: it
     * then says that what the page links to is missing, which a preview never loads.
     */
    preview?: boolean;
}

/**
 * HTML an agent wrote, in a frame that can run its scripts and reach nothing else: it is loaded
 * from an origin of its own and sandboxed, so it cannot call the app, read the page around it,
 * open windows, submit forms or use the network. The data the agent sends it is posted into it,
 * where its script redraws it; new HTML loads beside the frame shown and takes its place once
 * it has loaded, keeping its height until the new one says its own. In a window elsewhere it
 * loads from the Mac's port for agents' documents, sandboxed into an origin of its own there
 * too (`http.ts`), by itself only where that browser keeps it off the network, else after a press
 * (`viewRule.ts`). One whose Mac does not serve views only says it shows on the Mac, and so does one
 * inside a phone app from before those showed any. On the phone screens it stands at one height, cut
 * where it is higher, and can fill the screen (`fullView.ts`).
 */
export function HtmlView(props: ViewProps) {
    const offered = useOffered("views");
    const rule = useViewRule();
    if (onMacOnly("view_put") || (offered && rule === "not_shown")) {
        return <ViewOnTheMac {...props} said="This view shows in Swarmed on the Mac." />;
    }
    if (!offered) {
        return (
            <ViewOnTheMac
                {...props}
                said="This view needs a newer version of the phone app. Until then it shows in Swarmed on the Mac."
            />
        );
    }
    return <ViewHere {...props} rule={rule} />;
}

/**
 * A view in a window elsewhere that cannot show it: its head, then, in the room a view starts with,
 * where it does (`said`).
 */
function ViewOnTheMac({ label, title = null, said }: ViewProps & { said: string }) {
    const words = useWords();
    return (
        <div className="html-view">
            <div className="html-view-head">
                <span className="html-view-name">
                    {viewHeading(label, title, words.terms.agent)}
                </span>
            </div>
            <OnTheMac said={said} className="view-on-the-mac" />
        </div>
    );
}

/** A view drawn in its frame: in the Mac's own window, or one elsewhere that is served views. */
function ViewHere(props: ViewProps & { rule: ViewRule | null }) {
    const { html, label, title = null, data = null, dataKey = null, preview = false } = props;
    const words = useWords();
    const holder = useRef<HTMLDivElement>(null);
    const frame = useRef<HTMLIFrameElement>(null);
    const view = useFullView();
    const { may, press } = useMayShow(props.rule, viewKey(html));
    const { frames, loaded, failed, again } = useBuilt(holder, html, may);
    const [shown] = frames;
    const [source, setSource] = useState(false);
    const [folded, setFolded] = useState(false);
    const { size, asked, settle, resize } = useViewMessages(frame);

    const scrolls = scrollsInside(size, view);
    const address = shown?.address;
    useTellView(frame, { shown, html, data, dataKey, scrolls });

    // Every document is handed the data as it loads; a newer one then takes the shown one's
    // place, sized anew from the height the view has.
    const onLoad = (built: BuiltView, element: HTMLIFrameElement) => {
        postData(element, data, dataKey);
        if (built.address !== address) {
            resize();
        } else {
            postScrolls(element, scrolls);
        }
        loaded(built.address);
    };

    const heading = viewHeading(label, title, words.terms.agent);
    const hidden = folded || source;
    const height = view === null ? size.height : null;
    const fill = () => {
        setFolded(false);
        setSource(false);
        view?.open();
    };

    return (
        <ViewBox
            className="html-view"
            holder={holder}
            view={view}
            name={heading}
            more={!hidden && size.height > VIEW_HEIGHT}
        >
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
                    <span className="html-view-name">{heading}</span>
                </button>
                {view && <FullScreen off={shown === undefined} onPress={fill} />}
                <button
                    type="button"
                    className="changes-refresh"
                    onClick={() => openInBrowser(holder.current, html, data, dataKey)}
                    {...macOnly("view_open")}
                >
                    Open in browser
                </button>
                <button
                    type="button"
                    className="changes-refresh"
                    onClick={() => {
                        setSource(!source);
                        setFolded(false);
                    }}
                >
                    {source ? "Show the view" : "Show the source"}
                </button>
            </div>
            {!folded && (
                <ViewNotes html={html} preview={preview}>
                    {asked !== null && (
                        <LinkAsked by="view" to={asked} moved={`${view?.full}`} onAnswer={settle} />
                    )}
                    {failed && shown !== undefined && <NewerDidNotLoad onAgain={again} />}
                </ViewNotes>
            )}
            {!folded && source && <ViewSource html={html} data={data} dataKey={dataKey} />}
            {!hidden && shown === undefined && (
                <NoFrameYet
                    waits={props.rule !== null && !may}
                    failed={failed}
                    what={preview ? "page" : "view"}
                    height={height}
                    onShow={press}
                    onAgain={again}
                />
            )}
            {/* Kept while folded or while the source shows, so a view the user has worked in is as
                they left it. A frame keeps its place in the list from loading to being shown: one
                moved would load again. */}
            {frames.map((built) => (
                <ViewFrame
                    key={built.address}
                    address={built.address}
                    shown={built.address === address}
                    frame={frame}
                    title={heading}
                    hidden={hidden}
                    height={height}
                    onLoad={(element) => onLoad(built, element)}
                />
            ))}
        </ViewBox>
    );
}

/**
 * In a view's place, as high as that starts, while it has no frame: nothing while one is on its way,
 * that it waits for a press where it does (`waits`), and that it did not come (`failed`).
 */
function NoFrameYet(props: {
    waits: boolean;
    failed: boolean;
    what: "page" | "view";
    height: number | null;
    onShow: () => void;
    onAgain: () => void;
}) {
    const { waits, failed, what, height, onShow, onAgain } = props;
    if (waits) {
        return <AfterPress what={`a ${what}`} height={height} onShow={onShow} />;
    }
    return failed ? (
        <DidNotLoad what={what} height={height} onAgain={onAgain} />
    ) : (
        <FrameAwaited height={height} />
    );
}

/**
 * Whether a view scrolls inside its frame, as it is told (`Told`). One that the frame no longer
 * follows has to, or its end could not be reached. On the phone screens it does over the full screen
 * alone: in the conversation it is cut, and a finger on it scrolls the conversation.
 */
function scrollsInside(size: FrameSize, view: FullView | null): boolean | null {
    if (view !== null) {
        return view.full;
    }
    return holdsBack(size, MAX_HEIGHT) || null;
}

/**
 * One of a view's frames: the one shown, held by `frame`, or a newer one loading out of sight,
 * laid over it at its width so that it lays itself out as it will be shown, and taking no room.
 */
function ViewFrame(props: {
    address: string;
    shown: boolean;
    frame: RefObject<HTMLIFrameElement | null>;
    title: string;
    /** Whether the view shown is folded away or its source shows instead. */
    hidden: boolean;
    /** How high it is, in pixels; `null` where the stylesheet says it, on the phone screens. */
    height: number | null;
    onLoad: (element: HTMLIFrameElement) => void;
}) {
    const { address, shown, frame, title, hidden, height, onLoad } = props;
    return (
        <iframe
            ref={shown ? frame : undefined}
            className={shown ? "html-view-frame" : "html-view-frame html-view-next"}
            title={title}
            sandbox="allow-scripts"
            referrerPolicy="no-referrer"
            src={address}
            hidden={shown && hidden}
            aria-hidden={shown ? undefined : true}
            tabIndex={shown ? undefined : -1}
            style={height === null ? undefined : { height }}
            onLoad={(event) => onLoad(event.currentTarget)}
        />
    );
}

/**
 * What a view asks for that it cannot have, files from the network, and then what it asks the user.
 * A preview's page loads nothing at all, not even a file beside it.
 */
function ViewNotes(props: { html: string; preview: boolean; children: ReactNode }) {
    const { html, preview, children } = props;
    return (
        <>
            {preview && (linksOut(html) || needsNetwork(html)) && (
                <p className="html-view-note">
                    A preview loads nothing, so what this page links to (stylesheets, scripts,
                    images) is missing.
                </p>
            )}
            {!preview && needsNetwork(html) && (
                <p className="html-view-note">
                    This view asks for files from the network, which views cannot reach. Parts of it
                    may be missing.
                </p>
            )}
            {children}
        </>
    );
}

/** A view's HTML as written, and the data the agent last sent it, if it sent any. */
function ViewSource(props: { html: string; data: unknown; dataKey: number | null }) {
    const { html, data, dataKey } = props;
    return (
        <>
            <pre className="tool-body">{html}</pre>
            {dataKey !== null && (
                <>
                    <p className="html-view-caption">The data last sent to it</p>
                    <pre className="tool-body">{JSON.stringify(data, null, 2)}</pre>
                </>
            )}
        </>
    );
}

/** Stands in for a view the agent is still writing, in the place the view will take. */
export function ViewPending() {
    const words = useWords();
    return (
        <div className="html-view html-view-pending" role="status">
            <div className="html-view-head">
                <span>View from the {words.terms.agent}</span>
            </div>
            <p className="html-view-wait">
                <Spawning />
                Building the view…
            </p>
        </div>
    );
}
