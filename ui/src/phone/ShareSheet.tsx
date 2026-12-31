import { type ReactNode, useContext, useState } from "react";
import { api } from "../api";
import type { AppShares } from "../api/client";
import type { Project } from "../api/types";
import { BackLayers } from "../back";
import { CHATS, placeName } from "../chats";
import { BackIcon, CloseIcon } from "../components/IconButton";
import { Incubating } from "../components/Incubating";
import { Skeleton } from "../components/Skeleton";
import { TaskIcon } from "../components/TreeParts";
import { useAppHost } from "../phoneApp";
import { type NewPlace, startHeld, wordsAt } from "../phoneNew";
import { openTasks } from "../putAway";
import { isEmpty } from "../sending";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized, type Words } from "../wording";
import { Choices, type List, movedIn } from "./NewSheet";
import { type PlaceOffered, placesOffered } from "./newPlaces";
import { useOpening } from "./Opening";
import { PlaceIcon } from "./PlaceIcon";
import { Sheet, SheetRow } from "./Sheet";
import { closeShare, dropShare, type Goal, putShare, useShare, whatWaits } from "./share";
import "./share.css";

/** Said of a place that holds text or photos already. */
const BELOW = "Goes below what is there already.";

/**
 * Asks where something goes that another app shared (`share.ts`), once at the screens' root, as it
 * comes whatever is on them: a new chat, a new task, or one of the sessions there are. What is in it
 * is shown nowhere before that, as nobody has looked at it. It needs nothing of the Mac: a message is
 * written here, and sent when the user presses Send.
 *
 * It is one sheet all along, whatever it shows, so that Back closes it, and the share goes on to wait.
 */
export function ShareSheet() {
    const asked = useShare((state) => state.asked);
    const shares = api.remote?.app?.shares;
    // Opened for another share it starts again.
    return asked && shares ? <Asks key={asked.share.id} shares={shares} /> : null;
}

function Asks({ shares }: { shares: AppShares }) {
    const asked = useShare((state) => state.asked);
    const host = useAppHost();
    const layers = useContext(BackLayers);
    const [view, setView] = useState<"where" | "home" | "drop">("where");
    const [typed, setTyped] = useState("");
    const places = usePlaces();
    if (asked === null || layers === null) {
        return null;
    }
    const { share, going, problem } = asked;
    const goes = (goal: Goal) => {
        setView("where");
        void putShare(shares, layers, goal);
    };
    const said = going ? "Getting it from the phone app…" : whatWaits(share);
    const list = listOf(places, going, goes);
    const sheet = {
        local: true,
        view,
        problem,
        moved: [said, movedIn(list, typed), places.homes.length].join("\n"),
        onClose: () => closeShare(shares),
    };
    if (view === "drop") {
        return (
            <Sheet {...sheet} title="Drop it?">
                <Said>
                    {whatWaits(share)} This deletes what waits on this phone, and nothing else.
                </Said>
                <SheetRow icon={<CloseIcon />} label="Drop it" onPress={() => dropShare(shares)} />
                <SheetRow icon={<BackIcon />} label="Keep it" onPress={() => setView("where")} />
            </Sheet>
        );
    }
    if (view === "home") {
        return (
            <Sheet {...sheet} title={places.newTask}>
                <SheetRow icon={<BackIcon />} label="All places" onPress={() => setView("where")} />
                {places.homes.map((home) => (
                    <PlaceRow key={home.key} place={home} label={home.label} onPress={goes} />
                ))}
            </Sheet>
        );
    }
    return (
        <Sheet {...sheet} title={host === null ? "Where does it go?" : `Where on ${host.name}?`}>
            <Said>
                {going && <Incubating />}
                {going ? said : `${said} Choose a message to add this to. Nothing is sent.`}
            </Said>
            {places.areRead ? (
                <>
                    <NewRows
                        places={places}
                        busy={going}
                        onPress={goes}
                        onMore={() => setView("home")}
                    />
                    <Choices list={list} typed={typed} onType={setTyped} />
                </>
            ) : (
                <RowsToCome />
            )}
            <SheetRow
                icon={<CloseIcon />}
                label="Drop it"
                note="If you did not share this, or no longer want it."
                busy={going}
                onPress={() => setView("drop")}
            />
        </Sheet>
    );
}

function Said({ children }: { children: ReactNode }) {
    return (
        <p className="phone-share-said" role="status">
            {children}
        </p>
    );
}

/** What of New a share can go to. */
interface NewOffered extends PlaceOffered {
    /** Why nothing can be added there for now. */
    off: string | null;
    /** Whether words typed there wait to be sent. */
    typed: boolean;
}

