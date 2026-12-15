import { type FormEvent, type ReactNode, useEffect, useState } from "react";
import { api } from "../api";
import type { IssueSource, JiraSite } from "../api/types";
import { problemOf } from "../branchPrefix";
import {
    draftSource,
    type SourceDraft,
    sameSource,
    siteChoices,
    siteHost,
    sourceDraft,
    sourceSaid,
} from "../issues";
import { Picker } from "./Picker";
import { Segmented } from "./Segmented";
import { Skeleton } from "./Skeleton";
import { SignInButton } from "./TrackerSignIn";

/** Where a repository's issues are, as read for the Issues view, or why it could not be. */
export interface SourceTold {
    /** `null` while it is read, and where it could not be. */
    source: IssueSource | null;
    /** Why it could not be read; `null` while it is, and once it was. */
    problem: string | null;
}

/**
 * Where repository `project`'s issues are, read once as the Issues view opens; `known` stands
 * for it at once where it was just set, and is read again all the same.
 */
export function useIssueSource(project: string, known: IssueSource | null): SourceTold {
    const [told, setTold] = useState<SourceTold>({ source: known, problem: null });
    useEffect(() => {
        let current = true;
        api.projectIssueSource(project)
            .then((source) => current && setTold({ source, problem: null }))
            .catch(
                (error: unknown) => current && setTold({ source: null, problem: problemOf(error) }),
            );
        return () => {
            current = false;
        };
    }, [project]);
    return told;
}

/**
 * Where the issues listed are from, over the filters: "Issues from Linear, team ENG", with a
 * way to choose another source, which opens its form beside the list. A skeleton holds the
 * line's room while it is read.
 */
export function SourceLine(props: { told: SourceTold; choosing: boolean; onChoose(): void }) {
    const { source, problem } = props.told;
    const said = source === null ? null : sourceSaid(source);
    return (
        <p className="issues-source-line">
            <span className="issues-source-said">
                {said === null && problem === null && <Skeleton width="18ch" />}
                {said !== null && (
                    <>
                        Issues from <b>{said}</b>
                    </>
                )}
                {problem !== null && <>Where the issues are from could not be read: {problem}</>}
            </span>
            <button
                type="button"
                className="issue-link"
                aria-pressed={props.choosing}
                title="Choose where this repository's issues are listed from: GitHub, a Linear team or a Jira project"
                onClick={props.onChoose}
            >
                Change…
            </button>
        </p>
    );
}

/** What the form offers to choose from. */
const KINDS: [IssueSource["kind"], string][] = [
    ["github", "GitHub"],
    ["linear", "Linear"],
    ["jira", "Jira"],
];

/** How Jira's issues are picked. */
const JIRA_BY: [SourceDraft["jiraBy"], string][] = [
    ["project", "A project"],
    ["jql", "A JQL filter"],
];

/** How each source is read, as the form says under the choice. */
const READ_WITH: Record<IssueSource["kind"], ReactNode> = {
    github: (
        <>
            Read with your own <code>gh</code>, as you are signed in to it.
        </>
    ),
    linear: "Read through Linear's MCP server, read only, signed in once in your browser.",
    jira: "Read through Atlassian's MCP server, read only, signed in once in your browser.",
};

interface FormProps {
    project: string;
    /** The source as it is, which the form starts on; GitHub's while it is not known. */
    source: IssueSource | null;
    onCancel(): void;
    /** Called with the source once the core took it. */
    onSet(source: IssueSource): void;
}

/**
 * Where the repository's issues are listed from, chosen in place of the issue picked: GitHub,
 * a Linear team by its key or name, or a Jira site picked from those the Atlassian sign-in
 * reaches, with a project by its key or a JQL filter. GitHub is read with the user's own `gh`,
 * Linear and Jira through their MCP servers as Swarmed signed in to them. What the core refuses
 * (a key that cannot be one, JQL with an `ORDER BY` of its own) is said under it.
 */
export function SourceForm({ project, source, onCancel, onSet }: FormProps) {
    const before = source ?? { kind: "github" };
    const [draft, setDraft] = useState<SourceDraft>(() => sourceDraft(before));
    const [saving, setSaving] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const chosen = draftSource(draft);
    const changed = chosen !== null && !sameSource(chosen, before);
    const set = (change: Partial<SourceDraft>) => {
        setDraft((now) => ({ ...now, ...change }));
        setProblem(null);
    };
    const submit = (event: FormEvent) => {
        event.preventDefault();
        if (chosen === null || !changed || saving) {
            return;
        }
        setSaving(true);
        api.projectIssueSourceSet(project, chosen)
            .then(() => onSet(chosen))
            .catch((error: unknown) => {
                setProblem(problemOf(error));
                setSaving(false);
            });
    };
    return (
        <form className="issues-source-form" aria-label="Issues from" onSubmit={submit}>
            <h3 className="issues-source-title">Where {project}'s issues are listed from</h3>
            <Segmented
                label="Issues from"
                value={draft.kind}
                onChange={(kind) => set({ kind: kind as SourceDraft["kind"] })}
                options={KINDS}
                disabled={saving}
            />
            {draft.kind === "linear" && (
                <LinearFields draft={draft} onChange={set} disabled={saving} />
            )}
            {draft.kind === "jira" && <JiraFields draft={draft} onChange={set} disabled={saving} />}
            <p className="issues-source-hint">{READ_WITH[draft.kind]}</p>
            {problem !== null && <p className="issues-source-problem">{problem}</p>}
            <div className="issues-source-buttons">
                <button type="button" className="button" onClick={onCancel}>
                    Cancel
                </button>
                <button
                    type="submit"
                    className="button button-primary"
                    disabled={!changed || saving}
                >
                    {saving ? "Saving…" : `List from ${kindWords(draft.kind)}`}
                </button>
            </div>
        </form>
    );
}

