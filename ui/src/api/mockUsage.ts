import type { AccountUsage, AgentEvent, UsageLimit, UsageShown, UsageWindow } from "./types";

// The account's usage for the sample agent, taken in from its reports as the core takes in
// Claude Code's (`account_usage.rs`): each window keeps the newest figure any report gave it,
// and a report's unnamed model limit is the one model's limit known.

const seconds = () => Math.round(Date.now() / 1000);

/** What the core calls a window, by its kind. */
const NAMES: Record<string, string> = {
    five_hour: "5-hour",
    seven_day: "weekly",
    seven_day_overage_included: "weekly model",
};

/** What a report after a turn calls one model's own weekly limit, without naming the model. */
const MODEL_WEEKLY = "seven_day_overage_included";

const isModel = (window: UsageWindow) =>
    window.kind.startsWith("seven_day_") && window.kind !== MODEL_WEEKLY;

function windowName(kind: string): string {
    return NAMES[kind] ?? kind.replace(/^seven_day_/, "weekly ").replaceAll("_", " ");
}

/** What the sample account stood at when the window opened: heard after a turn a while ago. */
export function sampleAccountUsage(): AccountUsage {
    const now = seconds();
    const heard = now - 25 * 60;
    const window = (kind: string, used: number, resetsAt: number): UsageWindow => ({
        kind,
        name: windowName(kind),
        used,
        resets_at: resetsAt,
        status: "allowed",
        heard_at: heard,
        asked: false,
    });
    return {
        windows: [
            window("five_hour", 0.12, now + 2 * 3600),
            window("seven_day", 0.27, now + 6 * 86_400),
            window("seven_day_overage_included", 0.4, now + 6 * 86_400),
        ],
        extra: null,
        billed: { on: false, resets_at: now + 2 * 3600, heard_at: heard },
        pays: null,
    };
}

/** Codex has its own quota figures and no Claude extra-usage balance. */
export function sampleCodexUsage(): AccountUsage {
    const now = seconds();
    const windows = [
        { kind: "codex/primary", name: "5-hour", used: 0.19, resets_at: now + 7200 },
        { kind: "codex/secondary", name: "weekly", used: 0.63, resets_at: now + 4 * 86_400 },
    ];
    return {
        windows: windows.map((window) => ({
            ...window,
            status: "allowed",
            heard_at: now,
            asked: true,
        })),
        extra: null,
        billed: null,
        pays: null,
    };
}

/**
 * The sample's readers that ask by themselves, by their agent's id: what each answers when
 * asked. A reader for a further agent is its sample here, and `usage` on its agent.
 */
export const SAMPLE_STANDALONE: Record<string, () => AccountUsage> = {
    codex: sampleCodexUsage,
};

/** How Claude Code's figures are shown, as the core says it. */
export const CLAUDE_SHOWN: UsageShown = {
    shows: "used",
    extra: true,
    unheard: "no usage heard yet: Claude Code reports it after a turn, and `/usage` asks for it",
    no_answer: "Claude Code gave no usage figures: it gives them when signed in to a Claude plan",
};

/** How the figures of a reader that asks by itself are shown, as the core says it of each. */
export function standaloneShown(id: string, name: string): UsageShown {
    return {
        shows: "remaining",
        extra: false,
        unheard: `no usage heard yet for ${id}: use --refresh SESSION_ID to ask for it`,
        no_answer: `${name} gave no usage figures. Check its sign-in and try again`,
    };
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null;
}

/** The windows a report after a turn lists. */
function reported(raw: unknown, at: number): UsageWindow[] {
    const windows = isRecord(raw) ? raw.unifiedWindows : null;
    if (!isRecord(windows)) {
        return [];
    }
    return Object.entries(windows).flatMap(([kind, window]): UsageWindow[] =>
        isRecord(window) && typeof window.utilization === "number"
            ? [
                  {
                      kind,
                      name: windowName(kind),
                      used: window.utilization,
                      resets_at: typeof window.resetsAt === "number" ? window.resetsAt : null,
                      status: typeof window.status === "string" ? window.status : "allowed",
                      heard_at: at,
                      asked: false,
                  },
              ]
            : [],
    );
}

