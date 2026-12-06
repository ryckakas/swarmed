import { Fragment } from "react";
import { type NoticeDetail, noticeState, type TaskNotice } from "../taskNotices";
import { useWords } from "../useWords";
import { Copyable } from "./Copyable";

interface Props {
    notice: TaskNotice;
    /** The number of the paste it was in, `null` for one typed. */
    pasted: number | null;
}

/**
 * A task notification in a message the user sent, drawn as a card (`taskNotices.ts`): how the
 * task ended, in the Background list's words, and its one line about the task first, so that a
 * folded message shows them; then that it is a task notification, pasted or not, and the usage
 * it reports; and under a fold every other field as said and the block as it was sent, to read
 * and copy. Only a way to draw the user's own words: it sits in their message, under whatever
 * says where that came from, and nothing in it is a link, opens a file or acts.
 */
export function TaskNoticeCard({ notice, pasted }: Props) {
    const words = useWords();
    const state = noticeState(notice.status);
    const what = notice.summary ?? notice.taskId;
    return (
        <div className="task-notice" data-state={state ?? undefined}>
            <p className="task-notice-head">
                {notice.status !== null && (
                    <span className="task-notice-state">
                        {state === null ? notice.status : words.backgroundState[state]}
                    </span>
                )}
                {what !== null && <span className="task-notice-what">{what}</span>}
            </p>
            <p className="task-notice-facts">
                <span>{pasted === null ? "Task notification" : "Task notification, pasted"}</span>
                {notice.usage.map((figure, index) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: a notice's figures never change
                    <span key={index}>{figure.said}</span>
                ))}
            </p>
            <details className="task-notice-more">
                <summary>{notice.details.length > 0 ? "Details and raw text" : "Raw text"}</summary>
                {notice.details.length > 0 && <Details details={notice.details} />}
                <Copyable text={notice.raw} className="task-notice-raw">
                    <pre>{notice.raw}</pre>
                </Copyable>
            </details>
        </div>
    );
}

/** The fields under the fold, each as said: an id or a path as code, never a link. */
function Details({ details }: { details: NoticeDetail[] }) {
    return (
        <dl className="task-notice-details">
            {details.map((detail, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: a notice's fields never change
                <Fragment key={index}>
                    <dt>{detail.label}</dt>
                    <dd>{detail.code ? <code>{detail.text}</code> : detail.text}</dd>
                </Fragment>
            ))}
        </dl>
    );
}
