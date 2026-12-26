import type { Session } from "../api/types";
import type { FileShown } from "../store";

interface Props {
    /** The session on screen, whose conversation it lies over. */
    session: Session;
    file: FileShown;
}

/** A changed file, open over the conversation it was opened from. */
export function FilePage({ session, file }: Props) {
    return (
        <section className="phone-file" aria-label={file.path} data-session={session.id}>
            {file.path}
        </section>
    );
}
