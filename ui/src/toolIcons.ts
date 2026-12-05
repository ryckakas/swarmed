// Which icon a tool call's line shows, from the tool's name alone. Agents name their tools in
// their own ways (Claude Code's `Bash`, another's `shell` or `exec_command`), so the name is
// read word by word, in any case. Pure, so it can be tested; `ToolCall.tsx` draws them.

/** What a tool does, as far as its icon says: run a command, read, change a file, and so on. */
export type ToolIconKind =
    | "terminal"
    | "read"
    | "edit"
    | "search"
    | "web"
    | "agent"
    | "list"
    | "server"
    | "tool";

/** In order: the first kind one of whose words the name holds wins, so the web's search is the web's. */
const KINDS: [words: string[], kind: ToolIconKind][] = [
    [["web", "fetch", "browse", "browser", "url", "http"], "web"],
    [["bash", "shell", "sh", "exec", "command", "terminal", "run"], "terminal"],
    [["task", "agent", "subagent", "spawn"], "agent"],
    [["todo", "plan"], "list"],
    [["edit", "write", "patch", "create", "replace", "notebook"], "edit"],
    [["grep", "glob", "search", "find", "ls", "list"], "search"],
    [["read", "view", "cat", "open"], "read"],
];

/** The words of a tool's name, however it joins them: "WebFetch", "exec_command", "read-file". */
function wordsOf(name: string): string[] {
    return name
        .replace(/([a-z])([A-Z])/g, "$1 $2")
        .toLowerCase()
        .split(/[^a-z]+/)
        .filter(Boolean);
}

/**
 * The icon for a tool, by its name: an MCP server's tool as a server's whatever it does, else by
 * the words of its name; a wrench for one whose words say nothing known.
 */
export function toolIcon(name: string): ToolIconKind {
    if (name.startsWith("mcp__")) {
        return "server";
    }
    const words = wordsOf(name);
    return KINDS.find(([known]) => words.some((word) => known.includes(word)))?.[1] ?? "tool";
}
