import { type ReactNode, useEffect, useRef, useState } from "react";
import { accountNames, accountRunOn, accountSent, defaultFor } from "../accounts";
import { api } from "../api";
import type {
    AccountChoice,
    AgentInfo,
    BranchChoices,
    Effort,
    EnvironmentChoice,
    ModelInfo,
    Project,
    SessionSetup,
    Supervision,
    TaskNaming,
    TaskSetup,
    TrackerIssue,
} from "../api/types";
import {
    type Variant,
    variantChoiceList,
    variantFrom,
    variantKey,
    variantLabel,
    variantNames,
    variantOn,
} from "../broadcast";
import {
    BRANCH_ROOM,
    type BranchesRead,
    branchAsked,
    branchChoiceList,
    branchesRead,
    branchShown,
    newTaskPlace,
    newTaskSays,
    repositoryChoices,
} from "../chats";
import {
    environmentChoice,
    environmentOptions,
    environmentShown,
    OWN_SETUP,
} from "../environments";
import { githubOf } from "../githubMentions";
import { writtenHotkey } from "../hotkeys";
import { type IssueLink, linkedIssue, linkRef, refSaid, trackerWords } from "../issues";
import { linkedMind } from "../links";
import { mentionedIn, mentionsAsWords } from "../mentions";
import { chosenModel, effortTaken, mindOn, modelChoices, modelsFor } from "../models";
import { type PlaceKind, placeKind, withChosenPrompt } from "../newTask";
import { expandTokens, forgetTokens } from "../pastes";
import { iconForAgent } from "../providerIcons";
import { removedWhileSetUp } from "../removal";
import { type PullLink, pullTaskBase } from "../reviewing";
import { heldSaid, roleHolds } from "../roles";
import { type NewTaskAsk, newTaskStarts } from "../schedules";
import { type Draft, githubRead, NO_DRAFT } from "../sending";
import { firstPlaceholder, sentOn } from "../slash";
import { hookKey, useStore } from "../store";
import { taskNameForPrompt, taskNameFrom, uniqueTaskName } from "../tree";
import { useWords } from "../useWords";
import type { Words } from "../wording";
import { capitalized, wordsFor } from "../wording";
import { AccountPicker, type Accounts, useAccounts } from "./AccountPicker";
import { AgentNotice } from "./AgentNotice";
import { Autocomplete } from "./Autocomplete";
import { ComposerBox, type ComposerHandle } from "./ComposerBox";
import { EffortPicker } from "./EffortPicker";
import { FastToggle } from "./FastToggle";
import { GameLauncher } from "./GameLauncher";
import { ClockIcon, GroupIcon } from "./IconButton";
import { Incubating } from "./Incubating";
import { IssuePaths } from "./IssueLabels";
import { type LinkNoted, LinkNotice } from "./LinkNotice";
import { ModelPicker } from "./ModelPicker";
import { ModePicker } from "./ModePicker";
import { FromTerminal, NewTaskKeys, PickUp, PromptChips, RepositoryIssues } from "./NewTaskParts";
import { macOnly, onMacOnly } from "./OnTheMac";
import {
    CLAUDE,
    SUPERVISION_LABELS,
    takesEffort,
    takesFast,
    useAgents,
    useEffortDefault,
    useRoles,
    useSlashCommands,
} from "./options";
import { Picker, PickerFace } from "./Picker";
import { ProviderMark } from "./ProviderMark";
import { RoleMenu } from "./Role";
import { Skeleton } from "./Skeleton";
import { VoiceNotice, voiceDropped } from "./VoiceInput";

/** The value of the branch choice that means "create a new branch". */
const NEW_BRANCH = "";

/**
 * Starts a task from a prompt: pick the repository and branch, type, send. With no repository,
 * which is where it starts unless opened for one, it starts a chat.
 */
