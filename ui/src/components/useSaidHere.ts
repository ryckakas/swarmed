import { useEffect, useRef, useState } from "react";
import { useStore } from "../store";

/** What someone pressed in a dialog or a sheet, and what became of it. */
export interface SaidHere {
    /** While it runs, and once it went through: whatever asked for it is about to go. */
    busy: boolean;
    /** What went wrong last. */
    problem: string | null;
    run(does: () => Promise<void>): Promise<void>;
}

/**
 * Runs what is asked for in a dialog or a sheet that stays open until it is done, and has what went
 * wrong said there, beside what was typed. Closed meanwhile, which stops nothing that runs, it is
 * said where the app says such things, never nowhere.
 */
export function useSaidHere(): SaidHere {
    const report = useStore((state) => state.report);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const here = useRef(false);
    useEffect(() => {
        here.current = true;
        return () => {
            here.current = false;
        };
    }, []);
    const run = async (does: () => Promise<void>) => {
        setBusy(true);
        try {
            await does();
        } catch (error) {
            if (here.current) {
                setProblem(String(error));
                setBusy(false);
            } else {
                report(error);
            }
        }
    };
    return { busy, problem, run };
}