/** A limit from an answer to asking, as a window of the kind a report after a turn names. */
function asked(limit: UsageLimit, at: number): UsageWindow {
    const kinds: Record<string, string> = { session: "five_hour", weekly_all: "seven_day" };
    const scoped = limit.kind === "weekly_scoped" && limit.model !== null;
    const kind = scoped
        ? `seven_day_${(limit.model ?? "").toLowerCase().replace(/[^a-z0-9]/g, "_")}`
        : (kinds[limit.kind] ?? limit.kind);
    const resets = limit.resets_at === null ? Number.NaN : Date.parse(limit.resets_at) / 1000;
    return {
        kind,
        name: scoped ? `weekly ${limit.model}` : windowName(kind),
        used: limit.percent / 100,
        resets_at: Number.isNaN(resets) ? null : Math.round(resets),
        status: limit.severity === "normal" ? "allowed" : limit.severity,
        heard_at: at,
        asked: true,
    };
}

/** Puts `windows` in place of those of their kind; an answer drops what an earlier one gave. */
function take(usage: AccountUsage, windows: UsageWindow[], fromAnswer: boolean): AccountUsage {
    const listed = new Set(windows.map((window) => window.kind));
    const kept = usage.windows.filter(
        (window) => !(listed.has(window.kind) || (fromAnswer && window.asked)),
    );
    const all = foldModelWeekly([...kept, ...windows], listed);
    return { ...usage, windows: all.sort((a, b) => (a.kind < b.kind ? -1 : 1)) };
}

/** Whether the report's unnamed model limit is newer than the model's own window. */
function reportIsNewer(reported: UsageWindow, model: UsageWindow, came: Set<string>): boolean {
    if (came.has(model.kind)) {
        return false;
    }
    return came.has(MODEL_WEEKLY) || reported.heard_at > model.heard_at;
}

/**
 * As in the core: the report's unnamed model limit is folded into the one model's weekly window
 * known, with the newer figure, and stays apart while there is none or several.
 */
function foldModelWeekly(windows: UsageWindow[], came: Set<string>): UsageWindow[] {
    const models = windows.filter(isModel);
    const model = models.length === 1 ? models[0] : undefined;
    const reported = windows.find((window) => window.kind === MODEL_WEEKLY);
    if (model === undefined || reported === undefined) {
        return windows;
    }
    const folded = reportIsNewer(reported, model, came)
        ? { ...reported, kind: model.kind, name: model.name }
        : model;
    return windows
        .filter((window) => window !== reported)
        .map((window) => (window === model ? folded : window));
}

/** Whether a report says extra usage can pay past a limit reached, as the core reads it. */
function canPay(raw: Record<string, unknown>, on: boolean): boolean | null {
    if (on) {
        return true;
    }
    if (typeof raw.overageStatus === "string") {
        return raw.overageStatus !== "rejected";
    }
    return typeof raw.overageEnabled === "boolean" ? raw.overageEnabled : null;
}

/** The usage after a report after a turn, heard at `at`. */
function heardReport(
    usage: AccountUsage,
    event: Extract<AgentEvent, { type: "rate_limit" }>,
    at: number,
): AccountUsage {
    const raw = isRecord(event.raw) ? event.raw : {};
    const on = raw.isUsingOverage === true || raw.overageInUse === true;
    // As in the core: a report of a window still within says nothing of a limit that
    // extra usage pays for until it resets.
    const reached = event.status !== "allowed" && event.status !== "allowed_warning";
    const holds = usage.billed?.on === true && (usage.billed.resets_at ?? 0) > at;
    const billed =
        on || reached || !holds ? { on, resets_at: event.resets_at, heard_at: at } : usage.billed;
    const can = canPay(raw, on);
    const pays = can === null ? usage.pays : { can, heard_at: at, asked: false };
    return take({ ...usage, billed, pays }, reported(event.raw, at), false);
}

/** The usage after a report of the sample agent's; `null` for an event that is none. */
export function heardUsage(usage: AccountUsage, event: AgentEvent): AccountUsage | null {
    const at = seconds();
    if (event.type === "rate_limit") {
        return heardReport(usage, event, at);
    }
    if (event.type === "usage_limits") {
        const windows = event.limits.map((limit) => asked(limit, at));
        return take(usage, windows, true);
    }
    if (event.type === "extra_usage") {
        const { type: _, ...figures } = event;
        const pays = paysAsked(usage.pays, event.enabled && !event.limit_reached, at);
        return { ...usage, extra: { ...figures, heard_at: at }, pays };
    }
    if (event.type === "no_extra_usage") {
        return { ...usage, extra: null, billed: null, pays: paysAsked(usage.pays, false, at) };
    }
    return null;
}

/** What an answer says of whether extra usage can pay: as in the core, never over a report's refusal. */
function paysAsked(standing: AccountUsage["pays"], can: boolean, at: number): AccountUsage["pays"] {
    const refusedByReport = standing?.can === false && !standing.asked;
    return can && refusedByReport ? standing : { can, heard_at: at, asked: true };
}
