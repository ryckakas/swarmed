import {
    type RefObject,
    useCallback,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
    useSyncExternalStore,
} from "react";
import {
    GAME_KEYS,
    gameScale,
    MASCOT_SIZE,
    mascotShown,
    SCREEN_SIZE,
    takesKeyboard,
} from "../gameLauncher";
import { useStore } from "../store";
import { IconButton, MutedIcon, ReloadIcon, SoundIcon } from "./IconButton";
import { KeyLine } from "./KeyLine";
import { ReloadOffer } from "./ReloadOffer";

type GameModule = typeof import("../game");

// The game is a chunk of its own, fetched the first time New brood shows its mascot and kept
// for the rest of the app's run. Until it arrives, the mascot's and the screen's room is held.
let loading: Promise<GameModule> | null = null;
let loaded: GameModule | null = null;

function loadGame(): Promise<GameModule> {
    loading ??= import("../game").then((module) => {
        loaded = module;
        return module;
    });
    return loading;
}

/** The game's module once it has arrived, `null` until then, and whether it could not be loaded. */
function useGameModule(): { game: GameModule | null; missing: boolean } {
    const [module, setModule] = useState(loaded);
    const [missing, setMissing] = useState(false);
    useEffect(() => {
        if (module) {
            return;
        }
        let mounted = true;
        void loadGame().then(
            (arrived) => {
                if (mounted) {
                    setModule(arrived);
                }
            },
            () => {
                // Tried again the next time New brood opens.
                loading = null;
                if (mounted) {
                    setMissing(true);
                }
            },
        );
        return () => {
            mounted = false;
        };
    }, [module]);
    return { game: module, missing };
}

