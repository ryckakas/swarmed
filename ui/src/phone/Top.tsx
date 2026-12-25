import { Problem } from "../App";
import { UpdatedNotice } from "../components/UpdatedNotice";
import { LinkLine } from "./LinkLine";
import type { Line } from "./linkSaid";

/**
 * What the phone screens say above everything else, whatever screen shows: the one place for a
 * line or a mark that holds for all of them, such as that the Mac cannot be reached, or which
 * host this is. In the flow, so that a line takes its room and covers nothing.
 */
export function Top({ line }: { line: Line }) {
    return (
        <div className="phone-top">
            <LinkLine line={line} />
            <Problem />
            <UpdatedNotice />
        </div>
    );
}
