import { type FormEvent, useEffect, useState } from "react";
import { api } from "../api";
import type { BrowserSite } from "../api/types";
import { problemOf } from "../branchPrefix";
import { SITE_LISTS_LABEL, type SiteGroup, siteGroups } from "../browserSites";
import { repositoriesOf } from "../chats";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { capitalized } from "../wording";
import { Picker } from "./Picker";
import { Segmented } from "./Segmented";
import { Skeleton } from "./Skeleton";

/** How many rows the lists' room holds while they are read. */
const ROWS_WHILE_READ = 3;

/**
 * The sites allowed and refused in the tasks' browsers: a row to add one, then the lists,
 * everywhere's first, then each repository's with its tasks' under it (`siteGroups`), named as
 * the sidebar names them. Read as it is shown, and again whenever they change
 * (`browserSitesChanged`): here, by a site's card, or in another Swarmed.
 */
export function BrowserSites() {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const changed = useStore((state) => state.browserSitesChanged);
    const [sites, setSites] = useState<BrowserSite[] | null>(null);
    // biome-ignore lint/correctness/useExhaustiveDependencies: `changed` asks for them again
    useEffect(() => {
        let current = true;
        api.browserSites()
            .then((read) => current && setSites(read))
            .catch(useStore.getState().report);
        return () => {
            current = false;
        };
    }, [changed]);
    const { task, repository } = words.terms;
    return (
        <section className="browser-sites" aria-label={SITE_LISTS_LABEL}>
            <div>
                <p className="settings-label">{SITE_LISTS_LABEL}</p>
                <p className="settings-hint">
                    By host, such as example.com; *.example.com for its subdomains. A {task}'s own
                    list holds the sites a card allowed for it; a {repository}'s holds them for each
                    of its {words.terms.tasks}.
                </p>
            </div>
            <AddSite />
            {sites === null ? (
                <ListsRead />
            ) : (
                <SiteLists groups={siteGroups(sites, projects, words)} />
            )}
        </section>
    );
}

/** The lists' room, held while they are read. */
function ListsRead() {
    return (
        <ul className="browser-site-list" aria-busy={true}>
            <li className="unseen">Reading the sites…</li>
            {Array.from({ length: ROWS_WHILE_READ }, (_, at) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: placeholders, all alike
                <li key={at} className="browser-site" aria-hidden="true">
                    <span className="browser-site-host">
                        <Skeleton width="18ch" />
                    </span>
                    <span className="browser-site-said">
                        <Skeleton width="7ch" />
                    </span>
                    <Skeleton className="browser-site-skeleton-button" />
                </li>
            ))}
        </ul>
    );
}

function SiteLists({ groups }: { groups: SiteGroup[] }) {
    const words = useWords();
    if (groups.length === 0) {
        return (
            <p className="settings-hint">
                None yet. Add one here, or answer a site's card with For this {words.terms.task} or
                Always.
            </p>
        );
    }
    return groups.map((group) => <SiteGroupList key={group.key} group={group} />);
}

/** One group: everywhere's sites, or a repository's own with each of its tasks' under them. */
function SiteGroupList({ group }: { group: SiteGroup }) {
    const words = useWords();
    return (
        <section className="browser-site-group" aria-label={group.title}>
            <h4 className="browser-site-scope">{group.title}</h4>
            {group.sites.length > 0 && <SiteList sites={group.sites} />}
            {group.tasks.map((scope) => (
                <section
                    key={scope.key}
                    className="browser-site-task"
                    aria-label={`${capitalized(words.terms.task)} ${scope.title}`}
                >
                    <p className="browser-site-task-name">
                        {capitalized(words.terms.task)} <span className="mono">{scope.title}</span>
                    </p>
                    <SiteList sites={scope.sites} />
                </section>
            ))}
        </section>
    );
}

function SiteList({ sites }: { sites: BrowserSite[] }) {
    return (
        <ul className="browser-site-list">
            {sites.map((site) => (
                <SiteRow key={site.id} site={site} />
            ))}
        </ul>
    );
}

function SiteRow({ site }: { site: BrowserSite }) {
    const remove = () => {
        const { report, noteBrowserSitesChanged } = useStore.getState();
        api.browserSiteRemove(site.id).then(noteBrowserSitesChanged).catch(report);
    };
    return (
        <li className="browser-site">
            <span className="browser-site-host mono">{site.host}</span>
            <span className="browser-site-said" data-allowed={site.allowed}>
                {site.allowed ? "Allowed" : "Refused"}
            </span>
            <button
                type="button"
                className="button"
                aria-label={`Remove ${site.host}`}
                onClick={remove}
            >
                Remove
            </button>
        </li>
    );
}

/** Where a site added holds: everywhere, or a repository by its id. */
const EVERYWHERE = "everywhere";

/**
 * A host to put on a list, allowed or refused, everywhere or in one repository's tasks; a
 * task's own list is filled from its cards. What the core refuses is said under the row.
 */
function AddSite() {
    const words = useWords();
    const projects = useStore((state) => state.projects);
    const repositories = repositoriesOf(projects);
    const [host, setHost] = useState("");
    const [allowed, setAllowed] = useState("allowed");
    const [picked, setPicked] = useState(EVERYWHERE);
    const [refused, setRefused] = useState<string | null>(null);
    // The repository picked while it is there, else everywhere: one removed meanwhile is gone.
    const scope = repositories.some((one) => String(one.id) === picked) ? picked : EVERYWHERE;
    const add = (event: FormEvent) => {
        event.preventDefault();
        setRefused(null);
        const projectId = scope === EVERYWHERE ? null : Number(scope);
        api.browserSiteAdd(host.trim(), allowed === "allowed", projectId, null)
            .then(() => {
                setHost("");
                useStore.getState().noteBrowserSitesChanged();
            })
            .catch((error: unknown) => setRefused(problemOf(error)));
    };
    const places: [string, string][] = [
        [EVERYWHERE, "Everywhere"],
        ...repositories.map((one): [string, string] => [String(one.id), one.name]),
    ];
    return (
        <form className="browser-site-add" aria-label="Add a site" onSubmit={add}>
            <div className="key-row">
                <input
                    className="key-input mono"
                    aria-label="Host of the site to add"
                    placeholder="Host, such as example.com or *.example.com"
                    autoComplete="off"
                    spellCheck={false}
                    value={host}
                    onChange={(event) => setHost(event.target.value)}
                />
                <Segmented
                    label="Allowed or refused"
                    value={allowed}
                    onChange={setAllowed}
                    options={[
                        ["allowed", "Allowed"],
                        ["refused", "Refused"],
                    ]}
                />
                <Picker
                    label={`Everywhere, or in one ${words.terms.repository}'s ${words.terms.tasks}`}
                    value={scope}
                    onChange={setPicked}
                    options={places}
                />
                <button type="submit" className="button" disabled={host.trim() === ""}>
                    Add
                </button>
            </div>
            {refused && (
                <p className="browser-site-problem" role="alert">
                    {refused}
                </p>
            )}
        </form>
    );
}
