import { useEffect, useRef } from "react";
import type { Supervision } from "../api/types";
import { CLAUDE } from "../claude";
import type { Architect } from "../deciding";
import { focusIsFree } from "../focus";
import { writtenHotkey } from "../hotkeys";
import { questionsOf } from "../questions";
import { planKeptSaid } from "../roles";
import { useStore } from "../store";
import { PLAN_TOOL, permissionDetails } from "../transcript";
import { findSession } from "../tree";
import { supervisionTaken } from "../unasked";
import { useWords } from "../useWords";
import { ArchitectLine } from "./ArchitectLine";
import { remoteWindow } from "./OnTheMac";
import { afterPlan, SUPERVISION_LABELS, useAgent, useRoles } from "./options";
import { PressSaid } from "./PressSaid";
import { QuestionPrompt } from "./QuestionPrompt";
import { useTouch } from "./touch";
import { useAnswer } from "./useAnswer";

interface Props {
    sessionId: number;
    requestId: string;
    toolName: string;
    input: unknown;
    description: string | null;
    /** The architect it was put to, which may answer before the user; `null` for none. */
    architect: Architect | null;
}

/**
 * The agent asking for a decision: questions it puts to the user are answered where they
 * stand, anything else is allowed or denied. A plan can also be discussed through the composer
 * while its request stays pending, until the user sends feedback or answers it.
 */
export function PermissionPrompt(props: Props) {
    const questions = questionsOf(props.toolName, props.input);
    if (questions) {
        const { sessionId, requestId, architect } = props;
        return (
            <QuestionPrompt
                sessionId={sessionId}
                requestId={requestId}
                questions={questions}
                architect={architect}
            />
        );
    }
    return <ToolPrompt {...props} />;
}

/** The agent asking to do something. It is the loudest thing on screen until it is answered. */
function ToolPrompt(props: Props) {
    const proposePlanChanges = useStore((state) => state.proposePlanChanges);
    const { sessionId, requestId, toolName, input, description } = props;
    const { sent, sought, answer } = useAnswer<"allow" | "deny">(sessionId, requestId);
    const words = usePromptWords(toolName, sessionId);
    const needYou = useWords().status.waiting[0] ?? "Needs you";
    const details = permissionDetails(input);
    const allow = useRef<HTMLButtonElement>(null);
    const touch = useTouch();
    // The shortcuts answer the focused pane's request only: elsewhere their keys would mislead.
    const keyed = useStore((state) => state.selectedSessionId === sessionId);
    // Focused as it appears, so Enter allows and Tab then Enter denies: but only while nothing
    // else has the keyboard, and only in the focused pane. Taken from the message box, the
    // next key typed would answer. Never under a finger: no key is meant for it, and one on its
    // way to the message box, or a screen reader's double tap, would answer.
    // biome-ignore lint/correctness/useExhaustiveDependencies: only as the request appears
    useEffect(() => {
        const focused = useStore.getState().selectedSessionId === sessionId;
        if (!touch && focused && focusIsFree(document.activeElement, document.body)) {
            allow.current?.focus();
        }
    }, []);
    return (
        <section
            className="permission"
            aria-label={`${needYou}: permission`}
            aria-busy={sent !== null}
        >
            <div className="permission-head">
                <svg className="permission-icon" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M8 1.5l5.5 2v4c0 3.5-2.4 6-5.5 7-3.1-1-5.5-3.5-5.5-7v-4z" />
                </svg>
                <div className="permission-title">
                    <p className="permission-ask">{words.ask}</p>
                    {description && <p className="permission-why">{description}</p>}
                    <ArchitectLine architect={props.architect} />
                </div>
            </div>
            {/* A plan is shown in full just above, as the agent's own words. */}
            {words.note || details === null ? (
                <p className="permission-why">{words.note ?? "Action details are unavailable."}</p>
            ) : (
                <pre className="permission-what">{details}</pre>
            )}
            <div className="permission-actions" data-keyed={keyed}>
                <button
                    ref={allow}
                    type="button"
                    className="button button-primary"
                    onClick={() => answer("allow", { kind: "allow" })}
                    disabled={sent !== null}
                >
                    <PressSaid
                        label={words.allow}
                        going={words.allowing}
                        pressed={sent === "allow"}
                        sought={sought}
                    />
                    <kbd className="permission-key">{writtenHotkey("allow")}</kbd>
                </button>
                {/* Second, so that Tab then Enter denies; at the far end when nothing follows it. */}
                <button
                    type="button"
                    className="button permission-deny"
                    onClick={() => answer("deny", { kind: "deny", refusal: words.refusal })}
                    disabled={sent !== null}
                >
                    <PressSaid
                        label={words.deny}
                        going={words.denying}
                        pressed={sent === "deny"}
                        sought={sought}
                    />
                    <kbd className="permission-key">{writtenHotkey("deny")}</kbd>
                </button>
                {toolName === PLAN_TOOL && (
                    <button
                        type="button"
                        className="button"
                        onClick={() => proposePlanChanges(sessionId, requestId)}
                        disabled={sent !== null}
                    >
                        Propose changes
                    </button>
                )}
            </div>
        </section>
    );
}

/**
 * How the question is put: a plan is approved, anything else is allowed. A plan of a session
 * whose role changes no files is handed on once approved, and the prompt says so.
 */
function usePromptWords(toolName: string, sessionId: number) {
    const usual = useStore((state) => state.settings?.default_supervision);
    const role = useStore((state) => findSession(state.projects, sessionId)?.role ?? null);
    const agentId = useStore((state) => findSession(state.projects, sessionId)?.agent ?? CLAUDE);
    const agent = useAgent(agentId);
    const elsewhere = remoteWindow();
    const next = afterPlan(usual, agent, elsewhere);
    // The mode a role hands its plan on in asks too, where approving it from here has it ask.
    const label = (supervision: Supervision) =>
        SUPERVISION_LABELS[supervisionTaken(supervision, agent, elsewhere)];
    const kept = planKeptSaid(role, useRoles(), useWords(), label);
    if (toolName !== PLAN_TOOL) {
        return {
            ask: `Allow ${toolName}?`,
            note: null,
            allow: "Allow",
            allowing: "Allowing…",
            deny: "Deny",
            denying: "Denying…",
            refusal: "The user declined this action.",
        };
    }
    return {
        ask: "Approve this plan?",
        note:
            kept ??
            `Once approved, the agent starts on it and plan mode ends: ${SUPERVISION_LABELS[next].toLowerCase()}.`,
        allow: "Approve plan",
        allowing: "Approving…",
        deny: "Keep planning",
        denying: "Sending back…",
        refusal: "The user does not approve this plan yet and will say what to change.",
    };
}
