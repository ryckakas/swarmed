import { useEffect, useState } from "react";
import { api } from "../api";
import type { BrowserDisplay, BrowserLocalNetwork, BrowserSetup, Settings } from "../api/types";
import { MAX_IDLE_MINUTES, minutesWithin } from "../browser";
import { askSitesLabel, LOCAL_NETWORK_LABEL, SITE_WAIT_MINUTES } from "../browserSites";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { BrowserSites } from "./BrowserSites";
import { Picker } from "./Picker";
import { Segmented } from "./Segmented";
import { Row } from "./SettingsRow";
import { Switch } from "./Switch";

/** Where a task's browser can be shown, as the menu names each. */
const DISPLAYS: [BrowserDisplay, string][] = [
    ["pane", "In the pane"],
    ["window", "In a window of its own"],
];

/** How a site on the local network is treated, as the choice names each. */
const LOCAL_NETWORK: [BrowserLocalNetwork, string][] = [
    ["ask", "Ask"],
    ["allow", "Allow"],
];

/**
 * Which browser the tasks' own Chrome runs on, and when one that sits unused is stopped; then
 * which sites agents may open there without asking, and the lists of those allowed and refused.
 */
export function BrowserSettings({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const [setup, setSetup] = useState<BrowserSetup | null>(null);
    const [program, setProgram] = useState(settings.browser_program);
    const [minutes, setMinutes] = useState(String(settings.browser_idle_minutes));
    // biome-ignore lint/correctness/useExhaustiveDependencies: looked for again when the program changes
    useEffect(() => {
        api.browserSetup().then(setSetup, () => setSetup(null));
    }, [settings.browser_program]);
    const keepProgram = () => {
        if (program.trim() !== settings.browser_program) {
            void change(api, { browser_program: program.trim() });
        }
    };
    const keepMinutes = () => {
        const kept = minutesWithin(minutes);
        setMinutes(String(kept));
        if (kept !== settings.browser_idle_minutes) {
            void change(api, { browser_idle_minutes: kept });
        }
    };
    const found = setup?.name ? `Runs on ${setup.name}.` : "None was found on this machine.";
    return (
        <section className="settings-group" aria-label="Browser">
            <h3>Browser</h3>
            <p className="aside">
                Each {words.terms.task} can have a Chrome of its own, shown beside its sessions,
                with a profile of its own: what is signed in to there stays with the{" "}
                {words.terms.task}, and goes when it is removed.
            </p>
            <Row
                label="Program"
                hint={`${found} Empty: the first of Google Chrome, Chromium, Microsoft Edge and Brave that is installed.`}
            >
                <input
                    className="key-input mono browser-program"
                    aria-label="The browser's program"
                    placeholder="Found by itself"
                    spellCheck={false}
                    value={program}
                    onChange={(event) => setProgram(event.target.value)}
                    onBlur={keepProgram}
                    onKeyDown={(event) => event.key === "Enter" && keepProgram()}
                />
            </Row>
            <Row
                label="Show it"
                hint={`In the pane, Swarmed draws pictures of the page beside the conversation. In a window of its own, Chrome draws the page itself, as sharp and smooth as any Chrome, and the pane lists its tabs and brings the window forward. Either way it is the same Chrome, and agents' browser tools act in it. A browser that runs keeps its way until it starts again.`}
            >
                <Picker
                    label="Where a task's browser is shown"
                    value={settings.browser_display}
                    onChange={(value) =>
                        void change(api, { browser_display: value as BrowserDisplay })
                    }
                    options={DISPLAYS}
                />
            </Row>
            <Row
                label="Stop when unused"
                hint={`A ${words.terms.task}'s browser that nobody looked at or used for this many minutes is stopped; 0 to leave it running until the ${words.terms.task} is put away or Swarmed quits. It starts again when its pane opens. One in a window of its own is never stopped for this.`}
            >
                <span className="rule-days">
                    <input
                        className="key-input mono rule-days-count"
                        aria-label="Stop a browser unused for this many minutes"
                        type="number"
                        inputMode="numeric"
                        min={0}
                        max={MAX_IDLE_MINUTES}
                        step={5}
                        value={minutes}
                        onChange={(event) => setMinutes(event.target.value)}
                        onBlur={keepMinutes}
                        onKeyDown={(event) => event.key === "Enter" && keepMinutes()}
                    />
                    <span className="rule-days-unit">minutes</span>
                </span>
            </Row>
            <AskBeforeSites settings={settings} />
            <Row
                label={LOCAL_NETWORK_LABEL}
                hint={`With asking on, a site on your local network, such as a router's page or a machine at 192.168.1.20, is asked about like any new site, or allowed without asking. A ${words.terms.task}'s own addresses, localhost among them, always open.`}
            >
                <Segmented
                    label={LOCAL_NETWORK_LABEL}
                    value={settings.browser_local_network}
                    onChange={(value) =>
                        void change(api, { browser_local_network: value as BrowserLocalNetwork })
                    }
                    options={LOCAL_NETWORK}
                />
            </Row>
            <BrowserSites />
        </section>
    );
}

/**
 * Asking before agents open a new site, off unless turned on, with what it changes: a trade-off,
 * so each cost is said beside the switch.
 */
function AskBeforeSites({ settings }: { settings: Settings }) {
    const words = useWords();
    const change = useStore((state) => state.changeSettings);
    const { agent, agents, task } = words.terms;
    const label = askSitesLabel(words);
    return (
        <div className="settings-row">
            <div>
                <p className="settings-label">{label}</p>
                <p className="settings-hint">
                    The {agents}' browser tools open a site on no list only once you allow it, in a
                    card in the session that went there. What this changes:
                </p>
                <ul className="settings-hint browser-sites-changes">
                    <li>A first visit to a site waits for you.</li>
                    <li>A page that redirects may ask more than once, a site at a time.</li>
                    <li>
                        The {agent}'s work in that tab waits until you answer, up to{" "}
                        {SITE_WAIT_MINUTES} minutes; a site refused or not answered does not open.
                    </li>
                    <li>
                        Service workers are off in the tabs {agents} use, so a site that relies on
                        one may behave differently there.
                    </li>
                </ul>
                <p className="settings-hint">
                    A {task}'s own addresses, localhost among them, always open. This guards the{" "}
                    {task}'s browser, what is signed in to there and the pages read through it, not
                    the {agent}'s commands, which still reach any site.
                </p>
            </div>
            <Switch
                label={label}
                checked={settings.browser_sites === "ask"}
                onChange={(on) => void change(api, { browser_sites: on ? "ask" : "open" })}
            />
        </div>
    );
}