export function NewTask({ projects }: { projects: Project[] }) {
    const draftProject = useStore((state) => state.draftProject);
    const words = useStore((state) => wordsFor(state.settings?.style));
    const [chosen, setChosen] = useState<string | null>(null);
    const [branch, setBranch] = useState(NEW_BRANCH);
    // The view stays when it is opened again, for another repository or for none: what was
    // picked for the last one must not stand in the way of this one, nor its branch be sent.
    const [openedFor, setOpenedFor] = useState(draftProject);
    const unpick = () => {
        setChosen(null);
        setBranch(NEW_BRANCH);
    };
    if (openedFor !== draftProject) {
        setOpenedFor(draftProject);
        unpick();
    }
    useLinkFollowed(chosen, unpick);
    // Opened by a link, the box waits to be clicked into: a link never gives the keyboard to
    // anything, or the user's next Enter would send what it brought (`linkMoved`).
    const [byLink] = useState(() => useStore.getState().linkMoved);
    // The menu starts on the default from the settings and keeps what the user picks.
    const defaultSupervision = useStore((state) => state.settings?.default_supervision);
    const [pickedSupervision, setSupervision] = useState<Supervision | null>(null);
    const supervision = pickedSupervision ?? defaultSupervision ?? "auto";
    const [agentId, setAgentId] = useState(CLAUDE);
    const [model, setModel] = useState("");
    const [effort, setEffort] = useState<Effort | null>(null);
    const [fast, setFast] = useState(false);
    const [role, setRole] = useState<string | null>(null);
    // A role that changes no files starts in the mode it holds whatever the menu says: its own
    // or what Role defaults choose, Auto only on Claude Code (`roles.rs`). The menu shows it for
    // the first agent alone: a variant on another agent may start in another, such as plan mode
    // on Codex where the menu shows Auto, as the core holds each on its own agent.
    const roles = useRoles();
    const roleDefaults = useStore((state) => state.settings?.role_defaults);
    const held = roleHolds(role, roles, roleDefaults, agentId);
    // More agents to run the same prompt on, each in a task of its own.
    const [variants, setVariants] = useState<Variant[]>([]);
    const agents = useAgents();
    // A task starts with a message to its agent: a screen or a setting has no session yet.
    const commands = sentOn(useSlashCommands(null));

    // The sidebar's plus on a repository or a group preselects it; otherwise the last choice,
    // or none, for a chat. A group takes none of what only a repository has: no branch to start
    // from, environment, account or issue, and nothing is asked of it for them.
    const { repository, group, home, taken } = newTaskPlace(projects, chosen, draftProject);
    const place = placeKind(repository, group);
    const { creating, hookLine } = useCreating(home);
    const noteCreating = useStore((state) => state.noteCreating);
    const says = newTaskSays(words, repository, group);
    // What was typed for this repository and not sent, apart from every other repository's.
    const draft = useStore((state) => state.newTaskDrafts[home] ?? NO_DRAFT);
    const { text: prompt, files, images } = draft;
    const editNewTaskDraft = useStore((state) => state.editNewTaskDraft);
    // The issue the task is started for, if it was started from one: the task records it.
    const issue = useStore((state) => state.newTaskIssues[home] ?? null);
    const linkIssue = useStore((state) => state.linkIssue);
    // The pull request it works on, if it was started from one: it is made on its branch.
    const pull = useStore((state) => state.newTaskPulls[home] ?? null);
    const linkPull = useStore((state) => state.linkPull);
    const branches = useBranchChoices(repository?.name);
    const environments = useEnvironments(repository?.name);
    // What was picked, by repository: one where nothing was picked starts on its default.
    const [picked, setPicked] = useState<Record<string, string>>({});
    // Nothing is ever picked for the chats, which have no environments.
    const environment = picked[home];
    // The account, picked the same way: by repository, none for the chats, which have no
    // default and run on the main account.
    const accounts = useAccounts(repository?.name);
    const [pickedAccount, setPickedAccount] = useState<Record<string, string>>({});
    const account = accountSent(accounts.list ?? [], agentId, pickedAccount[home]);
    // The models offered are those of the account the task runs on, its effort the model's. A
    // model picked on another account that this one does not offer gives way to its default
    // (`kept`), which is shown and sent; the pick stays, for when that account is chosen again.
    const {
        runsOn,
        model: kept,
        takes,
    } = mindOf({ agents, agentId, model }, accounts, home, account);
    // How each other agent's task is set up: as the first, on the account it runs on.
    const how = { supervision, effort, role, agents, account: runsOn };
    const noted = useLinkedMind(
        { home, agents, agentId, account: runsOn },
        { agent: setAgentId, model: setModel },
    );

    // A removed task's name too, since its branch may still be there. The core has the last
    // word: it steps past branches here and on a remote, and the task it makes says its name.
    const from = startBranch(pull, branchAsked(repository, branch, NEW_BRANCH));
    const name = uniqueTaskName(taskBase(pull, from, prompt) || "task", taken);
    const canSend = prompt.trim() !== "" && creating === null;
    const chooseAgent = (value: string) => {
        setAgentId(value);
        setModel("");
    };
    // Starting it later, at a time to choose, with everything it would start with now.
    const later = useSendLater(canSend, {
        home,
        repository,
        draft,
        issue,
        pull,
        from,
        environment: environmentChoice(environments.names, environment),
        account,
        first: { ...setupFor(agentId, kept, supervision, effort, fast, takes), role },
        variants,
        how,
    });

    const send = async () => {
        if (!canSend) {
            return;
        }
        noteCreating(home, NAMING);
        try {
            // A task on a new branch is named for what it is about; one on an existing branch,
            // or a pull request's, keeps that branch's name.
            const asked = mentionsAsWords(prompt.trim());
            const naming = modelNames(from, pull)
                ? await named(home, asked, agentId, account)
                : null;
            const chosen = naming ? uniqueTaskName(naming.name, taken) : name;
            useStore.getState().forgetHookLine(hookKey(home, chosen));
            noteCreating(home, chosen);
            const start = {
                project: home,
                name: chosen,
                title: naming?.title ?? null,
                branch: from,
                environment: environmentChoice(environments.names, environment),
                account,
                setup: { ...setupFor(agentId, kept, supervision, effort, fast, takes), role },
                prompt: expandTokens(prompt.trim()),
                files,
                sessions: mentionedIn(prompt),
                github: githubOf(prompt, repository?.name),
                // Kept by the core as the session's own, once there is a session.
                images: images.map((image) => image.data),
                // GitHub's by its number, or a tracker's by its key.
                ...linkedIssue(issue),
                pull: numberOf(pull),
            };
            // The pull requests and issues it names are read first: the core lists them from that.
            await githubRead(api, home, start.github);
            await startTask(start, true);
            // It is a task now, with the prompt waiting in its session; one that could not be
            // made leaves the prompt here to try again.
            editNewTaskDraft(start.project, NO_DRAFT);
            useStore.getState().takeLink(start.project, "dismiss");
            linkIssue(start.project, null);
            linkPull(start.project, null);
            noteCreating(home, null);
            await startVariants(start, variants, taken, how);
            forgetTokens(prompt);
        } catch (error) {
            reportStartFailed(error);
            await useStore.getState().refresh(api);
            noteCreating(home, null);
        }
    };

    const prompts = usePromptChoice(prompt);

    return (
        <div className="new-task">
            <div className="new-task-column">
                <GameLauncher />
                <h1>{words.newTask}</h1>
                <div className="new-task-compose">
                    <ComposerBox
                        handle={prompts.box}
                        value={prompt}
                        onChange={(text) => editNewTaskDraft(home, { text })}
                        files={files}
                        onFiles={(added) => editNewTaskDraft(home, { files: added })}
                        images={images}
                        onImages={(added) => editNewTaskDraft(home, { images: added })}
                        drawing={draft.drawing}
                        onDrawing={(drawing) => editNewTaskDraft(home, { drawing })}
                        onSend={() => void send()}
                        onSendLater={later}
                        canSend={canSend}
                        sendLabel={says.send}
                        placeholder={says.placeholder}
                        disabled={creating !== null}
                        autoFocus={!byLink}
                        commands={commands}
                        mentionFrom={{ project: home }}
                        githubFrom={repository?.name}
                        dictateInto={{ newTask: home }}
                        above={
                            <>
                                <IssueChip issue={issue} onRemove={() => linkIssue(home, null)} />
                                <PullChip pull={pull} onRemove={() => linkPull(home, null)} />
                                <VariantChips
                                    offered={variantsOffered(branch, pull)}
                                    agents={agents}
                                    account={runsOn}
                                    variants={variants}
                                    onChange={setVariants}
                                />
                            </>
                        }
                    >
                        <PlacePicker
                            projects={projects}
                            home={home}
                            kind={place}
                            onChange={(value) => {
                                setChosen(value);
                                setBranch(NEW_BRANCH);
                            }}
                        />
                        {repository && (
                            <RepositoryPickers
                                branchOffered={pull === null}
                                branch={branch}
                                onBranch={setBranch}
                                branches={branches}
                                environments={environments}
                                environment={environment}
                                onEnvironment={(name) =>
                                    setPicked({ ...picked, [repository.name]: name })
                                }
                                project={repository.name}
                                accounts={accounts}
                                agent={agentId}
                                account={pickedAccount[repository.name]}
                                onAccount={(name) =>
                                    setPickedAccount({ ...pickedAccount, [repository.name]: name })
                                }
                            />
                        )}
                        <ModePicker
                            value={held ?? supervision}
                            agentId={agentId}
                            onChange={setSupervision}
                            held={heldSaid(role, held, words, (mode) => SUPERVISION_LABELS[mode])}
                        />
                        <AgentPicker agents={agents} agentId={agentId} onAgent={chooseAgent} />
                        {takesFast(agentId) && <FastToggle on={fast} onChange={setFast} />}
                        <RoleMenu value={role} onChange={setRole} />
                        <VariantPicker
                            offered={variantsOffered(branch, pull)}
                            agents={agents}
                            account={runsOn}
                            first={{ agent: agentId, model: kept }}
                            variants={variants}
                            onChange={setVariants}
                        />
                        {/* The mind, how hard it thinks and Send later, apart at the end, beside Send. */}
                        <span className="composer-end">
                            <MindPickers
                                agents={agents}
                                agentId={agentId}
                                account={runsOn}
                                model={kept}
                                onModel={setModel}
                                effort={effort}
                                onEffort={setEffort}
                            />
                            <SendLaterButton
                                later={voiceDropped({ newTask: home }, later)}
                                kind={place}
                            />
                        </span>
                    </ComposerBox>
                    <VoiceNotice target={{ newTask: home }} />
                    <LinkNotice home={home} noted={noted} />
                    <AgentNotice agentId={agentId} />
                    <ForkNote pull={pull} />
                    <p className="new-task-note" aria-live="polite">
                        {creating !== null && <Incubating />}
                        {note(creating, hookLine, says.hint, words)}
                    </p>
                    <PromptChips templates={prompts.templates} onChoose={prompts.choose} />
                </div>
                <div className="new-task-more">
                    {repository && <RepositoryIssues project={repository.name} />}
                    <FromTerminal />
                    <PickUp projects={projects} />
                </div>
                <NewTaskKeys place={place} />
            </div>
        </div>
    );
}

