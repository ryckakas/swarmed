import {
    createContext,
    type ReactNode,
    type RefObject,
    useContext,
    useId,
    useLayoutEffect,
    useRef,
    useState,
} from "react";
import { useCovered } from "./touch";

// An agent's view, or an MCP app, over the full screen: on the phone screens alone, where one is as
// wide as the conversation, too small to be used there. It stands in the conversation at one height,
// is opened by a button in its head, and is closed by Back. The phone screens say which one is open
// and what is drawn over it (`phone/Conversation.tsx`); everywhere else the context below is `null`,
// and views and apps are drawn as if none of this were there.
//
// Only styles change as one opens and closes (`phone/view.css`). A frame that is moved in the page,
// or among its siblings, loads its document again, and all that was done in it is gone. So it stays
// where it is in the conversation and is laid out over that instead. Two properties of what is round
// it are what makes that work: `contain: layout` on the conversation makes that the box it fills,
// and not the whole window, so that the line at the top and every sheet stay above it; and its row
// is taken out of `content-visibility`, which would hold it inside the row. The browser's own ways
// to fill a screen are not used: the top layer would cover that line and the sheets, and is newer
// than the browsers the phone screens run in.
//
// Only a press of the user's on the button opens one. Nothing that a page or an app sends does.

/** How high every view and every app stands in the conversation, in pixels, a short one too. */
export const VIEW_HEIGHT = 240;

/** What the phone screens give the views and apps of the conversation they show. */
export interface Views {
    /** The one that fills the screen, by the id it goes by (`useFullView`); `null` for none. */
    full: string | null;
    open(id: string): void;
    /** Does nothing where another one is open by now. */
    close(id: string): void;
    /** What is drawn over the one that fills the screen, which is called `name`. */
    head(name: string): ReactNode;
    /** Whether something lies over the conversation, and so over what fills it (`Covered`). */
    covered: boolean;
}

/** See {@link Views}; `null` wherever none can fill the screen. */
export const FullViews = createContext<Views | null>(null);

/** Whether a view or an app fills the screen, over the conversation that this is drawn in. */
export function useUnderView(): boolean {
    const views = useContext(FullViews);
    return views !== null && views.full !== null;
}

/** A view or an app on the phone screens, as it is shown now. */
export interface FullView {
    /** Whether it fills the screen. */
    full: boolean;
    /** Has it fill the screen: for a press of the user's alone. */
    open(): void;
    /** The box that keeps its room in the conversation. */
    room: RefObject<HTMLDivElement | null>;
    /** How high that is while the view is not in it, in pixels; otherwise as high as the view. */
    kept: number | undefined;
    head(name: string): ReactNode;
    /** Whether something lies over it. */
    covered: boolean;
}

/**
 * What makes the view or the app that calls this one that can fill the screen; `null` where none
 * can. One that goes from the conversation while it does so closes, before anything is painted: with
 * it gone and still said to be open, nothing at all would be on screen.
 */
export function useFullView(): FullView | null {
    const views = useContext(FullViews);
    const inherited = useCovered();
    const id = useId();
    const room = useRef<HTMLDivElement>(null);
    const [height, setHeight] = useState<number>();
    const goes = useRef<() => void>(() => undefined);
    useLayoutEffect(() => {
        goes.current = () => views?.close(id);
    });
    useLayoutEffect(() => () => goes.current(), []);
    if (views === null) {
        return null;
    }
    const full = views.full === id;
    return {
        full,
        open: () => {
            setHeight(room.current?.offsetHeight);
            views.open(id);
        },
        room,
        kept: full ? height : undefined,
        head: views.head,
        covered: full ? views.covered : inherited,
    };
}
