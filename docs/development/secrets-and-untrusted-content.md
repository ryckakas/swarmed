# Secrets, what is the user's alone, and untrusted content

[← Back to README](../../README.md)

What users are promised is in [SECURITY.md](../../SECURITY.md): a change that makes a promise there
untrue updates it. These are the rules that keep the promises.

## Secrets

- **API keys stay in the keychain** (`secrets.rs`): never returned, logged or written to
  Swarmed's files, and `Debug` prints names only. Keep it that way.
- **Tracker sign-ins stay in the keychain too** (`trackers/tokens.rs`): Linear's and Jira's
  tokens are never returned, logged, written to Swarmed's files or handed to an agent; the store
  keeps only the signed-in name. No agent can reach signing in.
- **MCP server definitions hold secrets** (`mcp.rs`, `mcp_pool.rs`, `mcp_own.rs`): passed on,
  never logged, and `McpServer`'s `Debug` leaves values out. Secrets of Swarmed's own servers are
  in the keychain: a front end sets one and never reads it. Claude Code gets its servers in a file
  only the user can read (`run/agents/<session>/`), never on its command line, where `ps` shows
  them. Nothing is written into an agent's own files.
- **A repository's `.mcp.json` is the branch author's, not the user's**: other agents get its
  servers only once the user approved them in Claude Code (`claude_code_servers_to_share`).
- **The phone app's host key** (`phone_app.rs` in the core) is in a file only the user can read, and
  set back to that as it is read: never logged, shown or handed to an agent, and its `Debug` prints
  nothing of it. The host ID, its public half, is told to a phone in pairing alone, and never logged
  or published, which also takes [keeping iroh's log calls out](lints-and-ci.md#dependencies). Of a
  revoked phone nothing is kept but its public key.
- **Notes may hold credentials** (`notes.rs`): never logged, never handed to an agent.
- **Swarmed never handles Claude.ai credentials.** It only shapes the child's environment
  (`Auth`).
- **Of Claude Code's `get_settings` and `get_usage` answers only the model, the effort and the
  usage figures are read** (`agent/claude.rs`), and of its `initialize` answer only each
  model's value, displayName, description, resolvedModel and efforts, and `claude_code_version`
  (`agent/claude/models.rs`): the rest is never kept, passed on or logged.

## What is the user's alone

- **Nothing asks for usage on its own**, on a timer or when a figure is looked at: only the user
  does (their choice, so that looking costs nothing; keep it so). `docs/coding-agents.md` says
  how fresh the figures are because of it (`account_usage.rs`).
- **Only the user's eyes:** Claude Code's screens (`AgentEvent::Screen`), the Claude Code opened
  in a session's terminal, an interactive helper's terminal and what its hooks were handed
  (`helpers.rs`), what a background command printed (`background.rs`), what a background
  action printed (`action_runs.rs`), an image a tool returned (`returned.rs`), what dictation
  hears (`dictation.rs`) and a snapshot (`snapshots.rs`, which may hold `.env`) are never
  logged, or handed to an agent, another session, a fork, the cloud or search. An export of a
  conversation (`export.rs`) leaves them out too, and has the terminal output that went to the
  agent and pasted images only if asked. A paired device is the user's eyes (`pairing.rs`): the
  server logs nothing of what passes through it.
- **The user's terminal is the user's** (`terminal.rs`): its output is never stored, an agent
  cannot type into it, and an action's command is typed there, where the user sees it, unless
  the user set it to run in the background (`action_runs.rs`). No terminal gives a program the
  clipboard's contents: OSC 52 only writes (`TerminalBox.tsx`).
- **A path from a front end** is refused unless it stays inside the worktree, by its wording
  (`stays_inside`) and once links are followed (`files::inside`).
- **Attaching a file is naming its path** (`attach.rs`): nothing is uploaded or copied. A pasted
  image is the one part kept, as a file in the session's `attachments/` (`pasted.rs`), then
  attached by path: no agent is sent image content, and `UserMessage` stays text.

## Untrusted content

- **Agent HTML never runs as the app.** A view (an `html-view` block, `show_html`, or a changed
  HTML file's preview in Changes, `versions.rs`) is shown only in a sandboxed frame from
  `swarmed-view://`, or for a paired browser `swarmed-serve`'s views port (its `views.rs`),
  under its own policy (`views.rs`, `view_response` in the app crate). Tauri checks no
  capability for that scheme: never show agent HTML in the app's own origin, never loosen the
  app's policy for it, never hand a frame the invoke key or the token. How views are shown is in
  [HTML views](../architecture.md#html-views).
- **An MCP app is a third party's HTML** (`apps.rs`, `mcpApps.ts`): every rule of a view and
  more. What it may do is decided in `mcpApps.ts`; anything else is refused.
- **What others wrote on GitHub is anyone's.** An issue is drawn only with `UntrustedMarkdown`,
  in the window, never in a view or a frame. Nothing may make the window fetch an address: it
  loads images only from `data:` addresses (`session_image`, `Markdown.tsx`, `issueHtml.ts`). A
  review or comment is told by who, never what; with `fix_pull_requests` on, its text goes to the
  agent alone, inside `<github_data>` tags (`pull_fixes.rs`). With `push_pull_request_fixes` on
  too, that agent is asked to push what it makes of it, so neither is ever within an agent's reach.
- **A custom layout or `terminal.json` holds values, never structure** (`layouts.rs`,
  `termconfig.rs`): agents save a layout at once only because it can hide or move nothing.
- **The user's stylesheet can hide anything** (`stylesheet.rs`): nothing of an agent's reaches
  it through Swarmed, and the window applies only what the user saved or accepted, never the
  file as it is on disk.
