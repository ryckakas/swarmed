import { accountSaid, MAIN_ACCOUNT } from "../accounts";
import { extraCanPay } from "../extraUsage";
import { accountWindows, dismissalOf, usageNotice, usageNoticeText } from "../rateLimit";
import { useStore } from "../store";
import { findSession } from "../tree";
import { useAccountUsage } from "../useAccountUsage";
import { CLAUDE } from "./options";

/**
 * The usage notice of the account of the Claude Code session on screen, at the top of the
 * window: the highest level any usage window has reached, from that account's newest figures,
 * so the same in every session on it, and naming it where it is not the main account.
 * Dismissed, it stays away on that account until a window reaches a higher level, one that
 * reset climbs back to a level, or one first reported since reaches one (`heldBack`); another
 * account's notice is its own, dismissed apart.
 */
export function UsageNotice() {
    const session = useStore((state) => findSession(state.projects, state.selectedSessionId));
    const mode = useStore((state) => state.settings?.limit_warnings ?? "frequent");
    const account = session?.account ?? null;
    const dismissed = useStore((state) => state.usageDismissed[account ?? MAIN_ACCOUNT] ?? null);
    const dismiss = useStore((state) => state.dismissUsage);
    const { usage, now } = useAccountUsage(CLAUDE, account);
    if (session?.agent !== CLAUDE) {
        return null;
    }
    const windows = accountWindows(usage, now);
    const paying = extraCanPay(usage, now);
    const notice = usageNotice(windows, paying, mode, dismissed, now);
    if (notice === null) {
        return null;
    }
    return (
        <div className="usage-notice" role="status">
            <span>
                {accountSaid(account)}
                {usageNoticeText(notice, new Date(now * 1000))}
            </span>
            <button
                type="button"
                className="button"
                onClick={() => dismiss(account, dismissalOf(windows, paying))}
            >
                Dismiss
            </button>
        </div>
    );
}