/** Whether the user asked their system for less motion: the intro then shows its last frame. */
function reducedMotion(): boolean {
    return matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Swarmed, the game, offered above New brood's heading with the swarm's words only: a strip
 * where its trooper plays a short intro each time New brood opens, then stands still, as still
 * means nothing runs. A click on it unfolds the game under it and hands it the keyboard; the
 * strip again, or the panel's fold button, folds it away and gives the keyboard back to the
 * strip. Unfolded or folded is kept in the store, so New brood comes back as it was left.
 *
 * The game pauses by itself, so that it never goes on, or ends, where the player cannot see it
 * or steer it. Folded, or with New brood gone (a task started, a session opened), it is
 * detached, which pauses it. Unfolded, it pauses when its screen loses the keyboard (a click
 * into the box, another window) or the window is hidden, which the game hears itself. It goes
 * on only when the player says so, never by being shown again: coming back to New brood with it
 * unfolded finds it paused, and the keyboard left in the box. The run outlasts the app's run too:
 * the game keeps it on this machine, and after a restart it comes back paused, as here.
 *
 * The panel's head lists the game's keys and holds a button that mutes its sound, as M does in
 * the game; the game keeps the choice and tells the button of a change by M (`watchSound`). Beside
 * it, a button starts a new run, as R does: during a run the game pauses and asks whether the
 * player is sure, on its own screen, and takes the keyboard for the answer.
 *
 * Its code is in `game/`, walled off from the app and reached only through a lazy `import()`,
 * so it costs nothing until New brood shows it. Where it cannot be loaded, the strip's room says
 * so and offers to load the page again, as a part loaded on demand does (`lazyPart.ts`).
 */
export function GameLauncher() {
    const shown = useStore((state) => mascotShown(state.settings?.style));
    return shown ? <Launcher /> : null;
}

function Launcher() {
    const open = useStore((state) => state.gameOpen);
    const setGameOpen = useStore((state) => state.setGameOpen);
    const { game, missing } = useGameModule();
    const mascot = useRef<HTMLButtonElement>(null);
    // Only a click that unfolds hands the game the keyboard: New brood coming back with the
    // game unfolded leaves it in the box.
    const asked = useRef(false);
    const unfold = () => {
        asked.current = true;
        setGameOpen(true);
    };
    const fold = () => {
        setGameOpen(false);
        mascot.current?.focus();
    };
    return (
        <div className="game">
            {missing ? (
                <div className="game-missing">
                    <ReloadOffer said="The game could not be loaded." />
                </div>
            ) : (
                <Mascot game={game} open={open} onClick={open ? fold : unfold} buttonRef={mascot} />
            )}
            {open && <Panel game={game} asked={asked} mascot={mascot} onFold={fold} />}
        </div>
    );
}

interface MascotProps {
    game: GameModule | null;
    open: boolean;
    onClick(): void;
    buttonRef: RefObject<HTMLButtonElement | null>;
}

/** The strip with the trooper in it, which plays its intro once each time it is shown. */
function Mascot({ game, open, onClick, buttonRef }: MascotProps) {
    const canvas = useRef<HTMLCanvasElement>(null);
    useEffect(() => {
        const drawn = canvas.current;
        if (!(game && drawn)) {
            return;
        }
        return game.playIntro(drawn, { still: reducedMotion() });
    }, [game]);
    return (
        <button
            ref={buttonRef}
            type="button"
            className="game-mascot"
            aria-expanded={open}
            aria-label="Play Swarmed"
            title={open ? "Fold Swarmed away" : "Play Swarmed"}
            onClick={onClick}
        >
            <canvas ref={canvas} width={MASCOT_SIZE.width} height={MASCOT_SIZE.height} />
        </button>
    );
}

interface PanelProps {
    game: GameModule | null;
    /**
     * Set when the user unfolded the game just now: it then takes the keyboard, once, unless
     * the user put it elsewhere while the game's code was on its way.
     */
    asked: RefObject<boolean>;
    mascot: RefObject<HTMLButtonElement | null>;
    onFold(): void;
}

/** The unfolded game: its name, its keys and its screen, the game attached while it shows. */
function Panel({ game, asked, mascot, onFold }: PanelProps) {
    const stage = useRef<HTMLDivElement>(null);
    const screen = useRef<HTMLCanvasElement>(null);
    const scale = useScale(stage);
    useEffect(() => {
        const drawn = screen.current;
        if (!(game && drawn)) {
            return;
        }
        const playing = game.theGame();
        playing.attach(drawn);
        if (asked.current) {
            asked.current = false;
            if (takesKeyboard(document.activeElement, mascot.current, document.body)) {
                drawn.focus();
            }
        }
        return () => playing.detach();
    }, [game, asked, mascot]);
    return (
        <section className="game-panel" aria-label="Swarmed, the game">
            <div className="game-panel-head">
                <span className="game-panel-title">Swarmed</span>
                <KeyLine hints={GAME_KEYS} />
                <RestartButton game={game} />
                <SoundButton game={game} />
                <IconButton label="Fold Swarmed away" onClick={onFold}>
                    <path d="M4 8h8" />
                </IconButton>
            </div>
            <div className="game-stage" ref={stage}>
                <canvas
                    ref={screen}
                    className="game-screen"
                    width={SCREEN_SIZE.width}
                    height={SCREEN_SIZE.height}
                    tabIndex={0}
                    aria-label="Swarmed: arrows or WASD move, Space fires, K fires the super weapon, L raises a shield, H uses a medkit, Q and E switch guns, F switches a gun's mode, P pauses, R restarts, M turns the sound off and on"
                    style={{ width: SCREEN_SIZE.width * scale }}
                />
            </div>
        </section>
    );
}

/**
 * Starts a new run, as R does: the game asks first during a run, and takes the keyboard so Enter
 * or Escape answer it there. Until the game's code arrives it holds its place, doing nothing.
 */
function RestartButton({ game }: { game: GameModule | null }) {
    const playing = game?.theGame() ?? null;
    return (
        <IconButton
            label="Restart Swarmed"
            disabled={!playing}
            keepFocus
            onClick={() => playing?.restart()}
        >
            <ReloadIcon />
        </IconButton>
    );
}

/**
 * Mutes the game's sound, and shows whether it is muted, M in the game included. A click leaves
 * the keyboard with the game, so muting does not pause it. Until the game's code arrives it holds
 * its place, showing the sound on and doing nothing.
 */
function SoundButton({ game }: { game: GameModule | null }) {
    const playing = game?.theGame() ?? null;
    const watch = useCallback(
        (listener: () => void) => playing?.watchSound(listener) ?? noStop,
        [playing],
    );
    const sound = useSyncExternalStore(watch, () => playing?.sound ?? true);
    return (
        <IconButton
            label="Mute Swarmed"
            pressed={!sound}
            disabled={!playing}
            keepFocus
            onClick={() => playing?.setSound(!sound)}
        >
            {sound ? <SoundIcon /> : <MutedIcon />}
        </IconButton>
    );
}

function noStop(): void {
    // Nothing was watched.
}

/** The whole-number scale the game is drawn at, for the width of `stage` and the window's height. */
function useScale(stage: RefObject<HTMLElement | null>): number {
    const [scale, setScale] = useState(1);
    useLayoutEffect(() => {
        const element = stage.current;
        if (!element) {
            return;
        }
        const measure = () => setScale(gameScale(element.clientWidth, window.innerHeight));
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(element);
        window.addEventListener("resize", measure);
        return () => {
            observer.disconnect();
            window.removeEventListener("resize", measure);
        };
    }, [stage]);
    return scale;
}
