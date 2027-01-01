import { useCallback, useLayoutEffect, useState } from "react";
import { LoadError, Splash } from "../App";
import { api } from "../api";
import type { Session } from "../api/types";
import { BackLayers, historyInApp, historyOf, Layers, useClosedByBack } from "../back";
import { CloseSessionDialog } from "../components/CloseSessionDialog";
import { HostAway } from "../components/NeedsHost";
import {
    Covered,
    Covering,
    type LiesOver,
    Touch,
    useCovered,
    withCover,
    withoutCover,
} from "../components/touch";
import { useLookInApp } from "../keptLook";
import { inPhoneApp } from "../phoneApp";
import { useStore } from "../store";
import { findSession } from "../tree";
import { useAppearance } from "../useAppearance";
import { useSnoozeWakes } from "../useSnoozeWakes";
import { Conversation } from "./Conversation";
import { useLinkLine } from "./linkSaid";
import { FullWindowOffered } from "./Menu";
import { useNotices } from "./notices";
import { useOpening } from "./Opening";
import { ShareSheet } from "./ShareSheet";
import { SheetRoom } from "./Sheet";
import { useShares } from "./share";
import { Tidy } from "./Tidy";
import { Top } from "./Top";
import { TabBar, tabShown } from "./tabs";
import { useFocusBack } from "./useFocusBack";
import { OnGlass, useFingers } from "./useHold";
import { FootAt, useVisibleRoom } from "./useVisibleRoom";
import { footAt } from "./visible";

/** Nothing lies over the screens, without a new array for it. */
const NOTHING: readonly LiesOver[] = [];

/** Says that the screens were drawn, once and for as long as this page lasts. */
let areDrawn: () => void = () => undefined;
const drawn = new Promise<void>((done) => {
    areDrawn = done;
});

/** What Back closes on this page, for as long as it lasts (`Layers` says why). */
const pageLayers = new Layers(
    api.remote?.app ? historyInApp(api.remote.app, drawn) : historyOf(window),
);

interface Props {
    /** Whether they are all this window ever shows: no way to the full window then (`Menu`). */
    always: boolean;
}

/**
 * The phone screens' root: a line or two at the top when there is something to say (`Top`), then
 * the tab chosen, or the open conversation over it, and the sheets over all of it. Everything in
 * it is under a finger (`Touch`, `[data-touch]`) and closed by Back (`back.ts`).
 *
 * It draws only the dialogs its own screens can open. The full window's others are opened from its
 * sidebar, its panels or a shortcut, none of which is here, and most need what only the Mac does.
 */
export function PhoneScreens({ always }: Props) {
    // Read as this is drawn, after its stylesheets were added, so that the user's own stylesheet
    // is moved behind them and still has the last word (`drawUserStylesheet`).
    useAppearance();
    useLookInApp(api.remote?.app, areDrawn);
    useSnoozeWakes();
    useNotices(api.remote?.app, pageLayers);
    useShares(api.remote?.app, pageLayers);
    const room = useVisibleRoom();
    const line = useLinkLine();
    const [into, setInto] = useState<HTMLElement | null>(null);
    const [over, setOver] = useState(NOTHING);
    const fingers = useFingers();
    const cover = useCallback(
        (by: LiesOver) => {
            fingers.changed(performance.now());
            setOver((others) => withCover(others, by));
            return () => {
                fingers.changed(performance.now());
                setOver((others) => withoutCover(others, by));
            };
        },
        [fingers],
    );
    return (
        <Touch value={true}>
            <HostAway value={line.says === "away"}>
                <BackLayers value={pageLayers}>
                    <SheetRoom value={into}>
                        <Covering value={cover}>
                            <OnGlass value={fingers}>
                                <FullWindowOffered value={!always}>
                                    <div
                                        className="phone"
                                        data-touch=""
                                        data-keyboard={room.keyboard}
                                        style={{ top: room.top, height: room.height }}
                                    >
                                        <Covered value={over.length > 0}>
                                            {/* Never for a dialog: it is drawn in here, and keeps the rest out
                                        of reach by itself. */}
                                            <div
                                                className="phone-under"
                                                inert={over.includes("sheet")}
                                            >
                                                <Top line={line} />
                                                <FootAt value={footAt(room)}>
                                                    <UnderTop />
                                                </FootAt>
                                            </div>
                                        </Covered>
                                        <div ref={setInto} className="phone-sheets" />
                                        {/* Beside what lies under a sheet, which nothing in there
                                        outlives: a row goes as the list moves. */}
                                        <Tidy />
                                        <ShareSheet />
                                        <CloseSessionDialog />
                                    </div>
                                </FullWindowOffered>
                            </OnGlass>
                        </Covering>
                    </SheetRoom>
                </BackLayers>
            </HostAway>
        </Touch>
    );
}

/**
 * The screens themselves, once there is a listing to draw them from. Inside the phone app they stand
 * from the start (`Opening.tsx`), also while there is no link to read one over: that is said over
 * them, and it is read as the link comes. Only what the host refused has the place of all there.
 */
function UnderTop() {
    const load = useStore((state) => state.load);
    const up = useStore((state) => state.link.up);
    const opening = useOpening();
    if (typeof load === "object" && (up || !inPhoneApp())) {
        return <LoadError message={load.error} />;
    }
    return load === "ready" || opening ? <Stage /> : <Splash />;
}

/**
 * The tab chosen with the bar of tabs, and over both the open conversation, if there is one. What
 * lies under it stays drawn, out of sight and out of reach, so that a list is where it was left.
 */
function Stage() {
    const tab = tabShown(useStore((state) => state.phoneTab));
    const session = useStore((state) => findSession(state.projects, state.selectedSessionId));
    // For the entries a page loaded again finds of layers that are not open in it.
    useLayoutEffect(() => pageLayers.settleSoon(), []);
    const underAnother = useCovered();
    const covered = session !== undefined;
    return (
        <div className="phone-stage">
            <Covered value={underAnother || covered}>
                <div className="phone-home" data-covered={covered} inert={covered}>
                    <tab.Screen />
                    <TabBar shown={tab} />
                </div>
            </Covered>
            {session && <OpenConversation session={session} />}
        </div>
    );
}

/**
 * The open conversation, over everything but the top. It is one layer for Back whichever session
 * it shows, so that going from one straight to the next still leads back to the list.
 */
function OpenConversation({ session }: { session: Session }) {
    const startNew = useStore((state) => state.startNew);
    // Nothing on screen: what the full window shows as its New task is the list here.
    const close = () => startNew();
    useClosedByBack(close);
    useFocusBack();
    return (
        <div className="phone-over">
            <Conversation key={session.id} session={session} onBack={close} />
        </div>
    );
}
