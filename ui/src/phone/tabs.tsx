import { type ComponentType, type ReactNode, useContext } from "react";
import type { Project } from "../api/types";
import { PlusIcon, SearchIcon } from "../components/IconButton";
import { Incubating } from "../components/Incubating";
import { SafePresses } from "../components/SafePresses";
import { NEW_TAB } from "../phoneNew";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, type Words } from "../wording";
import { New } from "./New";
import { Search } from "./Search";
import { TaskList } from "./TaskList";
import { FootAt } from "./useVisibleRoom";
import { WaitingList } from "./WaitingList";
import { askCount } from "./waiting";

/** A tab at the bottom of the phone screens, and the screen it shows. */
export interface Tab {
    /** What it is kept by across a page loaded again: once it was out, it keeps its name. */
    id: string;
    label(words: Words): string;
    /** The paths of a 16 by 16 drawing. */
    icon: ReactNode;
    /** How many sessions need the user behind it at `now`, for one that says so on the bar. */
    needYou?(projects: Project[], now: number): number;
    /** Whether what it starts goes on while another tab shows, which the bar then says. */
    starts?: boolean;
    Screen: ComponentType;
}

/**
 * The tabs, in their order: the first is home, where the screens open. A new one joins by an entry
 * here and is shown once it is. Going from one to another is no step Back takes back (`back.ts`).
 */
export const TABS: readonly [Tab, ...Tab[]] = [
    {
        id: "waiting",
        // The same in every style: what asks something of the user stays plain.
        label: () => "Waiting",
        icon: (
            <path d="M3.5 11.5h9c-1-1-1.3-2.2-1.3-4.2a3.2 3.2 0 0 0-6.4 0c0 2-.3 3.2-1.3 4.2zM6.7 13.8h2.6M8 4.1V2.7" />
        ),
        needYou: askCount,
        Screen: WaitingList,
    },
    {
        id: "tasks",
        label: (words) => capitalized(words.terms.tasks),
        icon: <path d="M2.5 3.5h11M5.5 8h8M5.5 12.5h8M2.5 3.5v9h.6M2.5 8h.6" />,
        Screen: TaskList,
    },
    {
        id: NEW_TAB,
        label: () => "New",
        icon: <PlusIcon />,
        starts: true,
        Screen: New,
    },
    {
        id: "search",
        label: () => "Search",
        icon: <SearchIcon />,
        Screen: Search,
    },
];

/** The tab called `id`, or home where there is none of that name, as one an older page kept. */
export function tabShown(id: string | null): Tab {
    return TABS.find((tab) => tab.id === id) ?? TABS[0];
}

/**
 * The bar of tabs, there with a single one too, so that nothing moves as others join it. It gives
 * its room to what is typed in while the on-screen keyboard is open (`phone.css`), and comes back
 * where a button stood over that: in `SafePresses`, so that a finger on its way to the button
 * changes no tab.
 */
export function TabBar({ shown }: { shown: Tab }) {
    const words = useWords();
    const showPhoneTab = useStore((state) => state.showPhoneTab);
    return (
        <nav className="phone-tabs" aria-label="Screens">
            <SafePresses moved={useContext(FootAt)}>
                {TABS.map((tab) => (
                    <button
                        key={tab.id}
                        type="button"
                        className="phone-tab"
                        aria-current={tab === shown ? "page" : undefined}
                        onClick={() => showPhoneTab(tab.id)}
                    >
                        <svg viewBox="0 0 16 16" aria-hidden="true">
                            {tab.icon}
                        </svg>
                        <span>{tab.label(words)}</span>
                        {tab.needYou && <NeedYou count={tab.needYou} />}
                        {tab.starts && <Starting />}
                    </button>
                ))}
            </SafePresses>
        </nav>
    );
}

/** The number over a tab's icon, which it lies on, so that it comes and goes and moves nothing. */
function NeedYou({ count }: { count(projects: Project[], now: number): number }) {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const now = useStore((state) => state.snoozeNow);
    const many = count(projects, now);
    if (many === 0) {
        return null;
    }
    return (
        <>
            <span className="phone-tab-number" aria-hidden="true">
                {many}
            </span>
            <span className="unseen">, {words.needYou(many)}</span>
        </>
    );
}

/** That something is being started, over the tab's icon: it goes on whatever is on screen. */
function Starting() {
    const starting = useStore((state) => Object.keys(state.creating).length > 0);
    if (!starting) {
        return null;
    }
    return (
        <>
            <span className="phone-tab-starting">
                <Incubating />
            </span>
            <span className="unseen">, starting something</span>
        </>
    );
}
