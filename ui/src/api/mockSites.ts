// The sites agents may open in the tasks' browsers, in the sample data, as the core keeps them:
// the lists in memory, and the navigations held on a site on no list. With asking on (on in the
// sample's settings, though off by default in the core), the scripted agent's `site` opens
// `docs.example.com` in its tab, and `site local` a page on the local network: each waits, the
// session waiting with a card, until the user answers (`browserSiteAnswer`). An answer that
// keeps the site puts it on a list and says the lists changed. Closing the tab or stopping the
// browser leaves it gone, and turning the setting off lets it through. A task's own addresses,
// `localhost` among them, are always allowed. A host that cannot be one is refused with why.

import type { Api } from "./client";
import type {
    AgentEvent,
    BrowserSite,
    Project,
    SessionStatus,
    Settings,
    SiteAnswer,
    SiteChoice,
} from "./types";

/** How long a navigation waits on the user before it fails, as in the core. */
export const SITE_WAIT = 5 * 60 * 1000;

/** What the sample's sites need of the rest of the mock. */
export interface SiteHost {
    projects(): Project[];
    settings(): Settings;
    /** Publishes on a session, with its status, as the core does: `null` leaves it. */
    publish(sessionId: number, event: AgentEvent, status: SessionStatus | null): void;
    /** Tells what belongs to no session, on session id 0, never kept, as the core does. */
    announce(event: AgentEvent): void;
}

/** A navigation of an agent's, which waits on its site or goes. */
export interface Visit {
    sessionId: number;
    taskId: number;
    tab: string;
    url: string;
    /** What came of it: whether the page opens, and why not where it does not. */
    done(allowed: boolean, why: string): void;
}

/** A navigation held on its site, until it is answered. */
interface Held extends Visit {
    requestId: string;
    host: string;
    timer: ReturnType<typeof setTimeout>;
}

/** The host of an address, in lower case; the address itself where it has none. */
function hostOf(url: string): string {
    try {
        return new URL(url).hostname.toLowerCase();
    } catch {
        return url.toLowerCase();
    }
}

/** Whether a host is the machine itself, whose addresses are a task's own. */
function isLoopback(host: string): boolean {
    return host === "localhost" || host.startsWith("127.") || host === "[::1]";
}

/** Whether a host is on the local network, as the core tells it: a private address. */
export function isLocalHost(host: string): boolean {
    return (
        /^(10|192\.168|169\.254)\./.test(host) ||
        /^172\.(1[6-9]|2\d|3[01])\./.test(host) ||
        host.endsWith(".local")
    );
}

/** Whether a site on a list, `*.example.com` for its subdomains, names `host`. */
function names(site: BrowserSite, host: string): boolean {
    return site.host.startsWith("*.") ? host.endsWith(site.host.slice(1)) : site.host === host;
}

/** `typed` as a host a list can hold, or refused with why, in the core's words. */
export function siteHostChecked(typed: string): string {
    const host = typed.trim().toLowerCase();
    if (host === "") {
        throw new Error("write a host, such as example.com");
    }
    if (host.includes("/") || host.includes(":")) {
        throw new Error(
            `\`${typed.trim()}\` is an address: write its host alone, such as example.com`,
        );
    }
    const label = "[a-z0-9]([a-z0-9-]*[a-z0-9])?";
    if (!new RegExp(`^(\\*\\.)?${label}(\\.${label})*$`).test(host)) {
        throw new Error(
            `\`${typed.trim()}\` cannot be a host: write one such as example.com, or *.example.com for its subdomains`,
        );
    }
    return host;
}

/** The sample's lists, by repository and task name, as they stand when the window opens. */
const SAMPLE: { host: string; allowed: boolean; project?: string; task?: string }[] = [
    { host: "github.com", allowed: true },
    { host: "*.npmjs.com", allowed: true },
    { host: "ads.example.net", allowed: false },
    { host: "*.stripe.com", allowed: true, project: "storefront" },
    { host: "auth.example.com", allowed: true, project: "storefront", task: "fix-login-redirect" },
    { host: "docs.rs", allowed: true, project: "bonsai-lint" },
];

