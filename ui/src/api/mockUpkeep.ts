// How the sample's agents are kept up to date (Settings › Agents › Updates), as the core says it
// of each (`agent_upkeep.rs`). Between them they show every kind of line but one:
//
// - Claude Code was updated this morning. Cursor's update failed, with a long reason. Antigravity
//   was installed in a way Swarmed cannot update, and Grok Build's own updates are turned off, whose
//   models could not be read either; Read the models again in its part clears that. Those set up by
//   hand in `agents.toml`, as Goose is, run on a command of the user's own.
// - Codex, once installed, is not looked at yet, and after `LOOKS_AFTER` has a newer version that
//   waits for a session on it; OpenCode the same way turns out to be pinned in Homebrew.
// - Turning the switch off and on again is as if a day had passed: one agent after another is
//   updated and its models are read, each with its moving dot. Claude Code is then up to date, its
//   main account offers one model more, which a picker open meanwhile lists too, and Cursor is
//   updated. Turned off meanwhile, what runs ends and no other begins.

import type { AgentEvent, AgentUpkeep, Settings, UpkeepOutcome } from "./types";

/** How long after an agent is installed it is looked at for the first time. */
export const LOOKS_AFTER = 4000;

/** How long an update and a reading of an agent's models take. */
const UPDATE_TAKES = 2500;
const READ_TAKES = 1500;

const HOUR = 60 * 60;

/** What the sample's upkeep needs of the rest of the mock. */
export interface UpkeepHost {
    /** The agents that are installed and set up, in their order. */
    ready(): string[];
    /** An agent's models were read by themselves. */
    modelsRead(id: string): void;
    /** Tells what belongs to no session, on session id 0, never kept, as the core does. */
    announce(event: AgentEvent): void;
}

/** What a look at an agent's program finds; none for one that is left alone. */
const FOUND: Partial<Record<string, UpkeepOutcome>> = {
    claude: { kind: "current", version: "2.1.348" },
    codex: { kind: "waiting", version: "2.18.0" },
    opencode: { kind: "pinned", version: "2.3.2" },
    cursor: { kind: "updated", from: "2026.12.02-9f1c2ab", to: "2026.12.29-e04b7d1" },
};

/** An agent nothing is known of yet, updated by `method`. */
function fresh(method: AgentUpkeep["method"]): AgentUpkeep {
    return { method, held: null, update: null, models: null };
}

/** How each agent stands as the sample starts, at `now` in seconds. */
function atFirst(now: number): Record<string, AgentUpkeep> {
    const read = { at: now - 2 * HOUR, outcome: { kind: "read" } } as const;
    return {
        claude: {
            ...fresh("itself"),
            update: {
                at: now - 2 * HOUR,
                outcome: { kind: "updated", from: "2.1.341", to: "2.1.348" },
            },
            models: read,
        },
        codex: fresh("homebrew"),
        opencode: fresh("homebrew"),
        antigravity: {
            ...fresh(null),
            held: { why: "unknown_install", place: null },
            models: read,
        },
        grok: {
            ...fresh("itself"),
            held: { why: "own_setting", place: "~/.grok/config.toml" },
            models: {
                at: now - 2 * HOUR,
                outcome: {
                    kind: "failed",
                    reason: "you are not signed in: run `grok login` in a terminal",
                    retry_at: now + 2 * HOUR,
                },
            },
        },
        cursor: {
            ...fresh("itself"),
            update: {
                at: now - HOUR / 2,
                outcome: {
                    kind: "failed",
                    reason: "Error: could not download https://downloads.cursor.com/lab/2026.12.29-e04b7d1/darwin/arm64/agent-cli-package.tar.gz: <b>503</b> Service Unavailable, after 3 tries. Check your connection, then run `cursor-agent update` again",
                    retry_at: now + HOUR / 2,
                },
            },
            models: read,
        },
    };
}

/** The sample's agents as they are kept up to date, and the looks at them. */
export class MockUpkeep {
    private readonly agents = atFirst(nowInSeconds());
    private on = true;
    /** The agents still to be looked at, and whether one is. */
    private readonly due: string[] = [];
    private going = false;

    constructor(private readonly host: UpkeepHost) {}

    /** How agent `id` stands. */
    of(id: string): AgentUpkeep {
        return structuredClone(this.agents[id] ?? fresh(null));
    }

    /** The settings change from `before` to `after`: with the switch turned on, all are due. */
    settingsChanging(before: Settings, after: Settings) {
        this.on = after.agent_updates;
        if (this.on && !before.agent_updates) {
            void this.look(this.host.ready());
        }
    }

    /** An agent was installed: it is looked at a while later, unless the switch is off by then. */
    installed(id: string) {
        setTimeout(() => void this.look([id]), LOOKS_AFTER);
    }

    /** The user had an agent's models read: that they once could not be is said no more. */
    readByHand(id: string) {
        const upkeep = this.agents[id];
        if (upkeep?.models?.outcome.kind === "failed") {
            upkeep.models = { at: nowInSeconds(), outcome: { kind: "read" } };
        }
    }

    /** Looks at `ids` after those still due, one agent after another, while the switch is on. */
    private async look(ids: string[]) {
        this.due.push(...ids.filter((id) => !this.due.includes(id)));
        if (this.going) {
            return;
        }
        this.going = true;
        for (let id = this.due.shift(); id !== undefined; id = this.due.shift()) {
            const found = FOUND[id];
            if (this.on && found) {
                await this.step(id, "update", found, UPDATE_TAKES);
            }
            // OpenCode is not asked: its models are the ones the user picked.
            if (this.on && id !== "opencode") {
                await this.step(id, "models", { kind: "read" }, READ_TAKES);
            }
        }
        this.going = false;
    }

    /** Has one look at an agent run for `takes` milliseconds and end in `outcome`. */
    private async step(
        id: string,
        what: "update" | "models",
        outcome: UpkeepOutcome,
        takes: number,
    ) {
        this.tell(id, what, { kind: "running" });
        await new Promise((resolve) => setTimeout(resolve, takes));
        if (what === "models") {
            this.host.modelsRead(id);
        }
        this.tell(id, what, outcome);
    }

    /** Notes how a look stands, and tells of it as the core does. */
    private tell(id: string, what: "update" | "models", outcome: UpkeepOutcome) {
        const upkeep = this.agents[id];
        if (upkeep) {
            upkeep[what] = { at: nowInSeconds(), outcome };
            this.host.announce({ type: "config_changed", kind: "models" });
        }
    }
}

function nowInSeconds(): number {
    return Math.floor(Date.now() / 1000);
}
