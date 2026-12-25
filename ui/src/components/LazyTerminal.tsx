import { type ComponentProps, Suspense } from "react";
import { lazyPart, type MissingPart } from "./lazyPart";
import { ReloadOffer } from "./ReloadOffer";
import type { TerminalBox } from "./TerminalBox";

function MissingTerminal(part: MissingPart) {
    return (
        <div className="terminal-box">
            <ReloadOffer said="The terminal could not be loaded." {...part} />
        </div>
    );
}

// The terminal emulator is a large library; it is only fetched when a terminal is first shown.
const LoadedTerminal = lazyPart<ComponentProps<typeof TerminalBox>>(
    async () => (await import("./TerminalBox")).TerminalBox,
    MissingTerminal,
);

/** A terminal (`TerminalBox`), its room held while its code loads the first time. */
export function LazyTerminal(props: ComponentProps<typeof TerminalBox>) {
    return (
        <Suspense fallback={<div className="terminal-box" />}>
            <LoadedTerminal {...props} />
        </Suspense>
    );
}