interface BoxChipProps {
    /** What the chip names, in full, for the pointer. */
    title: string;
    /** What its × does, which is also the ×'s name. */
    remove: string;
    onRemove(): void;
    /** Moss for what the task is for, such as an issue; outlined otherwise. */
    tone?: "moss";
    /** The icon before the words. */
    icon: ReactNode;
    children: ReactNode;
}

/**
 * A chip over the box for what a new task is for, or also runs on, with a × of its own that
 * takes it off: the issue, the pull request, another agent.
 */
function BoxChip(props: BoxChipProps) {
    return (
        <span className="box-chip" data-tone={props.tone} title={props.title}>
            {props.icon}
            {props.children}
            <button
                type="button"
                className="box-chip-remove"
                aria-label={props.remove}
                title={props.remove}
                onClick={props.onRemove}
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
                </svg>
            </button>
        </span>
    );
}

/**
 * The issue a new task is for, by its number or its Linear or Jira key, with a way to start it
 * for none.
 */
function IssueChip({ issue, onRemove }: { issue: IssueLink | null; onRemove(): void }) {
    if (issue === null) {
        return null;
    }
    const named = refSaid(linkRef(issue));
    const where = trackerWords(issue.tracker_issue?.tracker ?? null);
    return (
        <BoxChip
            tone="moss"
            icon={
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <IssuePaths />
                </svg>
            }
            title={`Started for ${where} issue ${named}: ${issue.title}`}
            remove={`Not for issue ${named}`}
            onRemove={onRemove}
        >
            For issue {named}
        </BoxChip>
    );
}

