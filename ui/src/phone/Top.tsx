import { Problem } from "../App";
import { UpdatedNotice } from "../components/UpdatedNotice";

/**
 * What the phone screens say above everything else, whatever screen shows: the one place for a
 * line or a mark that holds for all of them, such as that the Mac cannot be reached, or which
 * host this is. In the flow, so that a line takes its room and covers nothing.
 */
export function Top() {
    return (
        <div className="phone-top">
            <Problem />
            <UpdatedNotice />
        </div>
    );
}
