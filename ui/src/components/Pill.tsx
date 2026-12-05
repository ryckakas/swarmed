import type { ReactNode } from "react";

/**
 * What a pill's colour says: a state by its status colour (pollen needs you, moss went well or
 * runs, busy is under way, clay stopped, sand was missed), sky or lilac where it names a kind,
 * `outline` for a plain count or tag, and none for something quiet.
 */
export type PillTone = "pollen" | "moss" | "busy" | "clay" | "sand" | "sky" | "lilac" | "outline";

interface Props {
    tone?: PillTone;
    /** A dot before the words, in the pill's colour, where the pill is a state. */
    dot?: boolean;
    /** Said in full where the pill shows less, such as a count. */
    title?: string;
    children: ReactNode;
}

/**
 * A short state, count or tag on a rounded chip: "Needs you", "3", "Last: sent". It never
 * stands for a session's status, which only `StatusMark` draws; it can say one in words beside it.
 */
export function Pill({ tone, dot = false, title, children }: Props) {
    return (
        <span className="pill" data-tone={tone} title={title}>
            {dot && <span className="pill-dot" aria-hidden="true" />}
            {children}
        </span>
    );
}