/**
 * Choosing a saved prompt from its chip under the box: it goes in as the `/` list puts it there,
 * its first place to fill in selected, with what was typed kept under it (`withChosenPrompt`).
 * A prompt put in from elsewhere for New task's box (`putPrompt`), as from the palette, goes in
 * the same way. Never sent.
 */
function usePromptChoice(prompt: string) {
    const box = useRef<ComposerHandle>(null);
    const templates = useStore((state) => state.templates);
    const choose = (text: string) =>
        box.current?.put(withChosenPrompt(prompt, templates, text), firstPlaceholder(text));
    const waiting = useStore((state) => state.promptWaiting);
    // biome-ignore lint/correctness/useExhaustiveDependencies: takes a prompt as one comes, into what is typed then
    useEffect(() => {
        const text = waiting === null ? null : useStore.getState().takePrompt("new-task");
        if (text !== null) {
            choose(text);
        }
    }, [waiting]);
    return { box, templates, choose };
}

/**
 * Follows the links that open New task (`linkLanded`): one that filled another box than the one
 * picked takes the pick away (`unpick`), so that the box it filled is the one shown. A pick of
 * that same box stays, with its branch.
 */
function useLinkFollowed(chosen: string | null, unpick: () => void) {
    const landed = useStore((state) => state.linkLanded);
    const [seen, setSeen] = useState(landed?.at ?? 0);
    if (landed !== null && landed.at !== seen) {
        setSeen(landed.at);
        if (chosen !== null && chosen !== landed.home) {
            unpick();
        }
    }
}

/** What New task has chosen when a link placed in its box asks for an agent and a model. */
interface MindNow {
    home: string;
    /** Every agent, as read: none while they are first read. */
    agents: AgentInfo[];
    agentId: string;
    /** The account the task runs on (`accountRunOn`); `null` for the main one. */
    account: string | null;
}

/** How New task chooses an agent and a model. */
interface MindPick {
    agent(id: string): void;
    model(value: string): void;
}

/** What the note of a link says New task picked when nothing is picked. */
const NOTHING_NOTED: LinkNoted = { chose: { agent: null, model: null }, notChosen: [] };

/**
 * Chooses the agent and model a link placed in box `home` asks for (`linkedMind`), through
 * `pick`, once the agents are read, and once for each link while New task is shown: a pick
 * made after it stays. A new agent starts on its default model unless the link names one. A
 * link that waits beside what was typed chooses nothing until it is taken. Returns what the
 * link placed there chose and what it asked for that is not chosen, for its note.
 */
function useLinkedMind(now: MindNow, pick: MindPick): LinkNoted {
    const linked = useStore((state) => state.newTaskLinked[now.home] ?? null);
    const [chosenFor, setChosenFor] = useState<Record<number, LinkNoted>>({});
    if (linked?.placed && now.agents.length > 0 && chosenFor[linked.at] === undefined) {
        const mind = linkedMind(linked, now.agents, now.agentId, now.account);
        setChosenFor({ ...chosenFor, [linked.at]: mind });
        if (mind.agent !== null) {
            pick.agent(mind.agent);
            pick.model("");
        }
        if (mind.model !== null) {
            pick.model(mind.model);
        }
    }
    return linked?.placed ? (chosenFor[linked.at] ?? NOTHING_NOTED) : NOTHING_NOTED;
}

/** The icon each kind of place is drawn with, as the sidebar draws it. */
const PLACE_ICONS: Record<PlaceKind, () => ReactNode> = {
    repository: () => <RepositoryPaths />,
    group: () => <GroupIcon />,
    chat: () => <ChatPaths />,
};

/** Where the new task goes: a repository, a group, or none for a chat, each with its icon. */
function PlacePicker(props: {
    projects: Project[];
    home: string;
    kind: PlaceKind;
    onChange(home: string): void;
}) {
    const words = useWords();
    return (
        <Picker
            label={words.repository}
            value={props.home}
            onChange={props.onChange}
            options={repositoryChoices(props.projects, words.noRepository, words.terms.group)}
            icon={PLACE_ICONS[props.kind]()}
            className="place-picker"
        />
    );
}

/** A branch leaving the trunk, as the sidebar draws a worktree. */
function BranchPaths() {
    return (
        <>
            <circle cx="5" cy="3.5" r="1.5" />
            <circle cx="5" cy="12.5" r="1.5" />
            <circle cx="11" cy="5.5" r="1.5" />
            <path d="M5 5v6M11 7c0 2.5-2 3-6 4" />
        </>
    );
}

/** An environment: a box things are set up in. */
function PoolPaths() {
    return <path d="M8 1.5l6 3v7l-6 3-6-3v-7zM2 4.5l6 3 6-3M8 7.5v7" />;
}

/** A repository: a bound book with a marker, as the sidebar draws one. */
function RepositoryPaths() {
    return (
        <>
            <path d="M4.5 1.8h8v9.4h-8a1.6 1.6 0 0 0 0 3.2h8v-3.2" />
            <path d="M4.5 1.8a1.6 1.6 0 0 0-1.6 1.6v9.4M6.5 4.6h3.5" />
        </>
    );
}

/** A chat, which has no repository: a speech bubble, as the sidebar draws one. */
function ChatPaths() {
    return <path d="M2.5 3.5h11v7.2H7l-3.2 2.6v-2.6H2.5z" />;
}

/**
 * What a new task is named after: a pull request's branch, an existing branch, or the prompt;
 * a session the prompt mentions is named by its title's words, not by its token.
 */
