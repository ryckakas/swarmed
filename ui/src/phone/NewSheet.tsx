import { type ReactNode, useState } from "react";
import { type Choice, choiceRuns, matchingChoices } from "../autocomplete";
import { BackIcon } from "../components/IconButton";
import { ProviderMark } from "../components/ProviderMark";
import { TaskIcon } from "../components/TreeParts";
import { placeKey } from "../phoneNew";
import { iconForAgent } from "../providerIcons";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { type PlaceOffered, placesOffered } from "./newPlaces";
import { type Setting, settingsOf } from "./newSettings";
import { PlaceIcon } from "./PlaceIcon";
import { Sheet, SheetRow } from "./Sheet";
import type { New } from "./useNew";

// The sheets of New: where it starts something, on which agent, and its settings. Nothing in them
// needs the Mac, as what is chosen is kept here until Start is pressed.

interface Props {
    now: New;
    onClose(): void;
}

/** A list to choose one of. */
export interface List {
    title: string;
    choices: Choice[];
    /** The value of the one chosen; `null` for a list of which none is. */
    value: string | null;
    /** What stands before a choice, by its value; none where the rows are words alone. */
    marks?: Record<string, ReactNode>;
    /** Whether none can be chosen for now, which the sheet says itself. */
    busy?: boolean;
    /** Whether it can be searched however short it is, as one still being read may grow. */
    searched?: boolean;
    choose(value: string): void;
}

/** A list longer than this can be searched, and shows no more of itself until one does. */
const LONG = 30;

/** Where New starts something. The words in its box go along (`goesAlong`). */
export function WhereSheet({ now, onClose }: Props) {
    const words = useWords();
    const state = useStore();
    const { homes, tasks } = placesOffered(state, now.place, words);
    const all = [...homes, ...tasks];
    const choice = ({ key, label, note }: PlaceOffered): Choice => ({
        value: key,
        label,
        ...(note === null ? {} : { hint: note }),
    });
    const group = `${capitalized(words.session)} in a ${words.terms.task} that is there`;
    return (
        <ListSheet
            list={{
                title: "Where",
                choices: [...homes.map(choice), ...tasks.map((one) => ({ ...choice(one), group }))],
                value: placeKey(now.place),
                marks: Object.fromEntries([
                    ...homes.map(({ key, kind }) => [key, <PlaceIcon key={key} kind={kind} />]),
                    ...tasks.map(({ key, kind }) => [key, <TaskIcon key={key} kind={kind} />]),
                ]),
                choose: (value) => {
                    const chosen = all.find(({ key }) => key === value);
                    onClose();
                    if (chosen) {
                        state.showPhoneNew(chosen.place);
                    }
                },
            }}
            onClose={onClose}
        />
    );
}

/** Which agent it runs on. A model is of its agent, so another agent starts on its own default. */
export function AgentSheet({ now, onClose }: Props) {
    const words = useWords();
    const chooseNew = useStore((state) => state.chooseNew);
    const { agents, notInstalled } = now.read;
    return (
        <ListSheet
            list={{
                title: capitalized(words.terms.agent),
                choices: agents.map(({ id, name }) => ({
                    value: id,
                    label: name,
                    ...(notInstalled.includes(id) ? { hint: "Not installed on the Mac" } : {}),
                })),
                value: now.choices.agent,
                marks: Object.fromEntries(
                    agents.map(({ id }) => [id, <ProviderMark key={id} icon={iconForAgent(id)} />]),
                ),
                choose: (agent) => {
                    chooseNew(now.place, { agent, model: "" });
                    onClose();
                },
            }}
            onClose={onClose}
        />
    );
}

function ListSheet({ list, onClose }: { list: List; onClose(): void }) {
    const [typed, setTyped] = useState("");
    return (
        <Sheet title={list.title} local={true} moved={movedIn(list, typed)} onClose={onClose}>
            <Choices list={list} typed={typed} onType={setTyped} />
        </Sheet>
    );
}

/**
 * All that is chosen beside the place and the agent, each on a row that leads to its choices, and
 * those back to the rows. It is one sheet all along, so that Back closes it whatever it shows.
 */
