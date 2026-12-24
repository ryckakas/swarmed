// PROTOTYPE: everything in memory. A route is kept in the browser's history, so Android's back
// gesture closes a sheet, then a conversation, as it would in the app.
import { create } from "zustand";
import { type Host, hosts, type Session } from "./data";

export type Net = "ok" | "offline" | "silent" | "cold" | "revoked" | "version";
export type Variant = "A" | "B" | "C";
export type Sheet =
    | "tidy"
    | "snooze"
    | "rename"
    | "close"
    | "done"
    | "attach"
    | "hosts"
    | "deck"
    | "drawer"
    | "changes"
    | null;
export interface Route {
    tab: "waiting" | "tasks" | "new" | "search";
    session: number | null;
    page: "talk" | "changes";
    file: string | null;
    sheet: Sheet;
    /** The session or task a sheet is about. */
    about: number | null;
}
export interface Comment {
    session: number;
    path: string;
    line: number;
    code: string;
    said: string;
}
interface State {
    variant: Variant;
    net: Net;
    several: boolean;
    host: string;
    hosts: Host[];
    route: Route;
    comments: Comment[];
    toast: string | null;
    go(patch: Partial<Route>, replace?: boolean): void;
    set(patch: Partial<State>): void;
    edit(id: number, change: (session: Session) => Partial<Session>): void;
    say(toast: string): void;
}

const HOME: Record<Variant, Partial<Route>> = {
    A: { tab: "waiting", session: null },
    B: { tab: "waiting", session: 11 },
    C: { tab: "tasks", session: null },
};
export function home(variant: Variant): Route {
    return {
        tab: "waiting",
        session: null,
        page: "talk",
        file: null,
        sheet: null,
        about: null,
        ...HOME[variant],
    };
}
const params = new URLSearchParams(window.location.search);
const variant = (params.get("variant") ?? "A") as Variant;

export const useP = create<State>((set, get) => ({
    variant,
    net: (params.get("net") ?? "ok") as Net,
    several: params.get("hosts") !== "1",
    host: "mac",
    hosts: hosts(),
    route: home(variant),
    comments: [],
    toast: null,
    go: (patch, replace = false) => {
        const route = { ...get().route, ...patch };
        history[replace ? "replaceState" : "pushState"](route, "", address());
        set({ route });
    },
    set: (patch) => set(patch),
    edit: (id, change) =>
        set((state) => ({
            hosts: state.hosts.map((host) => ({
                ...host,
                sessions: host.sessions.map((one) =>
                    one.id === id ? { ...one, ...change(one) } : one,
                ),
            })),
        })),
    say: (toast) => {
        set({ toast });
        setTimeout(() => set((state) => (state.toast === toast ? { toast: null } : {})), 2600);
    },
}));

/** The address that brings this variant and state back. */
export function address(): string {
    const { variant: v, net, several } = useP.getState();
    return `?variant=${v}&net=${net}&hosts=${several ? 2 : 1}`;
}
export function start(next: Variant) {
    useP.setState({ variant: next, route: home(next) });
    history.replaceState(home(next), "", address());
}
history.replaceState(home(variant), "", window.location.href);
window.addEventListener("popstate", (event) => {
    if (event.state) {
        useP.setState({ route: event.state as Route });
    }
});
export const back = () => history.back();

export function useHost(): Host {
    return useP(
        (state) => state.hosts.find((one) => one.id === state.host) ?? (state.hosts[0] as Host),
    );
}
/** Why nothing can be sent now, or null while it can. */
export function useRefused(): string | null {
    const net = useP((state) => state.net);
    const host = useHost();
    if (net === "offline") return "Your phone is offline";
    if (net === "silent") return `${host.name} is not answering`;
    return null;
}
export const waits = (session: Session) =>
    !(session.closed || session.snoozed) && session.status === "waiting";
export const wantsLook = (session: Session) =>
    !(session.closed || session.snoozed) &&
    (waits(session) || session.status === "errored" || session.unread);

const later = (ms: number, run: () => void) => setTimeout(run, ms);

/** The scripted agent's turn: works for a moment, answers, then takes the next queued message. */
function turn(id: number, reply: string) {
    const { edit } = useP.getState();
    edit(id, () => ({ status: "working", since: "now" }));
    later(3200, () => {
        edit(id, (one) => ({
            status: "idle",
            unread: useP.getState().route.session !== id,
            items: [...one.items, { who: "agent", text: reply }],
        }));
        const next = useP
            .getState()
            .hosts.flatMap((host) => host.sessions)
            .find((one) => one.id === id)?.queue[0];
        if (next !== undefined) {
            later(500, () => {
                edit(id, (one) => ({
                    queue: one.queue.slice(1),
                    items: [...one.items, { who: "me", text: next }],
                }));
                turn(id, "Done, that was the queued message.");
            });
        }
    });
}
export function answer(id: number, said: string, reply: string) {
    useP.getState().edit(id, ({ ask: _ask, ...one }) => ({
        ask: undefined as never,
        items: [...one.items, { who: "tools", text: said }],
    }));
    turn(id, reply);
}
export function send(session: Session, text: string) {
    const { edit } = useP.getState();
    if (session.status === "working" || session.status === "waiting") {
        edit(session.id, (one) => ({ queue: [...one.queue, text], draft: "", images: 0 }));
        return;
    }
    edit(session.id, (one) => ({
        items: [...one.items, { who: "me", text, images: one.images }],
        draft: "",
        images: 0,
    }));
    turn(
        session.id,
        "Understood. I looked at it and it holds: the change is small, and the tests cover it.",
    );
}
export function startTask(project: string, text: string, agent: string): number {
    const id = Date.now() % 1_000_000;
    const name = text
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .split("-")
        .slice(0, 4)
        .join("-");
    useP.setState((state) => ({
        hosts: state.hosts.map((host) =>
            host.id === state.host
                ? {
                      ...host,
                      tasks: [{ id, project, name, files: [] }, ...host.tasks],
                      sessions: [
                          {
                              id,
                              task: id,
                              title: text.slice(0, 60),
                              agent,
                              status: "working",
                              since: "now",
                              items: [{ who: "me", text }],
                              queue: [],
                              draft: "",
                              images: 0,
                          },
                          ...host.sessions,
                      ],
                  }
                : host,
        ),
    }));
    turn(id, "The worktree is ready. I have read the code this touches and I am starting on it.");
    return id;
}