function taskBase(pull: PullLink | null, from: string | null, prompt: string): string {
    if (pull) {
        return taskNameFrom(pullTaskBase(pull));
    }
    return from === null ? taskNameForPrompt(mentionsAsWords(prompt)) : taskNameFrom(from);
}

/** The branch a new task starts from: none of its own for a pull request's. */
function startBranch(pull: PullLink | null, asked: string | null): string | null {
    return pull ? null : asked;
}

/**
 * The clock that starts the task later, at a time to choose, as ⌘⌥↩ does: off while nothing is
 * typed or a task is being made, and for a chat or a group's task, which are not scheduled,
 * saying so.
 */
function SendLaterButton({ later, kind }: { later: (() => void) | undefined; kind: PlaceKind }) {
    const words = useWords();
    const { task, repository, group } = words.terms;
    const notFor = kind === "group" ? `a ${group}'s` : `a ${words.chat}`;
    const title =
        kind === "repository"
            ? `Send later…: start the ${task} at a time you choose (${writtenHotkey("send-later")})`
            : `Send later…: only a new ${task} of a ${repository} can start later, not ${notFor}`;
    return (
        <button
            type="button"
            className="icon-picker"
            aria-label="Send later…"
            title={title}
            disabled={later === undefined}
            onClick={later}
            {...macOnly("schedule_add")}
        >
            <svg viewBox="0 0 16 16" aria-hidden="true">
                <ClockIcon />
            </svg>
        </button>
    );
}

/** What New task holds, for Send later: as it is when the clock or ⌘⌥↩ is pressed. */
interface Chosen {
    /** What New task keeps its box under: the repository's name, or the chats'. */
    home: string;
    /** `null` for a chat. */
    repository: Project | null;
    draft: Draft;
    issue: IssueLink | null;
    pull: PullLink | null;
    /** The existing branch it starts on; `null` for a new one. */
    from: string | null;
    environment: EnvironmentChoice;
    /** The account it runs on, each other agent's task too. */
    account: AccountChoice;
    /** The first session's setup. */
    first: SessionSetup;
    /** The other agents to run the same prompt on, each in a task of its own, set up as `how`. */
    variants: Variant[];
    how: VariantsHow;
}

/** How each other agent's task is set up: as the first one, on the account they all run on. */
interface VariantsHow {
    supervision: Supervision;
    effort: Effort | null;
    role: string | null;
    /** Every agent, for the models each offers on `account`. */
    agents: AgentInfo[];
    /** The account the tasks run on (`accountRunOn`), by name; `null` for the main account. */
    account: string | null;
}

/**
 * What another agent's task's session is set up with, as the first session is: its model while
 * the account the tasks run on offers it, else its agent's default, and its effort only where
 * that model takes it (`mindOn`), never in fast mode, and for the same role, as each does the
 * same work.
 */
function variantSetup(variant: Variant, how: VariantsHow): SessionSetup {
    const agent = how.agents.find((candidate) => candidate.id === variant.agent);
    const mind = mindOn(agent, how.account, variant.model);
    const { supervision, effort } = how;
    const setup = setupFor(variant.agent, mind.model, supervision, effort, false, mind.takes);
    return { ...setup, role: how.role };
}

/**
 * What the clock and ⌘⌥↩ do in New task: open Send later on what it holds, when it can be
 * sent (`offered`). Nothing for a chat, which is not scheduled.
 */
function useSendLater(offered: boolean, chosen: Chosen): (() => void) | undefined {
    const askToSchedule = useStore((state) => state.askToSchedule);
    const { repository } = chosen;
    if (!offered || repository === null || onMacOnly("schedule_add")) {
        return undefined;
    }
    return () => {
        const fromNewTask = newTaskAsk(chosen, repository);
        askToSchedule({ editing: null, fromBox: null, fromNewTask });
    };
}

/**
 * What Send later opens the editor on: everything `send` starts the task with, but what is
 * settled only at the run. A task on a new branch is named then, by the model, as `send` names
 * it now; one on an existing branch or a pull request's keeps the name it has here. Each other
 * agent starts as `startVariants` starts it: with the role, and never in fast mode.
 */
function newTaskAsk(chosen: Chosen, repository: Project): NewTaskAsk {
    const { draft, issue, pull, from, how } = chosen;
    const typed = draft.text;
    const task: TaskSetup = {
        name: modelNames(from, pull) ? null : taskBase(pull, from, typed) || null,
        branch: from,
        environment: chosen.environment,
        account: chosen.account,
        ...linkedIssue(issue),
        pull: numberOf(pull),
        files: draft.files,
        sessions: mentionedIn(typed),
        github: githubOf(typed, repository.name),
        // Kept by the core as the schedule's own once it is saved, then named here.
        images: [],
    };
    const others = chosen.variants.map((variant) => variantSetup(variant, how));
    return {
        project: chosen.home,
        projectId: repository.id,
        typed,
        prompt: expandTokens(typed.trim()),
        issue,
        pull,
        starts: newTaskStarts(chosen.first, others, task),
        task,
        images: draft.images,
    };
}

/**
 * The account a new task picked as `account` runs on (`accountRunOn`), whose models are
 * offered, the model chosen as it runs there (`mindOn`: its default where that account does
 * not offer it), and that model's entry, whose efforts are offered.
 */
function mindOf(
    chosen: { agents: AgentInfo[]; agentId: string; model: string },
    accounts: Accounts,
    home: string,
    account: AccountChoice,
): { runsOn: string | null; model: string; takes: ModelInfo | null } {
    const names = accountNames(accounts.list ?? [], chosen.agentId);
    const runsOn = accountRunOn(account, defaultFor(accounts.read, home, names));
    const agent = chosen.agents.find((candidate) => candidate.id === chosen.agentId);
    return { runsOn, ...mindOn(agent, runsOn, chosen.model) };
}

