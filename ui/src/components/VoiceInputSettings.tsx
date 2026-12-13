import { useEffect, useState } from "react";
import { api } from "../api";
import type { Settings } from "../api/types";
import { languageChoices } from "../dictation";
import { writtenHotkey } from "../hotkeys";
import { useStore } from "../store";
import { Picker } from "./Picker";
import { Row } from "./SettingsRow";

/**
 * The languages this Mac recognises on the device, asked for once the row is shown: asking
 * starts a process in the app, so it is not done before. `null` while they are read; none
 * where they could not be, which leaves the system's language and the one chosen.
 */
function useLanguages(asked: boolean): string[] | null {
    const [languages, setLanguages] = useState<string[] | null>(null);
    useEffect(() => {
        if (!asked) {
            return;
        }
        // Only an answer for the row still shown.
        let current = true;
        const heard = (ids: string[]) => {
            if (current) {
                setLanguages(ids);
            }
        };
        api.dictationLanguages().then(heard, () => heard([]));
        return () => {
            current = false;
        };
    }, [asked]);
    return languages;
}

/**
 * Voice input: whether the message box offers it, and the language it hears. Where this Mac
 * cannot listen the row says so in place of its controls. The language menu keeps its room
 * while the languages are read, so nothing moves when they come.
 */
export function VoiceInputRow({ settings }: { settings: Settings }) {
    const change = useStore((state) => state.changeSettings);
    const available = useStore((state) => state.dictationAvailable === true);
    const languages = useLanguages(available);
    if (!available) {
        return (
            <Row
                label="Voice input"
                hint="Not available here: voice input needs macOS 13 or later, in a Swarmed built with its recogniser."
            >
                {null}
            </Row>
        );
    }
    const held = writtenHotkey("dictate");
    return (
        <Row
            label="Voice input"
            hint={`Say what to write instead of typing it: the microphone beside Attach files, or hold ${held} in the message box. Speech is recognised on this Mac and the sound never leaves it; a language without a model here is refused, never sent away. What is heard goes into the box, and nothing is sent until you send it. Agents cannot change this. Allowing the microphone lets programs Swarmed starts, agents' commands among them, use it too, as in a terminal.`}
        >
            <span className="voice-settings" aria-busy={languages === null}>
                <input
                    type="checkbox"
                    aria-label="Offer voice input in the message box"
                    checked={settings.voice_input}
                    onChange={(event) => void change(api, { voice_input: event.target.checked })}
                />
                <Picker
                    label="The language voice input hears"
                    value={settings.voice_language}
                    onChange={(voice_language) => void change(api, { voice_language })}
                    options={languageChoices(languages ?? [], settings.voice_language)}
                    className="voice-language"
                />
            </span>
        </Row>
    );
}