/** The sample's lists of sites and the navigations held on one. */
export class MockSites {
    private sites: BrowserSite[] | null = null;
    private readonly held = new Map<string, Held>();
    private next = 1;

    constructor(private readonly host: SiteHost) {}

    /** Every list, read from the sample on first use, when its tree is there. */
    list(): BrowserSite[] {
        if (this.sites === null) {
            this.sites = SAMPLE.flatMap(({ host, allowed, project, task }) => {
                const home = this.host.projects().find((one) => one.name === project);
                const own = home?.tasks.find((one) => one.name === task);
                if ((project && !home) || (task && !own)) {
                    return [];
                }
                const site = { host, allowed, project_id: home?.id ?? null, task_id: null };
                return [{ ...site, id: this.next++, task_id: own?.id ?? null }];
            });
        }
        return this.sites.map((site) => ({ ...site }));
    }

    /**
     * Puts a host on a list, as the core does: refused for a host that cannot be one, or a
     * repository or task the sample lacks; the same host in the same place again changes
     * whether it is allowed.
     */
    add(typed: string, allowed: boolean, projectId: number | null, taskId: number | null) {
        const host = siteHostChecked(typed);
        this.placeChecked(projectId, taskId);
        const sites = this.list();
        const same = sites.find(
            (site) =>
                site.host === host && site.project_id === projectId && site.task_id === taskId,
        );
        const site = same ?? {
            id: this.next++,
            host,
            allowed,
            project_id: projectId,
            task_id: taskId,
        };
        site.allowed = allowed;
        this.sites = [...sites.filter((one) => one.id !== site.id), site];
        this.changed();
        return { ...site };
    }

    remove(id: number) {
        const sites = this.list();
        if (!sites.some((site) => site.id === id)) {
            throw new Error(`there is no site ${id} on the lists`);
        }
        this.sites = sites.filter((site) => site.id !== id);
        this.changed();
    }

    private placeChecked(projectId: number | null, taskId: number | null) {
        const projects = this.host.projects();
        if (projectId !== null && !projects.some((project) => project.id === projectId)) {
            throw new Error(`there is no repository ${projectId}`);
        }
        const tasks = projects.flatMap((project) => project.tasks);
        if (taskId !== null && !tasks.some((task) => task.id === taskId)) {
            throw new Error(`there is no task ${taskId}`);
        }
    }

    private changed() {
        this.host.announce({ type: "config_changed", kind: "browser_sites" });
    }

    /**
     * What the lists say of `host` in task `taskId`: the task's own first, then its
     * repository's, then everywhere's; `null` when none names it.
     */
    private verdict(host: string, taskId: number): boolean | null {
        const projectId = this.host
            .projects()
            .find((project) => project.tasks.some((task) => task.id === taskId))?.id;
        const named = this.list().filter((site) => names(site, host));
        const of = (wanted: (site: BrowserSite) => boolean) => named.find(wanted)?.allowed;
        return (
            of((site) => site.task_id === taskId) ??
            of((site) => site.task_id === null && site.project_id === projectId) ??
            of((site) => site.task_id === null && site.project_id === null) ??
            null
        );
    }

    /**
     * A navigation, as the core holds it: with asking off, or to a task's own address, it goes;
     * a site on a list goes or fails at once; one on the local network goes where that is
     * allowed; anything else waits, the session asking with a card, until it is answered or
     * `SITE_WAIT` passes.
     */
    visit(visit: Visit) {
        const settings = this.host.settings();
        const host = hostOf(visit.url);
        const local = isLocalHost(host);
        const listed = this.verdict(host, visit.taskId);
        if (settings.browser_sites === "open" || isLoopback(host)) {
            visit.done(true, "");
        } else if (listed !== null) {
            visit.done(listed, `${host} is refused on a list in Settings`);
        } else if (local && settings.browser_local_network === "allow") {
            visit.done(true, "");
        } else {
            this.ask(visit, host, local);
        }
    }

