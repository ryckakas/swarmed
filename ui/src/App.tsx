import type { CSSProperties } from "react";
import { api } from "./api";
import icon from "./assets/icon.jpg";
import { BROWSER_WIDTH } from "./browser";
import { BannerDialog } from "./components/BannerDialog";
import { BrowserColumn, useBrowserAsked } from "./components/BrowserPane";
import { CloseSessionDialog } from "./components/CloseSessionDialog";
import { CloudDialog } from "./components/CloudDialog";
import { CloudDiffDialog } from "./components/CloudDiffDialog";
import { CommandPaletteDialog } from "./components/CommandPaletteDialog";
import { CompareDialog } from "./components/CompareDialog";
import { DeviceColumn, useDeviceAsked } from "./components/DevicePane";
import { EnvironmentsDialog } from "./components/EnvironmentsDialog";
import { InboxDialog } from "./components/InboxDialog";
import { IssuesDialog } from "./components/IssuesDialog";
import { LinkDialog } from "./components/LinkDialog";
import { LinkHeld } from "./components/LinkHeld";
import { MemoriesDialog } from "./components/MemoriesDialog";
import { NoteDialog } from "./components/NoteDialog";
import { OutsideSessionsDialog } from "./components/OutsideSessionsDialog";
import { RemoveDialog } from "./components/RemoveDialog";
import { Resizer, useStoredWidth } from "./components/Resizer";
import { RewindDialog } from "./components/RewindDialog";
import { ScheduleDialog } from "./components/ScheduleDialog";
import { SchedulesDialog } from "./components/SchedulesDialog";
import { SearchDialog } from "./components/SearchDialog";
import { SessionPane } from "./components/SessionPane";
import { SettingsDialog } from "./components/SettingsDialog";
import { Sidebar } from "./components/Sidebar";
import { SnoozeDialog } from "./components/SnoozeDialog";
import { StylesheetNotice } from "./components/StylesheetNotice";
import { TaskPanel } from "./components/TaskPanel";
import { UpdatedNotice } from "./components/UpdatedNotice";
import { UsageNotice } from "./components/UsageNotice";
import { WatchDialog } from "./components/WatchDialog";
import { drawnLayout } from "./customLayout";
import { DEVICE_WIDTH } from "./devicePane";
import { PANEL_WIDTH, sidebarOf, widestPanel } from "./resize";
import { useStore } from "./store";
import { useAppearance } from "./useAppearance";
import { useHotkeys } from "./useHotkeys";
import { useSnoozeWakes } from "./useSnoozeWakes";

/** The full window: the sidebar, the sessions in the centre and the task panel. */
export function App() {
    useHotkeys();
    useBrowserAsked();
    useDeviceAsked();
    useSnoozeWakes();
    useAppearance();
    const load = useStore((state) => state.load);
    const settings = useStore((state) => state.settings);
    const customLayout = useStore((state) => state.customLayout);
    const sidebar = sidebarOf(drawnLayout(settings, customLayout));
    const [sidebarWidth, setSidebarWidth] = useStoredWidth(sidebar.key, sidebar.limits);
    const [panelWidth, setPanelWidth] = useStoredWidth("swarmed.panel-width", PANEL_WIDTH);
    const [browserShown, setBrowserWidth] = useStoredWidth("swarmed.browser-width", BROWSER_WIDTH);
    const [deviceShown, setDeviceWidth] = useStoredWidth("swarmed.device-width", DEVICE_WIDTH);
    const besideWidths = {
        "--browser-width": `${browserShown}px`,
        "--device-width": `${deviceShown}px`,
    } as CSSProperties;
    const widths = {
        "--sidebar-width": `${sidebarWidth}px`,
        "--panel-width": `${panelWidth}px`,
    } as CSSProperties;

    return (
        <div className="app" style={widths}>
            <Sidebar />
            <Resizer
                label="Resize sidebar"
                width={sidebarWidth}
                limits={sidebar.limits}
                side="left"
                onResize={setSidebarWidth}
            />
            <main className="main">
                <div className="main-body" style={besideWidths}>
                    {/* What the window says stands in the conversation's column: so the panes beside
                        it cover none of it, and stay as they are when a notice comes or goes. */}
                    <div className="main-column">
                        {/* The window has no title bar; this strip is what the user drags it by. */}
                        <div className="drag-strip" data-tauri-drag-region />
                        <div className="window-notices">
                            <Problem />
                            <StylesheetNotice />
                            <UpdatedNotice />
                            {load === "ready" && <UsageNotice />}
                        </div>
                        <LinkHeld />
                        {load === "loading" && <Splash />}
                        {load === "ready" && <SessionPane />}
                        {typeof load === "object" && <LoadError message={load.error} />}
                    </div>
                    {load === "ready" && (
                        <>
                            <BrowserColumn width={browserShown} onResize={setBrowserWidth} />
                            <DeviceColumn width={deviceShown} onResize={setDeviceWidth} />
                        </>
                    )}
                </div>
            </main>
            <TaskPanel
                width={Math.min(panelWidth, widestPanel(window.innerWidth, sidebarWidth))}
                // Stop where the panel stops growing, so dragging back takes effect at once.
                onResize={(width) =>
                    setPanelWidth(Math.min(width, widestPanel(window.innerWidth, sidebarWidth)))
                }
            />
            <CloseSessionDialog />
            <LinkDialog />
            <RewindDialog />
            <InboxDialog />
            <CompareDialog />
            <CloudDiffDialog />
            <SearchDialog />
            <CommandPaletteDialog />
            <NoteDialog />
            <SnoozeDialog />
            <SchedulesDialog />
            <ScheduleDialog />
            <WatchDialog />
            <EnvironmentsDialog />
            <IssuesDialog />
            <MemoriesDialog />
            <OutsideSessionsDialog />
            <CloudDialog />
            <RemoveDialog />
            <SettingsDialog />
            <BannerDialog />
        </div>
    );
}

/**
 * What went wrong last, until it is dismissed: above the conversation, and on the phone above
 * whichever screen shows.
 */
export function Problem() {
    const problem = useStore((state) => state.problem);
    const dismissProblem = useStore((state) => state.dismissProblem);
    if (!problem) {
        return null;
    }
    return (
        <div className="problem" role="alert">
            <span>{problem}</span>
            <button type="button" className="button" onClick={dismissProblem}>
                Dismiss
            </button>
        </div>
    );
}

/** What the window shows for the moment it takes to read the projects. */
export function Splash() {
    return (
        <div className="splash">
            <img src={icon} alt="" width={128} height={128} />
            <p>Swarmed</p>
        </div>
    );
}

export function LoadError({ message }: { message: string }) {
    const refresh = useStore((state) => state.refresh);
    return (
        <div className="notice" role="alert">
            <h1>Swarmed could not read its projects</h1>
            <p className="mono">{message}</p>
            <button type="button" className="button" onClick={() => void refresh(api)}>
                Try again
            </button>
        </div>
    );
}
