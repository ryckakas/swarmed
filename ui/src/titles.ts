import type { Project } from "./api/types";
import type { Tidying } from "./tidying";
import { findSession } from "./tree";

// A session's title while it is typed: in the full window's header (`components/SessionTitle.tsx`)
// and in the phone screens' sheet (`phone/Tidy.tsx`). Pure, so it can be tested.

/** What the field of a title holds, once something was typed in it. */
export interface TitleDraft {
    typed: string;
    /** The title it was opened with, to tell one that changed nothing. */
    was: string;
    /** Saving it failed, and no field had it since: with its answer lost, it may be saved after all. */
    unsaved?: true;
}

/**
 * Whether what was typed leaves the title as it was. White space around it is no part of it: a
 * title is saved without it.
 */
export function titleUnchanged({ typed, was }: TitleDraft): boolean {
    return typed.trim() === was.trim();
}

/** What is kept of a field that holds `typed`: nothing while that is what it was opened with. */
export function titleDraft(typed: string, was: string): TitleDraft | null {
    return typed === was ? null : { typed, was };
}

/**
 * The sessions whose title could not be saved, as far as was known, and is what they are called by
 * now. Only what no field holds: one that is typed in may just happen to match, and would show the
 * old title again without its draft. The phone screens' sheet shows such a title in its field as it
 * opens, and drops it as it closes.
 */
export function titlesSaved(state: {
    titleDrafts: Record<number, TitleDraft>;
    projects: Project[];
    tidying: Tidying | null;
}): number[] {
    const { titleDrafts, projects, tidying } = state;
    const inSheet = tidying !== null && "open" in tidying ? tidying.open : null;
    return Object.keys(titleDrafts)
        .map(Number)
        .filter((id) => {
            const draft = titleDrafts[id];
            const title = findSession(projects, id)?.title;
            return draft?.unsaved && id !== inSheet && draft.typed.trim() === title?.trim();
        });
}