export function SettingsSheet({ now, onClose }: Props) {
    const words = useWords();
    const chooseNew = useStore((state) => state.chooseNew);
    const [view, setView] = useState<Setting["id"] | null>(null);
    const [typed, setTyped] = useState("");
    const settings = settingsOf(now.choices, now.read, words);
    // One that is not offered any more, as another model takes no effort, leads back by itself.
    const setting = settings.find(({ id, held }) => id === view && held === null);
    const show = (next: Setting["id"] | null) => {
        setTyped("");
        setView(next);
    };
    if (setting === undefined) {
        return (
            <Sheet
                title="Settings"
                local={true}
                view="settings"
                moved={settings.map(({ id }) => id).join(" ")}
                onClose={onClose}
            >
                {settings.map(({ id, label, said, held }) => (
                    <SheetRow
                        key={id}
                        label={label}
                        note={said}
                        off={held}
                        onPress={() => show(id)}
                    />
                ))}
            </Sheet>
        );
    }
    const list: List = {
        title: setting.label,
        choices: setting.choices,
        value: setting.value,
        searched: setting.id === "branch",
        choose: (value) => {
            chooseNew(now.place, setting.change(value));
            show(null);
        },
    };
    return (
        <Sheet
            title={list.title}
            local={true}
            view={setting.id}
            moved={movedIn(list, typed)}
            onClose={onClose}
        >
            <SheetRow icon={<BackIcon />} label="All settings" onPress={() => show(null)} />
            <Choices list={list} typed={typed} onType={setTyped} />
        </Sheet>
    );
}

/** What of `list` is on its rows with `typed` in its field, and how many there are of those. */
function shownOf({ choices }: List, typed: string): { shown: Choice[]; many: number } {
    const matching = matchingChoices(choices, typed);
    return { shown: matching.slice(0, LONG), many: matching.length };
}

/** What the rows of `list` stand by: a hint is a line more, and can come after its row. */
export function movedIn(list: List, typed: string): string {
    const { shown } = shownOf(list, typed);
    return shown.map(({ value, hint }) => `${value}${hint === undefined ? "" : " +"}`).join("\n");
}

/** The choices of `list`, the one chosen marked, under a field to find one with where they are many. */
export function Choices(props: { list: List; typed: string; onType(typed: string): void }) {
    const { list, typed, onType } = props;
    const { shown, many } = shownOf(list, typed);
    const searched = list.searched || list.choices.length > LONG;
    return (
        <>
            {searched && <Find what={list.title} typed={typed} onType={onType} />}
            {choiceRuns(shown).map(({ heading, from, choices }) => (
                <div key={from}>
                    {heading !== null && <h3 className="phone-new-group">{heading}</h3>}
                    {choices.map(({ value, label, hint }) => (
                        <SheetRow
                            key={value}
                            mark={list.marks?.[value]}
                            label={label}
                            {...(hint === undefined ? {} : { note: hint })}
                            {...(list.value === null ? {} : { chosen: value === list.value })}
                            busy={list.busy ?? false}
                            onPress={() => list.choose(value)}
                        />
                    ))}
                </div>
            ))}
            {searched && (
                <p className="phone-new-found" role="status">
                    {foundSaid(shown.length, many)}
                </p>
            )}
        </>
    );
}

function foundSaid(shown: number, many: number): string {
    if (many === 0) {
        return "Nothing by that name.";
    }
    return many > shown ? `${shown} of ${many}. Type more of its name to find another.` : "";
}

/** The field a long list is searched with. It takes no focus by itself, as few need it. */
function Find(props: { what: string; typed: string; onType(typed: string): void }) {
    return (
        <div className="phone-new-find">
            <input
                type="search"
                className="key-input"
                enterKeyHint="done"
                aria-label={`Find by name: ${props.what}`}
                placeholder="Find by name"
                autoComplete="off"
                autoCapitalize="off"
                autoCorrect="off"
                spellCheck={false}
                value={props.typed}
                onChange={(event) => props.onType(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                        event.currentTarget.blur();
                    }
                }}
            />
        </div>
    );
}
