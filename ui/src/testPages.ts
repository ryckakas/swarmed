import { vi } from "vitest";
import type { Api, AppDraft } from "./api/client";
import type { Project } from "./api/types";
import { type Asked, HELLO, type Served, TestApp, testPage } from "./testApp";

// For tests of what one page in the phone app leaves to the next: Android ends the app, and the page
// with it, at any moment. Each page has modules of its own, so that nothing of the one before is in
// it but what that one said to its app; and that one goes on into the void, as nothing in it knows
// that it ended.

/** What the host answers, by the path without `/api/call/`; `undefined` leaves an ask open. */
export type Host = Record<string, Served | ((asked: Asked) => Served | undefined) | undefined>;

const RUN = "9900".repeat(4);
const COMMANDS = [
    "overview",
    "session_events",
    "session_queue",
    "session_queue_edit",
    "session_queue_hold",
    "session_send",
    "session_images_keep",
    "session_new",
    "task_start",
    "task_name_for",
];

/** The modules of one page, as far as the tests look into them. */
async function modules(api: Api) {
    vi.doMock("./api", () => ({ api }));
    return {
        ...(await import("./store")),
        ...(await import("./keepDrafts")),
        ...(await import("./keptNotes")),
        ...(await import("./lostMessages")),
        ...(await import("./onTheirWay")),
        ...(await import("./pastes")),
        ...(await import("./takeBack")),
        ...(await import("./components/handOver")),
        ...(await import("./components/useReview")),
    };
}

export interface Page extends Awaited<ReturnType<typeof modules>> {
    api: Api;
    app: TestApp;
    /** What the app has by now of what is not sent. */
    kept(): AppDraft[];
    /** What it has at one place, read; `undefined` for nothing. */
    keptAt(place: string): Record<string, unknown> | undefined;
    /** The page is hidden, or shown again. */
    turns(visibilityState: "hidden" | "visible"): void;
    /** Reads what the host lists, as the page does once it is linked. */
    listed(): Promise<void>;
    /** Android ends the app: what it has of what is not sent. */
    end(): AppDraft[];
}

/** What an app has that was handed `before` with its hello, once it heard all that `app` was told. */
function keptBy(app: TestApp, before: AppDraft[]): AppDraft[] {
    const kept = new Map(before.map(({ place, text }) => [place, text]));
    for (const { place, text } of app.toldOf("draft")) {
        if (text === undefined) {
            kept.delete(place);
        } else {
            kept.set(place, text);
        }
    }
    return Array.from(kept, ([place, text]) => ({ place, text }));
}

/** Asks answered by `host`, which lists `projects`, the queue and the conversation being empty. */
function serving(host: Host, projects: Project[], asked: Asked): Served | undefined {
    const name = asked.path.replace(/^\/api\/?(call\/)?/, "").replace(/\?.*$/, "");
    if (name in host) {
        const served = host[name];
        return typeof served === "function" ? served(asked) : served;
    }
    const commands = COMMANDS.map((command) => ({ name: command, ordered: false }));
    const usual: Record<string, unknown> = {
        "": { version: "0.9.0", commands, run: RUN, ui: HELLO.ui },
        overview: projects,
        session_events: { events: [], upto: 0 },
        session_queue: [],
        session_queue_hold: true,
    };
    return name === "events" ? undefined : { body: usual[name] ?? null };
}

/**
 * A page in an app that has `kept` of the page before it, with `host` behind it, which can be changed
 * at any time and lists `projects`. An app that keeps nothing offers nothing.
 */
export async function pageWith(
    kept: AppDraft[],
    projects: Project[],
    host: Host = {},
    offers: (typeof HELLO)["offers"] = ["drafts"],
): Promise<Page> {
    vi.resetModules();
    const { bridgeTransport } = await import("./api/bridge");
    const { createHttpApi } = await import("./api/http");
    const app = new TestApp({
        hello: { ...HELLO, offers, drafts: kept },
        serve: (asked) => serving(host, projects, asked),
    });
    const ended = new AbortController();
    const transport = bridgeTransport(app, testPage().page);
    const api = createHttpApi({ ...transport, retryIn: () => 5, signal: ended.signal });
    const loaded = await modules(api);
    const around = Object.assign(new EventTarget(), {
        visibilityState: "visible" as "hidden" | "visible",
    });
    loaded.keepDrafts(api, around);
    // The app's first word is there before React draws.
    await Promise.resolve();
    await Promise.resolve();
    const now = () => keptBy(app, kept);
    return {
        ...loaded,
        api,
        app,
        kept: now,
        keptAt: (place) => {
            const text = now().find((one) => one.place === place)?.text;
            return text === undefined ? undefined : (JSON.parse(text) as Record<string, unknown>);
        },
        turns: (visibilityState) => {
            around.visibilityState = visibilityState;
            around.dispatchEvent(new Event("visibilitychange"));
        },
        listed: () => loaded.useStore.getState().refresh(api),
        end: () => {
            const left = now();
            ended.abort();
            return left;
        },
    };
}
