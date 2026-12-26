// A session's title while it is typed: in the full window's header (`components/SessionTitle.tsx`)
// and in the phone screens' sheet (`phone/Tidy.tsx`). Pure, so it can be tested.

/** What the field of a title holds, once something was typed in it. */
export interface TitleDraft {
    typed: string;
    /** The title it was opened with, to tell one that changed nothing. */
    was: string;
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
