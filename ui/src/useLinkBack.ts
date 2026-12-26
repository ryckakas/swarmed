import { useEffect, useState } from "react";
import { eachLinkUp } from "./tries";

/**
 * How often the link to the Mac came back since what calls this was drawn: what is read by an
 * effect that depends on it is read again each time. Never in the app's own windows.
 */
export function useLinkBack(): number {
    const [times, setTimes] = useState(0);
    useEffect(() => eachLinkUp(() => setTimes((before) => before + 1)), []);
    return times;
}