/** A kind of source by its name, as its choice says it. */
function kindWords(kind: IssueSource["kind"]): string {
    return KINDS.find(([each]) => each === kind)?.[1] ?? kind;
}

interface FieldsProps {
    draft: SourceDraft;
    onChange(change: Partial<SourceDraft>): void;
    disabled: boolean;
}

/** A Linear team, by its key or name. */
function LinearFields({ draft, onChange, disabled }: FieldsProps) {
    return (
        <input
            className="key-input issues-source-key"
            aria-label="The Linear team"
            placeholder="The team's key or name, such as ENG"
            value={draft.team}
            disabled={disabled}
            spellCheck={false}
            onChange={(event) => onChange({ team: event.target.value })}
        />
    );
}

/** A Jira site, then a project by its key or a JQL filter on it. */
function JiraFields({ draft, onChange, disabled }: FieldsProps) {
    return (
        <>
            <JiraSitePicker site={draft.site} onSite={(site) => onChange({ site })} />
            <Segmented
                label="Jira's issues by"
                value={draft.jiraBy}
                onChange={(by) => onChange({ jiraBy: by as SourceDraft["jiraBy"] })}
                options={JIRA_BY}
                disabled={disabled}
            />
            {draft.jiraBy === "project" ? (
                <input
                    className="key-input issues-source-key"
                    aria-label="The Jira project's key"
                    placeholder="The project's key, such as TEAM"
                    value={draft.project}
                    disabled={disabled}
                    spellCheck={false}
                    onChange={(event) => onChange({ project: event.target.value })}
                />
            ) : (
                // One line, as the core takes a filter.
                <input
                    className="key-input issues-source-jql"
                    aria-label="The JQL filter"
                    placeholder='project = TEAM AND labels = "frontend"'
                    value={draft.jql}
                    disabled={disabled}
                    spellCheck={false}
                    onChange={(event) => onChange({ jql: event.target.value })}
                />
            )}
            {draft.jiraBy === "jql" && (
                <p className="issues-source-hint">
                    Without an <code>ORDER BY</code>: the list puts the latest changed first.
                </p>
            )}
        </>
    );
}

/**
 * The Jira sites the Atlassian sign-in reaches, or why they could not be read, and whether that
 * is for want of a sign-in to Jira: read together, so the picker or what stands in its place
 * comes at once.
 */
interface SitesRead {
    sites: JiraSite[] | null;
    problem: string | null;
    signedOut: boolean;
}

/** The Jira sites as read, `null` while they are, and a way to read them again. */
function useJiraSites() {
    const [read, setRead] = useState<SitesRead | null>(null);
    const [asked, setAsked] = useState(0);
    // biome-ignore lint/correctness/useExhaustiveDependencies: asked exists to trigger a re-read
    useEffect(() => {
        let current = true;
        setRead(null);
        const sites = api.jiraSites().then(
            (listed) => ({ sites: listed, problem: null }),
            (error: unknown) => ({ sites: null, problem: problemOf(error) }),
        );
        const signedOut = api
            .trackerSignIns()
            .then((all) => all.some((one) => one.tracker === "jira" && one.who === null))
            .catch(() => false);
        Promise.all([sites, signedOut]).then(
            ([listed, out]) => current && setRead({ ...listed, signedOut: out }),
        );
        return () => {
            current = false;
        };
    }, [asked]);
    return { read, again: () => setAsked((count) => count + 1) };
}

interface SitePickerProps {
    /** The site chosen, by its hostname; empty for none yet. */
    site: string;
    onSite(site: string): void;
}

/**
 * The Jira site, picked from those the Atlassian sign-in reaches, the first taken where none is
 * chosen yet. While they are read a bar holds the picker's room. Where they cannot be read, or
 * the sign-in reaches none, it says why and takes the site's hostname typed, which the core
 * checks; signed out of Jira, it offers to sign in too, and reads them again after.
 */
function JiraSitePicker({ site, onSite }: SitePickerProps) {
    const { read, again } = useJiraSites();
    const first = read?.sites?.[0];
    useEffect(() => {
        if (site === "" && first !== undefined) {
            onSite(siteHost(first));
        }
    }, [site, first, onSite]);
    if (read === null) {
        return <Skeleton className="issues-source-site-skeleton" />;
    }
    const { sites, problem, signedOut } = read;
    if (sites !== null && sites.length > 0) {
        return (
            <Picker
                label="The Jira site"
                value={site}
                onChange={onSite}
                options={siteChoices(sites, site)}
            />
        );
    }
    return (
        <div className="issues-source-sites">
            <p className="issues-source-hint">
                {problem === null
                    ? "Your Atlassian sign-in reaches no Jira site: name it here."
                    : `The Jira sites could not be read: ${problem}`}
            </p>
            {signedOut && <SignInButton tracker="jira" onSignedIn={again} />}
            <input
                className="key-input issues-source-host"
                aria-label="The Jira site's hostname"
                placeholder="The site's hostname, such as acme.atlassian.net"
                value={site}
                spellCheck={false}
                onChange={(event) => onSite(event.target.value)}
            />
        </div>
    );
}
