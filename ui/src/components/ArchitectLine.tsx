import { type Architect, architectSaid } from "../deciding";
import { useWords } from "../useWords";

/** The line of a request's prompt that says which architect was asked too; none without one. */
export function ArchitectLine({ architect }: { architect: Architect | null }) {
    const said = architectSaid(architect, useWords());
    return said === null ? null : <p className="permission-why">{said}</p>;
}