/** Whether a model names the new task: only one on a new branch of its own. */
function modelNames(from: string | null, pull: PullLink | null): boolean {
    return from === null && pull === null;
}

/** Whether more agents can be added: only where a new branch of its own is made. */
function variantsOffered(branch: string, pull: PullLink | null): boolean {
    return branch === NEW_BRANCH && pull === null;
}

/** The number of the pull request a new task is for; `null` for none. */
function numberOf(link: { number: number } | null): number | null {
    return link === null ? null : link.number;
}

/** Said under the box for a fork's pull request: the task cannot push back to it. */
function ForkNote({ pull }: { pull: PullLink | null }) {
    const words = useWords();
    if (!pull?.fork) {
        return null;
    }
    return (
        <p className="new-task-pull-note">
            #{pull.number} comes from a fork: the {words.terms.task} works on a copy of its head, as{" "}
            {words.terms.branch} <code>{pullTaskBase(pull)}</code>, and cannot push back to the
            contributor's {words.terms.branch}.
        </p>
    );
}

/** The pull request a new task works on, with a way to start it on none. */
function PullChip({ pull, onRemove }: { pull: PullLink | null; onRemove(): void }) {
    const words = useWords();
    if (pull === null) {
        return null;
    }
    const made = pull.fork
        ? `a copy of the head of #${pull.number}`
        : `the ${words.terms.branch} ${pull.head}`;
    return (
        <BoxChip
            tone="moss"
            icon={
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <circle cx="4.5" cy="3.5" r="1.5" />
                    <circle cx="4.5" cy="12.5" r="1.5" />
                    <circle cx="11.5" cy="12.5" r="1.5" />
                    <path d="M4.5 5v6M11.5 11V6.5a2 2 0 0 0-2-2H7" />
                </svg>
            }
            title={`Made on ${made}: ${pull.title}`}
            remove={`Not on ${words.terms.pullRequest} #${pull.number}`}
            onRemove={onRemove}
        >
            On {words.terms.pullRequest} #{pull.number}
        </BoxChip>
    );
}

interface RepositoryPickersProps {
    /** Whether a branch can be picked: not for a task on a pull request, which is on its own. */
    branchOffered: boolean;
    branch: string;
    onBranch(branch: string): void;
    branches: BranchesRead;
    environments: Environments;
    environment: string | undefined;
    onEnvironment(name: string): void;
    /** The repository the task is made in. */
    project: string;
    accounts: Accounts;
    /** The agent the first session runs on: only Claude Code is offered accounts. */
    agent: string;
    account: string | undefined;
    onAccount(name: string): void;
}

/**
 * What only a task in a repository is asked: the branch it starts from, found by typing part of
 * its name, its environment, and for Claude Code the account it runs on. The chip draws the branch in the same room whatever it is
 * (`BRANCH_ROOM`), cut short if longer, and names it whole under the pointer and in its name.
 * While the branches are read, a skeleton fills that room where the base will be, the pointer
 * finds that they are being read (`branchShown`), and the chip's name and the list say "the
 * default branch".
 */
function RepositoryPickers(props: RepositoryPickersProps) {
    const words = useWords();
    const { choices, loading } = props.branches;
    const { branch, branches } = words.terms;
    const base = choices?.base ?? `the default ${branch}`;
    const shown = branchShown(props.branch, NEW_BRANCH, loading ? null : base, words);
    return (
        <>
            {props.branchOffered && (
                <Autocomplete
                    label={capitalized(branch)}
                    value={props.branch}
                    onChange={props.onBranch}
                    choices={branchChoiceList(
                        choices?.existing ?? [],
                        NEW_BRANCH,
                        `New ${branch} from ${base}`,
                    )}
                    loading={loading}
                    placeholder={`Find a ${branch}`}
                    says={{ loading: `Reading the ${branches}…`, none: `No ${branch} matches` }}
                    title={shown.title}
                    face={
                        <PickerFace
                            icon={<BranchPaths />}
                            prefix={shown.prefix}
                            shown={shown.name ?? <Skeleton width={BRANCH_ROOM} />}
                            mono={true}
                            width={BRANCH_ROOM}
                        />
                    }
                />
            )}
            <EnvironmentPicker
                environments={props.environments}
                picked={props.environment}
                onChange={props.onEnvironment}
            />
            <AccountPicker
                accounts={props.accounts}
                project={props.project}
                agent={props.agent}
                picked={props.account}
                onChange={props.onAccount}
            />
        </>
    );
}

/**
 * The task the new-task view of repository `home` is making, if any, and what making it said
 * last. Kept in the store, by repository: going elsewhere while a task is made and coming back
 * finds it still being made.
 */
function useCreating(home: string): { creating: string | null; hookLine: string | null } {
    const creating = useStore((state) => state.creating[home]);
    const hookLine = useStore((state) =>
        creating === undefined ? undefined : state.hookLines[hookKey(home, creating)],
    );
    return { creating: creating ?? null, hookLine: hookLine ?? null };
}

/** Stands for the task's name while it is still being thought of. */
const NAMING = "";

/**
 * The line under the box: what sending will do, `hint`, said from the start, before anything is
 * typed; or what is being done.
 */
function note(creating: string | null, hookLine: string | null, hint: string, words: Words) {
    if (creating === null) {
        return hint;
    }
    return creating === NAMING
        ? words.namingTask
        : `${words.settingUp(creating)} ${hookLine ?? ""}`;
}

