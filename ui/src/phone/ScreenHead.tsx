import type { ReactNode } from "react";

/** The head of a tab's screen: its name, and at its end what it offers, the menu last. */
export function ScreenHead({ title, children }: { title: string; children: ReactNode }) {
    return (
        <header className="phone-head">
            <h1>{title}</h1>
            {children}
        </header>
    );
}
