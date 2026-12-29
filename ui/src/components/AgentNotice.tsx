import { agentPart } from "../settingsMenu";
import { useStore } from "../store";
import { useWords } from "../useWords";
import { useNotInstalled } from "./options";

/**
 * Said on the new-task screen when the agent about to be used is not on this Mac: what is
 * missing, and the way to where it can be installed. Nothing is shown while that is unknown.
 */
export function AgentNotice({ agentId }: { agentId: string }) {
    const words = useWords();
    const showSettings = useStore((state) => state.showSettings);
    const missing = useNotInstalled(agentId).find(({ id }) => id === agentId);
    if (missing === undefined) {
        return null;
    }
    return (
        <p className="agent-notice" role="status">
            {missing.name} is not installed on this Mac.
            <button
                type="button"
                className="button"
                onClick={() => showSettings(true, "agents", agentPart(agentId))}
            >
                {words.installInSettings}
            </button>
        </p>
    );
}