/**
 * What `agent`, which the task is to run on, calls it, on the account it is to run on, or
 * `null` to name it after the prompt. Never fails a send.
 */
async function named(
    project: string,
    prompt: string,
    agent: string | null,
    account: AccountChoice,
): Promise<TaskNaming | null> {
    return api.taskNameFor(project, prompt, agent, account).catch(() => null);
}

interface Start {
    project: string;
    name: string;
    /** The first session's title, if the task was named by a model. */
    title: string | null;
    branch: string | null;
    /** The environment of the project to set the task up in. */
    environment: EnvironmentChoice;
    /** The account the task runs on; each variant's task too. */
    account: AccountChoice;
    setup: SessionSetup;
    prompt: string;
    /** The files the first message points the agent at. */
    files: string[];
    /** The sessions the first message mentions. */
    sessions: number[];
    /** The pull requests and issues the first message mentions, by number. */
    github: number[];
    /** Images pasted into the first message, in base64. */
    images: string[];
    /** The number of the repository's GitHub issue the task is for, if any. */
    issue: number | null;
    /** The Linear or Jira issue the task is for, by its key, if any. */
    tracker_issue: TrackerIssue | null;
    /** The number of the repository's pull request the task works on, if any. */
    pull: number | null;
}

/**
 * Sends the same prompt to every other agent chosen, each from the same base in a task of
 * its own, or each in a chat of its own: each set up beside the others, and shown in the
 * sidebar as it is. One that cannot be started is reported; the others carry on. An existing
 * branch can only be checked out once, so there the variants are left out.
 */
async function startVariants(start: Start, variants: Variant[], taken: string[], how: VariantsHow) {
    // A pull request's branch, like any existing one, is checked out once.
    const also = start.branch === null && start.pull === null ? variants : [];
    const names = variantNames(start.name, also, taken);
    const started = also.map((variant, index) => {
        const setup = variantSetup(variant, how);
        return startTask({ ...start, name: names[index] ?? start.name, setup }, false).catch(
            reportStartFailed,
        );
    });
    await Promise.all(started);
    if (also.length > 0) {
        await useStore.getState().refresh(api);
    }
}

/**
 * Says why a task could not be started, unless it was removed while it was set up: the user
 * did that on purpose, and the prompt is still in the box.
 */
function reportStartFailed(error: unknown) {
    if (!removedWhileSetUp(error)) {
        useStore.getState().report(error);
    }
}

/**
 * Starts the task and its first session, which the core makes at once with the prompt waiting
 * for the task's setup, and opens it if asked to: the session shows the setup as it goes, and
 * the prompt goes once it is done. The core may have stepped past a name that is taken, to
 * `name-2` and so on.
 */
async function startTask(start: Start, show: boolean) {
    const { project, name, title, setup, prompt, files, sessions, github, images, issue, pull } =
        start;
    const { refresh, open } = useStore.getState();
    const { environment, account, tracker_issue } = start;
    const how = { branch: start.branch, environment, account, setup, title };
    const begun = { ...how, prompt, files, sessions, github, images, issue, tracker_issue, pull };
    const { session } = await api.taskStart(project, name, begun);
    await refresh(api);
    if (show) {
        await open(api, session.id);
    }
}

interface VariantsProps {
    /** Whether more agents can be added at all: only where a new branch is made, or a chat. */
    offered: boolean;
    agents: AgentInfo[];
    /** The account the task runs on, each variant's too, whose models are offered. */
    account: string | null;
    variants: Variant[];
    onChange(variants: Variant[]): void;
}

/**
 * What adds another agent to run the same prompt on: every agent with its default and each of
 * its models, found by typing either name. Only where a new branch is made, since each needs
 * its own, or in a chat, where each is a chat of its own. It only adds: its value is never a
 * choice, so the chip stays "Also run on…", and each choice taken becomes one of the chips
 * over the box (`VariantChips`), and leaves the list until that chip is taken off.
 */
function VariantPicker(props: VariantsProps & { first: Variant }) {
    const words = useWords();
    const { agents, variants, onChange } = props;
    const choices = variantChoiceList(agents, [props.first, ...variants], words, props.account);
    if (!props.offered || choices.length === 0) {
        return null;
    }
    const { agent, model } = words.terms;
    return (
        <Autocomplete
            label={`Also run on another ${agent} or ${model}`}
            value=""
            onChange={(key) => onChange([...variants, variantFrom(key)])}
            choices={choices}
            placeholder={`Find by ${agent} or ${model}`}
            says={{ loading: "", none: `No ${agent} or ${model} matches` }}
            face={words.alsoRunOn}
            unset={true}
        />
    );
}

/** The other agents added, over the box, each with a × to take it off again. */
function VariantChips({ offered, agents, account, variants, onChange }: VariantsProps) {
    const words = useWords();
    if (!offered) {
        return null;
    }
    // "Also run on…" without its dots, to say what taking one off undoes.
    const also = words.alsoRunOn.replace(/…$/, "");
    return variants.map((variant) => {
        // As it runs: on its agent's default where the account does not offer its model.
        const label = variantLabel(variantOn(variant, agents, account), agents, account);
        return (
            <BoxChip
                key={variantKey(variant)}
                icon={<ProviderMark icon={iconForAgent(variant.agent)} />}
                title={`${words.alsoRunOn} ${label}`}
                remove={`Do not ${also.toLowerCase()} ${label}`}
                onRemove={() =>
                    onChange(variants.filter((other) => variantKey(other) !== variantKey(variant)))
                }
            >
                + {label}
            </BoxChip>
        );
    });
}

