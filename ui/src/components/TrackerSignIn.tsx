import { useEffect, useState } from "react";
import { api } from "../api";
import type { Tracker, TrackerSignIn } from "../api/types";
import { problemOf } from "../branchPrefix";
import { signInSaid, trackerWords } from "../issues";
import { useStore } from "../store";
import { Skeleton } from "./Skeleton";

/**
 * Signing in to a tracker's MCP server: the core begins it and gives an address, which opens in
 * the browser, then waits for the browser to come back, at most five minutes. `onSignedIn` is
 * called with the sign-in once it did. While it waits, `waiting` says for which tracker.
 */
function useSignIn(onSignedIn: (signIn: TrackerSignIn) => void) {
    const [waiting, setWaiting] = useState<Tracker | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const signIn = async (tracker: Tracker) => {
        setWaiting(tracker);
        setProblem(null);
        try {
            const begun = await api.trackerSignInStart(tracker);
            await api.openLink(begun.url);
            onSignedIn(await api.trackerSignInFinish(begun.id));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setWaiting(null);
        }
    };
    return { waiting, problem, signIn };
}

interface ButtonProps {
    tracker: Tracker;
    onSignedIn(signIn: TrackerSignIn): void;
    /** The main button where signing in is what the place is waiting on. */
    primary?: boolean;
}

/**
 * "Sign in to Linear" (or Jira): opens the tracker's sign-in in the browser and waits for it,
 * saying so on the button, as wide either way, with a mark that moves while it waits. Why it
 * did not sign in is said beside it.
 */
export function SignInButton({ tracker, onSignedIn, primary }: ButtonProps) {
    const { waiting, problem, signIn } = useSignIn(onSignedIn);
    const busy = waiting !== null;
    const name = trackerWords(tracker);
    return (
        <span className="sign-in">
            <button
                type="button"
                className={
                    primary ? "button button-primary sign-in-button" : "button sign-in-button"
                }
                disabled={busy}
                title={`Opens ${name}'s sign-in in your browser; Swarmed keeps it in the macOS Keychain`}
                onClick={() => void signIn(tracker)}
            >
                <span className="sign-in-label" aria-hidden={busy}>
                    Sign in to {name}
                </span>
                <span className="sign-in-label" aria-hidden={!busy}>
                    <span className="sign-in-mark" aria-hidden="true" />
                    Waiting for the browser…
                </span>
            </button>
            {problem !== null && <span className="sign-in-problem">{problem}</span>}
        </span>
    );
}

/** Each tracker's sign-in, as read for Settings; `null` while it is read. */
function useSignIns() {
    const report = useStore((state) => state.report);
    const [signIns, setSignIns] = useState<TrackerSignIn[] | null>(null);
    const read = () => api.trackerSignIns().then(setSignIns).catch(report);
    // biome-ignore lint/correctness/useExhaustiveDependencies: read once, when the settings open
    useEffect(() => {
        void read();
    }, []);
    return { signIns, read };
}

/** The trackers Settings lists, in order, while their sign-ins are read. */
const TRACKERS: Tracker[] = ["linear", "jira"];

/**
 * Settings' Issue trackers: whether Swarmed is signed in to Linear's and Atlassian's MCP
 * servers, and as whom, with a way to sign in or out of each. A row as tall as a read one holds
 * its room while the sign-ins are read.
 */
export function IssueTrackers() {
    const { signIns, read } = useSignIns();
    return (
        <section className="settings-group" aria-label="Issue trackers">
            <h3>Issue trackers</h3>
            <p className="settings-hint">
                A repository can take its issues from a Linear team or a Jira project instead of
                GitHub (Issues from, in its Issues view). Swarmed reads them through Linear's and
                Atlassian's own MCP servers, read only, signed in once in your browser; the sign-in
                stays in the macOS Keychain and is never handed to an agent.
            </p>
            {signIns === null
                ? TRACKERS.map((tracker) => <SignInRowSkeleton key={tracker} tracker={tracker} />)
                : signIns.map((signIn) => (
                      <SignInRow key={signIn.tracker} signIn={signIn} onChange={read} />
                  ))}
        </section>
    );
}

/** A tracker's row while its sign-in is read: its name, and a bar where what it says will be. */
function SignInRowSkeleton({ tracker }: { tracker: Tracker }) {
    return (
        <div className="key-row tracker-row" aria-busy="true">
            <div className="key-name">
                <p className="settings-label">{trackerWords(tracker)}</p>
                <p className="settings-hint">
                    <Skeleton width="14ch" />
                </p>
            </div>
        </div>
    );
}

/** A tracker's sign-in, with Sign in while signed out and Sign out while signed in. */
function SignInRow({ signIn, onChange }: { signIn: TrackerSignIn; onChange(): void }) {
    const report = useStore((state) => state.report);
    const name = trackerWords(signIn.tracker);
    const signOut = () => api.trackerSignOut(signIn.tracker).then(onChange).catch(report);
    return (
        <div className="key-row tracker-row">
            <div className="key-name tracker-name">
                <p className="settings-label">{name}</p>
                <p className="settings-hint">{signInSaid(signIn)}</p>
            </div>
            {signIn.who === null ? (
                <SignInButton tracker={signIn.tracker} onSignedIn={onChange} />
            ) : (
                <button type="button" className="button" onClick={signOut}>
                    Sign out
                </button>
            )}
        </div>
    );
}
