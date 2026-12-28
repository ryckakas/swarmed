import { type FormEvent, type ReactNode, useEffect, useState } from "react";
import { api } from "../api";
import type { RemoteLink } from "../api/client";
import icon from "../assets/icon.jpg";
import { followNewerUi } from "../newerUi";
import { useAppSaid } from "../phoneApp";
import { deviceNameGuess, pairCodeIn, typedCode } from "../remoteAccess";
import { learnViewRule } from "../viewRule";

/** How the window elsewhere stands with the Mac. */
type Standing = "reaching" | "paired" | "unpaired" | { problem: string };

/**
 * The window as it is, in the app's own windows. In a browser elsewhere (`api.remote`): the
 * pairing screen until this browser is paired, then the window once the Mac has said what it
 * serves, and the pairing screen again if the Mac refuses its token, as once it was revoked.
 * When what the Mac serves changes, as once terminals and the task's browser were turned on or
 * off there, the window is drawn again with what it serves now; what the store holds, such as
 * drafts, stays. When the Mac has a newer UI, the page loads itself again (`newerUi.ts`). A
 * `#pair=` code in the address is taken out of it as the window opens, paired or not, so that it
 * is kept in neither the address bar nor the history.
 *
 * Inside the phone app the page is paired by itself, and there is nothing to ask for (`InApp`).
 */
export function RemoteGate({ children }: { children: ReactNode }) {
    const link = api.remote;
    if (link === undefined) {
        return <Ruled>{children}</Ruled>;
    }
    if (link.app !== undefined) {
        return <InApp link={link}>{children}</InApp>;
    }
    return <Linked link={link}>{children}</Linked>;
}

/**
 * The window inside the phone app, there from the app's first word on. That is a message within the
 * phone, which takes moments, and says what the window is drawn with: so before it the page is empty
 * and neither shows nor reads anything that the word would change.
 *
 * It does not wait for the Mac, as a link from there can take a while: the window says itself what it
 * waits for. What the Mac serves is known by the time anything of it is shown, since every call waits
 * for that. A newer UI is followed from the start, as the app may bring an older one that it kept.
 */
function InApp({ link, children }: { link: RemoteLink; children: ReactNode }) {
    useEffect(() => followNewerUi(link), [link]);
    const offers = useOffersVersion(link);
    if (!useAppSaid()) {
        return <div className="screens-waiting" />;
    }
    return <Ruled key={offers}>{children}</Ruled>;
}

/**
 * What a page shows once there is anybody to ask, drawn anew by its key with each change of what
 * the Mac serves. From then on the page finds out by which rule it shows views (`viewRule.ts`), so
 * that it is known by the time one is there.
 */
function Ruled({ children }: { children: ReactNode }) {
    useEffect(() => void learnViewRule(), []);
    return children;
}

function Linked({ link, children }: { link: RemoteLink; children: ReactNode }) {
    // Paired already, no pairing screen reads it: the address loses it all the same.
    useEffect(() => void takeCodeInAddress(), []);
    const [standing, setStanding] = useState<Standing>(() =>
        link.paired() ? "reaching" : "unpaired",
    );
    useEffect(
        () => link.onPaired((paired) => setStanding(paired ? "reaching" : "unpaired")),
        [link],
    );
    useEffect(() => {
        if (standing !== "reaching") {
            return;
        }
        let current = true;
        link.connect().then(
            () => current && setStanding("paired"),
            // A token refused has lost pairing meanwhile, which says so itself.
            (error: unknown) => current && link.paired() && setStanding({ problem: String(error) }),
        );
        return () => {
            current = false;
        };
    }, [link, standing]);
    // Only a page that shows the window: the pairing screen's own code is typed in seconds.
    useEffect(() => (standing === "paired" ? followNewerUi(link) : undefined), [link, standing]);
    const offers = useOffersVersion(link);
    if (standing === "paired") {
        // What shows on the Mac alone, and what is inert, is read as the window is drawn.
        return <Ruled key={offers}>{children}</Ruled>;
    }
    if (standing === "unpaired") {
        return <PairScreen link={link} />;
    }
    return (
        <main className="pair-screen">
            <div className="pair-card">
                <img src={icon} alt="" width={64} height={64} />
                {standing === "reaching" ? (
                    <p className="pair-said" role="status">
                        Reaching Swarmed on the Mac…
                    </p>
                ) : (
                    <>
                        <p className="pair-said" role="alert">
                            Swarmed on the Mac could not be reached: {standing.problem}
                        </p>
                        <button
                            type="button"
                            className="button button-primary"
                            onClick={() => setStanding("reaching")}
                        >
                            Try again
                        </button>
                    </>
                )}
            </div>
        </main>
    );
}

