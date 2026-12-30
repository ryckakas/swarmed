import type { PageFound, ViewAnswer, WindowFound } from "./types";

// Whether the sample's page keeps agents' views and MCP apps off the network (`viewRule.ts`), which
// decides how they show. It says that it does, unless the address asks for another kind:
//
// - `?views=press`: it cannot, as in a window on a macOS that lacks a switch for that. Each waits
//   for a press. With `?remote` too, as in a browser that does not heed what they are sent with.
// - `?views=wait`: that is not known yet, and never will be. Their places stand empty.
// - `?remote&views=none`: the Mac has no port for them. They show on the Mac.
//
// The sample runs no check of the browser it is looked at in.

/** The kind of page the address `search` asks for. */
function asked(search: string): string | null {
    return new URLSearchParams(search).get("views");
}

/** What of `served` the sample's Mac serves to a window elsewhere at the address `search`. */
export function servedWithViews(search: string, served: readonly string[]): readonly string[] {
    const without = ["view_put", "app_put"];
    return asked(search) === "none" ? served.filter((name) => !without.includes(name)) : served;
}

/** What the core says to the sample's page at the address `search`, which found `found`. */
export async function sampleRule(
    search: string,
    found: PageFound | WindowFound,
): Promise<ViewAnswer> {
    if (found === "nowhere") {
        return { rule: "not_shown" };
    }
    switch (asked(search)) {
        case "press":
            return { rule: "after_press" };
        case "wait":
            return new Promise(() => undefined);
        default:
            return { rule: "held" };
    }
}
