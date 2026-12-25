import type { ComponentType, ReactNode } from "react";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, type Words } from "../wording";
import { TaskList } from "./TaskList";

/** A tab at the bottom of the phone screens, and the screen it shows. */
export interface Tab {
    /** What it is kept by across a page loaded again: once it was out, it keeps its name. */
    id: string;
    label(words: Words): string;
    /** The paths of a 16 by 16 drawing. */
    icon: ReactNode;
    Screen: ComponentType;
}

/**
 * The tabs, in their order: the first is home, where the screens open. A new one joins by an entry
 * here and is shown once it is. Going from one to another is no step Back takes back (`back.ts`).
 */
export const TABS: readonly [Tab, ...Tab[]] = [
    {
        id: "tasks",
        label: (words) => capitalized(words.terms.tasks),
        icon: <path d="M2.5 3.5h11M5.5 8h8M5.5 12.5h8M2.5 3.5v9h.6M2.5 8h.6" />,
        Screen: TaskList,
    },
];

/** The tab called `id`, or home where there is none of that name, as one an older page kept. */
export function tabShown(id: string | null): Tab {
    return TABS.find((tab) => tab.id === id) ?? TABS[0];
}

/** The bar of tabs, there with a single one too, so that nothing moves as others join it. */
export function TabBar({ shown }: { shown: Tab }) {
    const words = useWords();
    const showPhoneTab = useStore((state) => state.showPhoneTab);
    return (
        <nav className="phone-tabs" aria-label="Screens">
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
                </button>
            ))}
        </nav>
    );
}
