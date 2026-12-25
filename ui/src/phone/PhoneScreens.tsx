import { useLayoutEffect, useMemo, useState } from "react";
import { LoadError, Splash } from "../App";
import type { Session } from "../api/types";
import { BackLayers, historyOf, Layers, useClosedByBack } from "../back";
import { Covered, Touch, useCovered } from "../components/touch";
import { useStore } from "../store";
import { findSession } from "../tree";
import { useAppearance } from "../useAppearance";
import { useSnoozeWakes } from "../useSnoozeWakes";
import { Conversation } from "./Conversation";
import { FullWindowOffered } from "./Menu";
import { type SheetRoom, SheetRoomContext } from "./Sheet";
import { Top } from "./Top";
import { TabBar, tabShown } from "./tabs";
import { useFocusBack } from "./useFocusBack";
import { useVisibleRoom } from "./useVisibleRoom";

/** What Back closes on this page, for as long as it lasts (`Layers` says why). */
const pageLayers = new Layers(historyOf(window));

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
    useSnoozeWakes();
    const load = useStore((state) => state.load);
    const room = useVisibleRoom();
    const [into, setInto] = useState<HTMLElement | null>(null);
    const [sheets, setSheets] = useState(0);
    const sheetRoom = useMemo(() => into && sheetsIn(into, setSheets), [into]);
    return (
        <Touch value={true}>
            <BackLayers value={pageLayers}>
                <SheetRoomContext value={sheetRoom}>
                    <FullWindowOffered value={!always}>
                        <div className="phone" data-touch="" style={room}>
                            <Covered value={sheets > 0}>
                                <div className="phone-under" inert={sheets > 0}>
                                    <Top />
                                    {load === "loading" && <Splash />}
                                    {load === "ready" && <Stage />}
                                    {typeof load === "object" && <LoadError message={load.error} />}
                                </div>
                            </Covered>
                            <div ref={setInto} className="phone-sheets" />
                        </div>
                    </FullWindowOffered>
                </SheetRoomContext>
            </BackLayers>
        </Touch>
    );
}

/** The room for sheets in `into`, telling `count` how many lie there. */
function sheetsIn(
    into: HTMLElement,
    count: (change: (sheets: number) => number) => void,
): SheetRoom {
    return {
        into,
        cover: () => {
            count((sheets) => sheets + 1);
            return () => count((sheets) => sheets - 1);
        },
    };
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
    const underSheet = useCovered();
    const covered = session !== undefined;
    return (
        <div className="phone-stage">
            <Covered value={underSheet || covered}>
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