/** Counts the changes the Mac told of what it serves, to draw the window again on each. */
function useOffersVersion(link: RemoteLink): number {
    const [version, setVersion] = useState(0);
    useEffect(() => link.onOffersChanged(() => setVersion((count) => count + 1)), [link]);
    return version;
}

/** The code the address carried in `#pair=`, taken once: the address then loses it. */
let codeInAddress: string | null | undefined;

/**
 * The pairing code the page was opened with, from its address's fragment, which is never sent
 * to the Mac. The fragment is dropped from the address once read, so that it is neither kept
 * in the history nor shown again.
 */
function takeCodeInAddress(): string {
    if (codeInAddress === undefined) {
        codeInAddress = pairCodeIn(window.location.hash);
        if (codeInAddress !== null) {
            const { pathname, search } = window.location;
            window.history.replaceState(window.history.state, "", `${pathname}${search}`);
        }
    }
    return codeInAddress ?? "";
}

/**
 * Pairs this browser with the Mac: the one-time code Settings → Remote access shows on the Mac
 * (filled in when the page was opened by its address or QR code), and a name to know this
 * device by there. What the Mac refuses is said under the fields, in its words.
 */
export function PairScreen({ link }: { link: RemoteLink }) {
    const [code, setCode] = useState(takeCodeInAddress);
    const [name, setName] = useState(() => deviceNameGuess(window.navigator.userAgent));
    const [pairing, setPairing] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const ready = typedCode(code) !== "" && name.trim() !== "" && !pairing;
    const submit = (event: FormEvent) => {
        event.preventDefault();
        if (!ready) {
            return;
        }
        setPairing(true);
        setProblem(null);
        link.pair(typedCode(code), name.trim()).catch((error: unknown) => {
            setProblem(String(error));
            setPairing(false);
        });
    };
    return (
        <main className="pair-screen">
            <form className="pair-card" onSubmit={submit} aria-labelledby="pair-title">
                <img src={icon} alt="" width={64} height={64} />
                <h1 id="pair-title" className="pair-title">
                    Pair this browser with your Mac
                </h1>
                <p className="pair-hint">
                    In Swarmed on the Mac, open Settings → Remote access and choose Pair a device.
                    Where <code>swarmed serve</code> serves without the app, run{" "}
                    <code>swarmed device pair</code> in a terminal there. Type the code you are
                    given, or open its address on this device.
                </p>
                <label className="pair-field">
                    <span>Code</span>
                    <input
                        className="key-input mono pair-code"
                        value={code}
                        onChange={(event) => setCode(event.target.value)}
                        autoComplete="one-time-code"
                        autoCapitalize="characters"
                        autoCorrect="off"
                        spellCheck={false}
                        maxLength={16}
                        placeholder="K7PQ3MWX"
                    />
                </label>
                <label className="pair-field">
                    <span>This device's name</span>
                    <input
                        className="key-input"
                        value={name}
                        onChange={(event) => setName(event.target.value)}
                        autoCorrect="off"
                        maxLength={60}
                    />
                </label>
                <button type="submit" className="button button-primary" disabled={!ready}>
                    {pairing ? "Pairing…" : "Pair"}
                </button>
                {/* Its room is kept, so that the form does not move when the Mac answers. */}
                <p className="pair-said" role="status" data-refused={problem !== null}>
                    {problem}
                </p>
                <p className="pair-hint">
                    Once paired, this browser reads every conversation, sends messages, answers
                    permission requests and starts tasks, until the Mac revokes it in Settings, or
                    with <code>swarmed device revoke</code> in a terminal there.
                </p>
            </form>
        </main>
    );
}
