import type { RequestItem } from "../pending";
import { ConfigProposal } from "./ConfigProposal";
import { PermissionPrompt } from "./PermissionPrompt";
import { QuestionPrompt } from "./QuestionPrompt";
import { SiteAsked } from "./SiteAsked";

interface Props {
    item: RequestItem;
    sessionId: number;
}

/** One request of a conversation. */
export function Request({ item, sessionId }: Props) {
    switch (item.kind) {
        case "permission":
            return (
                <PermissionPrompt
                    sessionId={sessionId}
                    requestId={item.requestId}
                    toolName={item.toolName}
                    input={item.input}
                    description={item.description}
                />
            );
        case "proposal":
            return (
                <ConfigProposal
                    requestId={item.requestId}
                    title={item.title}
                    detail={item.detail}
                    secret={item.secret}
                    accepted={item.accepted}
                />
            );
        case "site":
            return <SiteAsked sessionId={sessionId} item={item} />;
        case "asked":
            if (item.said !== null) {
                return (
                    <p className="asked">
                        <span className="mono">/{item.command}</span> {item.said}
                    </p>
                );
            }
            return (
                <QuestionPrompt
                    sessionId={sessionId}
                    requestId={item.requestId}
                    questions={item.questions}
                    command={item.command}
                />
            );
    }
}