    private ask(visit: Visit, host: string, local: boolean) {
        const requestId = `site-${this.next++}`;
        const url = visit.url.split(/[?#]/)[0] ?? visit.url;
        const timer = setTimeout(() => this.settle(requestId, "not_answered"), SITE_WAIT);
        this.held.set(requestId, { ...visit, requestId, host, timer });
        const asked: AgentEvent = {
            type: "site_asked",
            request_id: requestId,
            host,
            url,
            tab: visit.tab,
            local,
        };
        this.host.publish(visit.sessionId, asked, "waiting");
    }

    /**
     * The user's answer, as the core takes it: refused for a question no longer open or asked
     * in another session. One that keeps the site puts it on its list.
     */
    answer(sessionId: number, requestId: string, choice: SiteChoice) {
        const held = this.held.get(requestId);
        if (!held || held.sessionId !== sessionId) {
            throw new Error("that site is no longer asked about: it was answered, or its tab went");
        }
        if (choice === "task") {
            this.add(held.host, true, null, held.taskId);
        } else if (choice === "repository") {
            this.add(held.host, true, this.projectOf(held.taskId), null);
        } else if (choice === "everywhere") {
            this.add(held.host, true, null, null);
        }
        this.settle(requestId, choice === "refuse" ? "refused" : choice);
    }

    private projectOf(taskId: number): number | null {
        const projects = this.host.projects();
        return (
            projects.find((project) => project.tasks.some((task) => task.id === taskId))?.id ?? null
        );
    }

    /** The tab a question waits in closed, or the browser stopped (`tab` `null`): gone. */
    gone(taskId: number, tab: string | null) {
        for (const held of [...this.held.values()]) {
            if (held.taskId === taskId && (tab === null || held.tab === tab)) {
                this.settle(held.requestId, "gone");
            }
        }
    }

    /** The settings change from `before` to `after`: once asking is turned off, what waits goes. */
    settingsChanging(before: Settings, after: Settings) {
        if (!(before.browser_sites === "ask" && after.browser_sites === "open")) {
            return;
        }
        for (const held of [...this.held.values()]) {
            this.settle(held.requestId, "setting_off");
        }
    }

    /** Says what came of a question, and lets its navigation go or fail. */
    private settle(requestId: string, answer: SiteAnswer) {
        const held = this.held.get(requestId);
        if (!held) {
            return;
        }
        this.held.delete(requestId);
        clearTimeout(held.timer);
        const answered: AgentEvent = { type: "site_answered", request_id: requestId, answer };
        this.host.publish(held.sessionId, answered, "working");
        const allowed = ["once", "task", "repository", "everywhere", "setting_off"].includes(
            answer,
        );
        held.done(allowed, WHY_NOT[answer] ?? "");
    }
}

/** Why a navigation failed, as the agent is told in a line. */
const WHY_NOT: Partial<Record<SiteAnswer, string>> = {
    refused: "the user refused this site",
    not_answered: "the user did not answer in time whether this site may open",
    gone: "the tab closed or the browser stopped before the site was answered",
};

type SitesApi = Pick<
    Api,
    "browserSites" | "browserSiteAdd" | "browserSiteRemove" | "browserSiteAnswer"
>;

export function sitesApi(sites: MockSites): SitesApi {
    return {
        browserSites: async () => sites.list(),
        browserSiteAdd: async (host, allowed, projectId, taskId) =>
            sites.add(host, allowed, projectId, taskId),
        browserSiteRemove: async (id) => sites.remove(id),
        browserSiteAnswer: async (sessionId, requestId, choice) =>
            sites.answer(sessionId, requestId, choice),
    };
}