export interface AgentPickersProps {
    agents: AgentInfo[];
    agentId: string;
    /** The account the session runs on, whose models are offered; `null` for the main one. */
    account: string | null;
    model: string;
    onAgent(id: string): void;
    onModel(model: string): void;
    effort: Effort | null;
    onEffort(effort: Effort | null): void;
    fast: boolean;
    onFast(fast: boolean): void;
}

/**
 * What the session is created with. An effort only goes to an agent that takes one, and only
 * if the model chosen takes it (`takes`, from `chosenModel`; `null` where that is not known).
 */
export function setupFor(
    agentId: string,
    model: string,
    supervision: Supervision,
    effort: Effort | null,
    fast = false,
    takes: ModelInfo | null = null,
): SessionSetup {
    const claude = agentId === CLAUDE;
    return {
        agent: claude ? null : agentId,
        model: model || null,
        supervision,
        effort: takesEffort(agentId) ? effortTaken(takes, effort) : null,
        fast: fast && takesFast(agentId),
    };
}

/** The agent menu, shown only when there is a choice, and the models of the chosen agent. */
export function AgentPickers(props: AgentPickersProps) {
    return (
        <>
            <AgentPicker agents={props.agents} agentId={props.agentId} onAgent={props.onAgent} />
            <MindPickers {...props} />
            {takesFast(props.agentId) && <FastToggle on={props.fast} onChange={props.onFast} />}
        </>
    );
}

/** The menu of agents to run on, shown only when there is more than one. */
function AgentPicker(props: { agents: AgentInfo[]; agentId: string; onAgent(id: string): void }) {
    const words = useWords();
    if (props.agents.length < 2) {
        return null;
    }
    return (
        <Picker
            label={capitalized(words.terms.agent)}
            value={props.agentId}
            onChange={props.onAgent}
            options={props.agents.map((candidate) => [candidate.id, candidate.name])}
        />
    );
}

/**
 * The models of the chosen agent on the account it runs on, and how hard it thinks where it
 * takes that: only the efforts the model takes, none for one that takes no effort. An effort
 * chosen that the model does not take shows as the default, which is what is sent (`setupFor`),
 * and comes back with a model that takes it.
 */
function MindPickers(props: Omit<AgentPickersProps, "onAgent" | "fast" | "onFast">) {
    const words = useWords();
    const { agents, agentId, account, model, onModel, effort, onEffort } = props;
    const agent = agents.find((candidate) => candidate.id === agentId);
    const usual = useEffortDefault(agentId, model || null);
    const takes = chosenModel(modelsFor(agent, account), model || null);
    return (
        <>
            <ModelPicker
                label={capitalized(words.terms.model)}
                value={model}
                onChange={onModel}
                choices={modelChoices(agent, account, model || null, words)}
                className="model-picker"
            />
            {takesEffort(agentId) && (
                <EffortPicker
                    value={effortTaken(takes, effort)}
                    applied={usual}
                    model={takes}
                    onChange={onEffort}
                />
            )}
        </>
    );
}

/** A project's environments by name, and the one new tasks are set up in unless told otherwise. */
interface Environments {
    names: string[];
    usual: string | null;
}

const NO_ENVIRONMENTS: Environments = { names: [], usual: null };

/**
 * The menu of a project's environments, on its default until another is picked. A project
 * without any has no menu.
 */
function EnvironmentPicker(props: {
    environments: Environments;
    picked: string | undefined;
    onChange(value: string): void;
}) {
    const words = useWords();
    const { names, usual } = props.environments;
    if (names.length === 0) {
        return null;
    }
    return (
        <Picker
            label={words.environment}
            value={environmentShown(names, usual, props.picked)}
            onChange={props.onChange}
            options={[[OWN_SETUP, words.ownSetup], ...environmentOptions(names, usual)]}
            prefix={words.environmentShort}
            icon={<PoolPaths />}
        />
    );
}

/** The project's environments and its default, read again whenever they may have been edited. */
function useEnvironments(project: string | undefined): Environments {
    const [environments, setEnvironments] = useState(NO_ENVIRONMENTS);
    // The dialog that edits them closing is when they may have changed.
    const editing = useStore((state) => state.environmentsOf);
    // biome-ignore lint/correctness/useExhaustiveDependencies: editing exists to trigger a re-read
    useEffect(() => {
        setEnvironments(NO_ENVIRONMENTS);
        if (project === undefined) {
            return;
        }
        let current = true;
        Promise.all([api.environments(project), api.environmentDefault(project)])
            .then(([read, usual]) => {
                if (current) {
                    setEnvironments({ names: Object.keys(read), usual });
                }
            })
            // Without them the menu is left out, and the core still sets the task up in the
            // project's default.
            .catch(() => undefined);
        return () => {
            current = false;
        };
    }, [project, editing]);
    return environments;
}

/**
 * The branches a task in `project` can start from (`branchesRead`). Ones that could not be read
 * are said, and leave only a new branch to start on.
 */
function useBranchChoices(project: string | undefined): BranchesRead {
    const [read, setRead] = useState<{ project: string; choices: BranchChoices | null } | null>(
        null,
    );
    useEffect(() => {
        setRead(null);
        if (project === undefined) {
            return;
        }
        let current = true;
        api.branchChoices(project)
            .then((choices) => current && setRead({ project, choices }))
            .catch((error: unknown) => {
                if (current) {
                    setRead({ project, choices: null });
                }
                useStore.getState().report(error);
            });
        return () => {
            current = false;
        };
    }, [project]);
    return branchesRead(read, project);
}
