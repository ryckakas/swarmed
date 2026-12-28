import type { CSSProperties, ReactNode, RefObject } from "react";
import { type FullView, VIEW_HEIGHT } from "./fullView";
import { SafePresses } from "./SafePresses";
import { Covered, useTouch } from "./touch";

interface Props {
    className: string;
    holder: RefObject<HTMLDivElement | null>;
    /** How it is shown on the phone screens; `null` anywhere else. */
    view: FullView | null;
    /** What it is called over the full screen. */
    name: string;
    /** Whether there is more of it than the conversation shows. */
    more?: boolean;
    children: ReactNode;
}

/**
 * The box a view or an app is drawn in. On the phone screens another one round it keeps its room in
 * the conversation while it fills the screen (`fullView.ts`), and what it holds is then covered by
 * nothing that the rest of the conversation is not covered by as well.
 */
export function ViewBox({ className, holder, view, name, more = false, children }: Props) {
    if (view === null) {
        return (
            <div className={className} ref={holder}>
                {children}
            </div>
        );
    }
    const room = { "--view-height": `${VIEW_HEIGHT}px`, height: view.kept } as CSSProperties;
    return (
        <div className="html-view-room" ref={view.room} style={room}>
            <div className={className} ref={holder} data-full={view.full} data-more={more}>
                <Covered value={view.covered}>
                    {view.full && view.head(name)}
                    {children}
                </Covered>
            </div>
        </div>
    );
}

/** What has a view or an app fill the screen, in its head on the phone screens. */
export function FullScreen({ off = false, onPress }: { off?: boolean; onPress: () => void }) {
    return (
        <button type="button" className="changes-refresh" disabled={off} onClick={onPress}>
            Full screen
        </button>
    );
}

/**
 * In the place of a frame that cannot load yet, as high as that will be: `height` pixels, or `null`
 * where the stylesheet says it, on the phone screens.
 */
export function FrameAwaited({ height }: { height: number | null }) {
    const style = height === null ? undefined : { height };
    return <div className="html-view-frame" style={style} aria-hidden="true" />;
}

/**
 * What a page or an app asks of the user, which comes up whenever it likes: under a finger it takes
 * no press in its first moment (`SafePresses`), nor in that after it `moved`, as when it asks for
 * something else in the same place. With a pointer it is drawn as it is.
 */
export function AskedOutside({ moved, children }: { moved: string; children: ReactNode }) {
    return useTouch() ? <SafePresses moved={moved}>{children}</SafePresses> : children;
}