/** A session a share can go to. */
interface SessionOffered {
    id: number;
    title: string;
    /** Where it is, and what is typed there. */
    note: string;
}

interface Places {
    /** Whether there is a listing to choose from. */
    areRead: boolean;
    chat: NewOffered | undefined;
    /** The repositories and groups a task can be started in. */
    homes: NewOffered[];
    sessions: SessionOffered[];
    newChat: string;
    newTask: string;
    /** What the sessions are called. */
    sessionsAre: string;
}

function usePlaces(): Places {
    const words = useWords();
    const state = useStore();
    const areRead = !useOpening();
    const news = placesOffered(state, { home: CHATS }, words).homes.map((offered) => ({
        ...offered,
        off: startHeld(state, offered.place) ? offered.note : null,
        typed: !isEmpty(wordsAt(state, offered.place)),
    }));
    return {
        areRead,
        chat: news.find(({ key }) => key === CHATS),
        homes: news.filter(({ key }) => key !== CHATS),
        sessions: sessionsOffered(state.projects, state.drafts, words),
        newChat: `New ${words.chat}`,
        newTask: words.startTask,
        sessionsAre: capitalized(words.sessions),
    };
}

/**
 * The sessions with a message box, the one at work last first: those of tasks that are put away are
 * left out, as in the list of tasks, and so are helpers, which have a terminal alone.
 */
function sessionsOffered(
    projects: Project[],
    drafts: ReturnType<typeof useStore.getState>["drafts"],
    words: Words,
): SessionOffered[] {
    return projects
        .flatMap((project) =>
            openTasks(project).flatMap((task) =>
                task.sessions.map((session) => ({ session, project, task })),
            ),
        )
        .filter(({ session }) => !session.interactive)
        .sort((one, other) => other.session.active_at - one.session.active_at)
        .map(({ session, project, task }) => {
            const where = `${placeName(project.name, words)} / ${task.name}`;
            const draft = drafts[session.id];
            const typed = draft !== undefined && !isEmpty(draft);
            return {
                id: session.id,
                title: session.title || words.untitled,
                note: typed ? `${where}. ${BELOW}` : where,
            };
        });
}

function listOf(
    { sessions, sessionsAre }: Places,
    busy: boolean,
    goes: (goal: Goal) => void,
): List {
    return {
        title: sessionsAre,
        choices: sessions.map(({ id, title, note }) => ({
            value: String(id),
            label: title,
            hint: note,
            group: sessionsAre,
        })),
        value: null,
        busy,
        choose: (value) => goes({ session: Number(value) }),
    };
}

interface NewRowsProps {
    places: Places;
    busy: boolean;
    onPress(goal: { place: NewPlace }): void;
    /** Leads to the repositories, where there are several. */
    onMore(): void;
}

/** What can be started with it. */
function NewRows({ places, busy, onPress, onMore }: NewRowsProps) {
    const { chat, homes, newChat, newTask } = places;
    const [only] = homes;
    return (
        <>
            {chat && <PlaceRow place={chat} label={newChat} busy={busy} onPress={onPress} />}
            {homes.length === 1 && only && (
                <PlaceRow
                    place={only}
                    label={`${newTask} in ${only.label}`}
                    busy={busy}
                    onPress={onPress}
                />
            )}
            {homes.length > 1 && (
                <SheetRow
                    mark={<TaskIcon kind="repository" />}
                    label={`${newTask}…`}
                    busy={busy}
                    onPress={onMore}
                />
            )}
        </>
    );
}

interface PlaceRowProps {
    place: NewOffered;
    label: string;
    busy?: boolean;
    onPress(goal: { place: NewPlace }): void;
}

function PlaceRow({ place, label, busy = false, onPress }: PlaceRowProps) {
    return (
        <SheetRow
            mark={<PlaceIcon kind={place.kind} />}
            label={label}
            {...(place.typed ? { note: BELOW } : {})}
            off={place.off}
            busy={busy}
            onPress={() => onPress({ place: place.place })}
        />
    );
}

/** The rows' room, until there is a listing to draw them from. */
function RowsToCome() {
    return (
        <div aria-busy="true">
            {["60%", "48%", "66%", "54%"].map((width) => (
                <div key={width} className="phone-sheet-row" aria-hidden="true">
                    <span className="phone-row-text">
                        <Skeleton width={width} />
                        <span className="phone-row-note">
                            <Skeleton width="38%" />
                        </span>
                    </span>
                </div>
            ))}
        </div>
    );
}
