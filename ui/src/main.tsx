import "@fontsource-variable/atkinson-hyperlegible-next";
import "@fontsource-variable/atkinson-hyperlegible-mono";
// KaTeX's stylesheet and fonts, bundled: the window loads nothing from elsewhere. Before the
// app's own, which draws on top of it. Copying a formula gives its TeX, not its symbols.
import "katex/dist/katex.min.css";
import "katex/contrib/copy-tex";
// The terminal's stylesheet, here and not with the terminal, which loads later: every stylesheet
// of the app's own is in place before the user's, which is drawn after them all (`stylesheet.ts`).
import "@xterm/xterm/css/xterm.css";
import "./styles/tokens.css";
import "./styles/palettes.css";
import "./styles/app.css";
import "./styles/layouts.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { api } from "./api";
import { takeClock } from "./clock";
import { RemoteGate } from "./components/PairScreen";
import { Screens } from "./components/Screens";
import { keepDrafts } from "./keepDrafts";
import { takeKeptLook } from "./keptLook";
import { inPhoneApp } from "./phoneApp";
import { SessionWindow } from "./SessionWindow";
import { sessionOfWindow } from "./windows";

const root = document.getElementById("root");
if (!root) {
    throw new Error("index.html has no #root element");
}
// Before React, which would draw the first frame in the default look.
takeKeptLook(api.remote?.app, document);
// And with times as the browser writes them, not as the phone does.
takeClock(api.remote?.app);
// And in empty boxes, where the phone app kept what was typed before.
keepDrafts(api, document);
// A session's own window loads the same page, with its session in the address. A window in a
// browser elsewhere is paired with the Mac first (`RemoteGate`); the phone app shows its screens alone.
const windowOf = sessionOfWindow(window.location.search);
createRoot(root).render(
    <StrictMode>
        <RemoteGate>
            {windowOf === null ? (
                <Screens always={inPhoneApp()} />
            ) : (
                <SessionWindow sessionId={windowOf} />
            )}
        </RemoteGate>
    </StrictMode>,
);
