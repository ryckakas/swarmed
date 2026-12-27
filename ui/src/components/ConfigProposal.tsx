import { type FormEvent, useState } from "react";
import { NeedsHost, useHostOff } from "./NeedsHost";
import { PressSaid } from "./PressSaid";
import { useAnswer } from "./useAnswer";

interface Props {
    sessionId: number;
    requestId: string;
    /** What is asked, in a line. */
    title: string;
    /** The change itself, as it would be made; for a secret, the agent's why. */
    detail: string;
    /** The variable whose value the user is asked to type, for a repository's secret. */
    secret: string | null;
    /** How it was answered; `null` while it waits. */
    accepted: boolean | null;
}

/**
 * A change to Swarmed's own configuration that an agent asked for and only the user can make:
 * a rule for every agent, a command that will run later. It shows exactly what would be kept,
 * and nothing is kept until it is accepted here. A repository's secret is asked for by name
 * alone, and its value is typed here (`SecretAsked`).
 */
export function ConfigProposal({ secret, accepted, ...asked }: Props) {
    const { title, detail } = asked;
    if (accepted !== null) {
        return <Answered title={title} detail={detail} secret={secret} accepted={accepted} />;
    }
    return secret === null ? <Proposed {...asked} /> : <SecretAsked {...asked} name={secret} />;
}

/** What is asked, while it waits. */
type Asked = Pick<Props, "sessionId" | "requestId" | "title" | "detail">;

/** How a proposal was answered, in a line where it was made. */
function Answered({
    title,
    detail,
    secret,
    accepted,
}: Pick<Props, "title" | "detail" | "secret"> & {
    accepted: boolean;
}) {
    const why = detail.split("\n")[0] ?? "";
    if (secret !== null) {
        return (
            <p className="asked">
                {accepted ? "You kept" : "You declined"} the secret{" "}
                <span className="mono">{secret}</span>
                {why && `: ${why}`}
            </p>
        );
    }
    return (
        <p className="asked">
            {accepted ? "You accepted" : "You declined"}: {title.replace(/\?.*$/, "")}
            {why && ": "}
            {why && <span className="mono">{why}</span>}
        </p>
    );
}

function Proposed({ sessionId, requestId, title, detail }: Asked) {
    const { sent, sought, answer: send } = useAnswer<boolean>(sessionId, requestId);
    const answer = (accepted: boolean) => send(accepted, { kind: "proposal", accepted });
    return (
        <section className="permission" aria-label="Proposed change" aria-busy={sent !== null}>
            <p className="permission-ask">{title}</p>
            {detail && <pre className="permission-what">{detail}</pre>}
            <p className="permission-why">
                The agent proposed this change to Swarmed's settings. It is not in effect unless you
                accept it.
            </p>
            <div className="permission-actions">
                <button
                    type="button"
                    className="button button-primary"
                    onClick={() => answer(true)}
                    disabled={sent !== null}
                >
                    <PressSaid
                        label="Accept"
                        going="Accepting…"
                        pressed={sent === true}
                        sought={sought}
                    />
                </button>
                <button
                    type="button"
                    className="button"
                    onClick={() => answer(false)}
                    disabled={sent !== null}
                >
                    <PressSaid
                        label="Decline"
                        going="Declining…"
                        pressed={sent === false}
                        sought={sought}
                    />
                </button>
            </div>
        </section>
    );
}

/**
 * A repository's secret an agent asked for by its name, with why. The user types its value
 * here, and Keep sends it with the answer straight to the keychain: the agent never sees it,
 * and every agent of the repository's tasks gets it as a variable of that name from its next
 * start. While the Mac cannot be reached it can be typed all the same, and not sent.
 */
function SecretAsked({ sessionId, requestId, title, detail, name }: Asked & { name: string }) {
    // The value lives in this card alone, and is cleared once sent, kept or not. Unlike unsent
    // text in a message box it is never put in the store's drafts, recall or the inbox: each is
    // one more place it could be read from or carried on, and a secret goes to the keychain only.
    const [value, setValue] = useState("");
    const { sent, sought, answer } = useAnswer<boolean>(sessionId, requestId);
    const off = useHostOff();
    const keep = (event: FormEvent) => {
        event.preventDefault();
        if (value.trim() !== "" && sent === null && !off) {
            answer(true, { kind: "secret", value });
            setValue("");
        }
    };
    const decline = () => {
        answer(false, { kind: "proposal", accepted: false });
        setValue("");
    };
    return (
        <form
            className="permission"
            aria-label="Asked for a secret"
            aria-busy={sent !== null}
            onSubmit={keep}
        >
            <p className="permission-ask">{title}</p>
            {detail && <p className="permission-what secret-why">{detail}</p>}
            <input
                type="password"
                className="key-input"
                aria-label={`Value of ${name}`}
                placeholder={`Paste or type the value of ${name}`}
                autoComplete="off"
                spellCheck={false}
                value={value}
                disabled={sent !== null}
                onChange={(event) => setValue(event.target.value)}
            />
            <p className="permission-why">
                Every command the agent runs in this repository's tasks can read it, and so could
                print it. It is kept in the macOS Keychain; the conversation never holds it.
            </p>
            <NeedsHost>
                <div className="permission-actions">
                    <button
                        type="submit"
                        className="button button-primary"
                        disabled={sent !== null || value.trim() === ""}
                    >
                        <PressSaid
                            label="Keep"
                            going="Keeping…"
                            pressed={sent === true}
                            sought={sought}
                        />
                    </button>
                    <button
                        type="button"
                        className="button"
                        onClick={decline}
                        disabled={sent !== null}
                    >
                        <PressSaid
                            label="Decline"
                            going="Declining…"
                            pressed={sent === false}
                            sought={sought}
                        />
                    </button>
                </div>
            </NeedsHost>
        </form>
    );
}
