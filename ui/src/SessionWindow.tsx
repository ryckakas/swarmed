import { useEffect } from "react";
import { LoadError, Problem, Splash } from "./App";
import { api } from "./api";
import { CloseSessionDialog } from "./components/CloseSessionDialog";
import { CloudDialog } from "./components/CloudDialog";
import { MemoriesDialog } from "./components/MemoriesDialog";
import { RewindDialog } from "./components/RewindDialog";
import { WindowPane } from "./components/SessionPane";
import { SnoozeDialog } from "./components/SnoozeDialog";
import { UpdatedNotice } from "./components/UpdatedNotice";
import { connectWindow, useStore } from "./store";
import { findSession } from "./tree";
import { useAppearance } from "./useAppearance";
import { useHotkeys } from "./useHotkeys";
import { useWords } from "./useWords";

/**
 * A session's own window (`windows.ts`): its conversation alone, with its header and message
 * box, and no sidebar, task panel or browser pane, which are the main window's. Its header docks
 * it back. It hears every session's events as the main window does, and closes once its session
 * goes. It shows only the dialogs its session's view opens, and the shortcuts of the session in
 * it (`useHotkeys`).
 */
export function SessionWindow({ sessionId }: { sessionId: number }) {
    useEffect(() => connectWindow(api, sessionId), [sessionId]);
    useHotkeys();
    useAppearance();
    useWindowTitle(sessionId);
    const load = useStore((state) => state.load);
    return (
        <div className="session-window">
            <main className="main">
                <Problem />
                <UpdatedNotice />
                {load === "loading" && <Splash />}
                {load === "ready" && (
                    <div className="main-body">
                        <div className="main-column">
                            <WindowPane sessionId={sessionId} />
                        </div>
                    </div>
                )}
                {typeof load === "object" && <LoadError message={load.error} />}
            </main>
            <CloseSessionDialog />
            <RewindDialog />
            <SnoozeDialog />
            <CloudDialog />
            <MemoriesDialog />
        </div>
    );
}

/** Names the window after its session, as its title bar shows it. */
function useWindowTitle(sessionId: number) {
    const words = useWords();
    const title = useStore((state) => findSession(state.projects, sessionId)?.title);
    useEffect(() => {
        document.title = title === undefined ? "Swarmed" : title || words.untitled;
    }, [title, words]);
}
