import { useEffect, useState } from "react";
import { muteRow } from "../actions";
import { api } from "../api";
import type { NotifyLevel, Settings } from "../api/types";
import {
    chosenSound,
    levelOf,
    mutedRepositories,
    soundChoices,
    withNotifyLevel,
} from "../notifyLevels";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { NOTICE_KINDS, NOTIFY_LEVELS } from "./options";
import { Picker } from "./Picker";
import { Segmented } from "./Segmented";
import { Row } from "./SettingsRow";

/**
 * Notifications, a part of the Sessions tab: whether the system notifies at all; how loudly each
 * kind of notice does, with the sound, quietly into the notification centre, or not at all; the
 * one sound they play; and the repositories muted. With the switch off nothing notifies, so the
 * kinds' choices wait, greyed out, as they are kept. A kind never chosen notifies with sound.
 */
export function NotificationSettings({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const off = !settings.notifications;
    const choose = (kind: (typeof NOTICE_KINDS)[number][0], level: NotifyLevel) =>
        void change(api, { notify: withNotifyLevel(settings.notify, kind, level) });
    return (
        <section className="settings-group" aria-label="Notifications">
            <h3>Notifications</h3>
            <p className="settings-hint">
                Sound shows a banner and plays the sound chosen below. Quiet puts the notice in the
                notification centre with no sound and no lit screen. Off sends none. None shows
                while Swarmed's window is in front, and agents can only propose a change here.
            </p>
            <Row
                label="Send notifications"
                hint="The system tells you when something below happens while Swarmed is in the background. Off, nothing does, whatever is chosen. The app's icon always counts what waits for you."
            >
                <input
                    type="checkbox"
                    aria-label="Send notifications"
                    checked={settings.notifications}
                    onChange={(event) => void change(api, { notifications: event.target.checked })}
                />
            </Row>
            {NOTICE_KINDS.map(([kind, label, hint]) => (
                <Row key={kind} label={label} hint={hint}>
                    <Segmented
                        label={`${label}: how it notifies`}
                        value={levelOf(settings, kind)}
                        onChange={(level) => choose(kind, level as NotifyLevel)}
                        options={NOTIFY_LEVELS}
                        disabled={off}
                    />
                </Row>
            ))}
            <NotificationSound settings={settings} />
            <MutedRepositories />
        </section>
    );
}

/**
 * The sounds this Mac has, asked for once the row is shown: the app reads them from the system's
 * folder. `null` while they are read; none where they could not be, which leaves the system's
 * own, none and the one chosen.
 */
function useSounds(): string[] | null {
    const [sounds, setSounds] = useState<string[] | null>(null);
    useEffect(() => {
        // Only an answer for the row still shown.
        let current = true;
        const heard = (names: string[]) => {
            if (current) {
                setSounds(names);
            }
        };
        api.notifySounds().then(heard, () => heard([]));
        return () => {
            current = false;
        };
    }, []);
    return sounds;
}

/**
 * The one sound every notice with sound plays, and Try, which sends a notice with the sound
 * chosen now. The menu shows the sound chosen while the others are read, as wide as after, so
 * nothing moves when they come.
 */
function NotificationSound({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const report = useStore((state) => state.report);
    const sounds = useSounds();
    const chosen = chosenSound(sounds, settings.notify_sound);
    return (
        <Row
            label="Notification sound"
            hint="What every notice with sound plays. A sound this Mac lacks plays the system's. Try sends one notice now with the sound chosen, even while Swarmed's window is in front."
        >
            <span className="notify-sound" aria-busy={sounds === null}>
                <Picker
                    label="Notification sound"
                    value={chosen}
                    onChange={(notify_sound) => void change(api, { notify_sound })}
                    options={soundChoices(sounds, settings.notify_sound)}
                    className="notify-sound-picker"
                />
                <button
                    type="button"
                    className="button"
                    aria-label="Try the notification sound"
                    onClick={() => void api.notifyTry(chosen).catch(report)}
                >
                    Try
                </button>
            </span>
        </Row>
    );
}

/**
 * The repositories whose notices are muted, each with Unmute. One is muted with the bell on its
 * row in the sidebar, which this row says where to find.
 */
function MutedRepositories() {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const muted = mutedRepositories(projects);
    const { repository, repositories } = words.terms;
    return (
        <Row
            label={`Muted ${repositories}`}
            hint={`None of a muted ${repository}'s notices show, Needs you included. Mute one with the bell on its row in the sidebar. Its sessions still count on the app's icon and in the inbox.`}
        >
            {muted.length === 0 ? (
                <span className="settings-hint">None</span>
            ) : (
                <ul
                    className="muted-repositories"
                    aria-label={capitalized(`muted ${repositories}`)}
                >
                    {muted.map((project) => (
                        <li key={project.id} className="muted-repository">
                            <span className="muted-repository-name">{project.name}</span>
                            <button
                                type="button"
                                className="button"
                                aria-label={`Unmute notifications of ${project.name}`}
                                onClick={() => void muteRow(project.name, false)}
                            >
                                Unmute
                            </button>
                        </li>
                    ))}
                </ul>
            )}
        </Row>
    );
}
