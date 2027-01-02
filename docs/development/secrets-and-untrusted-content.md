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
  never logged, and `McpServer`'s `Debug` says its kind and the names of its variables and headers.
  A list shows a server as its file has it, with nothing filled in from the environment: only what
  an agent is handed is filled in (`Written` in `mcp.rs`). Secrets of Swarmed's own servers are in
  the keychain: a front end sets one and never reads it. Claude Code gets its servers in a file only
  the user can read (`run/agents/<session>/`), never on its command line, where `ps` shows them.
  Nothing is written into an agent's own files.
- **A repository's `.mcp.json` is the branch author's, not the user's**: a server in it is handed
  to an agent only once the user approved it in Claude Code (`claude_code_servers_to_share`). That
  goes for the other agents (`OwnConfig::mcp_servers`) and for Claude Code itself
  (`OwnConfig::mcp_handed_back`), which would start one handed back to it without asking.
- **The phone app's host key** (`phone_app.rs` in the core) is in a file only the user can read, and
  set back to that as it is read: never logged, shown or handed to an agent, and its `Debug` prints
  nothing of it. The host ID, its public half, leaves this Mac for the relays and in a pairing code
  alone, and is never logged or published, which also takes [keeping iroh's log calls
  out](lints-and-ci.md#dependencies). Of a revoked phone nothing is kept but its public key and, for
  a while, what the last push to it takes, as told next.
- **What a push to a phone app takes** (`phone_push.rs` in the core): the signing key, in a file
  kept as the host key's is (`key_file.rs`), and, in the phone's row of the store, its push address,
  its public key and its secret. As the user revokes the phone, these three move to where its key is
  kept, for the last push (`phone_push/last.rs`), and are deleted once that is over. With all of
  them anybody could show notices on that phone. So none is in a log, an event, an answer to a
  phone, an error or a `Debug`, or told to an agent or a page. A front end hears of a phone only
  whether it gets notices, or why they stopped (`PhonePush`). The public half of the signing key
  alone goes out: to a phone that asks for it, and to Google with each push.
- **Who uses this Mac is nobody's to know** (`phone_push/at_mac.rs`): what macOS prints as Swarmed
  asks whether somebody does has the names of its users in it. Two values are read of it, and
  nothing of it is logged, kept or put into an error.
- **A phone app's pairing code** (`phone_pairing.rs` in the core) is shown to the user and goes
  nowhere else: never logged, handed to an agent or stored. The store keeps the public half of its
  key, and `Debug` shows neither the code nor its QR code. A window has it from the reply to its
  start alone, never from an event (`phone_settings.rs`). The number goes into no log either. Only
  a press of the user's copies the code. From then on it lies on the clipboard, which other apps can
  read, clipboard managers keep and the user's other devices may share. What protects then is the
  number and the yes.
- **The phone's key for a host** is on the phone alone (`hosts/` in the phone app): encrypted by the
  Android Keystore before it is written, in the folder that Android leaves out of backups, and bound
  to that host. No key, code, address or relay is in a log, a `toString`, a saved screen state or a
  file's name there. The app takes a code from the clipboard only as the user presses the button for
  it, and shows it in no text field.
- **Unsent text in the phone app** (`page/KeptDrafts.kt` there) may hold anything that people type
  or paste. It is on the phone's disk encrypted alone, with the names of its places and the times,
  by a key of its own in the Android Keystore, and bound to the host and the pairing. No text, no
  place and no length of one is in a log, an exception's text, a `toString` or a saved screen state.
  The page hands over no line of a file that git ignores with a comment on it
  (`ui/src/keptDrafts.ts`), and in a browser it keeps nothing.
- **What another app shared with the phone app** (`share/` there) may be as private, and is kept the
  same way: encrypted alone, by a key of its own for each share, which the Android Keystore
  encrypts. No text, address, file name or size of it is in a log, an exception's text, a `toString`
  or a saved screen state, and no word by which the page gets an image. The app draws images anew,
  so that what their files say of where and when they were taken never reaches a host.
- **A line of a file git ignores is never quoted to an agent**: such a file may hold secrets, as a
  `.env` does. A comment on one goes with the file and the line's number, without its text
  (`unquoted` in `ui/src/review.ts`). The core says which files these are as it hands over their
  lines: `TaskFile::ignored` for a file in the Files tab (`files.rs`), and `FileDiff::ignored` for
  a diff (`changes.rs`), which can hold lines of a file that git ignores only since. What git cannot
  say counts as ignored. Anything new that shows a file's lines to comment on says it too.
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
  agent and pasted images only if asked. A paired device is the user's eyes (`pairing.rs`):
  `swarmed-serve` logs nothing of what passes through it, whether to a browser or to a phone app.
- **What a device pressed is remembered by a hash** (`presses.rs` in `swarmed-serve`): never its
  arguments, which may hold anything the user wrote. Its answer is kept for minutes, in memory
  alone, and nothing of either is logged.
- **How a phone app is connected is kept without an address** (`phone_app.rs` in the core): directly
  or through a relay, and no more.
- **A push to a phone app holds names, a kind and a time, and nothing that was said**
  (`phone_push/waiting.rs`), since it can show on a locked phone. The one exception is the title of
  a session that has none of its own: the beginning of the user's first message. A title or a task's
  name may be an agent's choice, so each is cut to one short line, and is text and nothing else. No
  later field may bring words of a conversation, a tool's name or what a tool was given. Two tests
  put marked words in all of those places and look for them in every push: `phone_push/said.rs` in
  the core's, and `push_told.rs` in `swarmed-serve`'s.
- **The yes to a phone app is the user's** (`phone_pairing.rs` in the core and in the command,
  `phone_settings.rs` for the window): no tool of an agent's gives it, `configure` does not propose
  it, no paired device can give it, and the command that asks for it is refused in an agent's shell.
- **A supervision in which an agent asks nothing is chosen on the Mac alone** (`from_device.rs` in
  the core): no paired device puts a session in one, whatever `remote_shell` says. A command that
  could, and is served to devices, gets its own in `FromDevice`, which `swarmed-serve` calls in its
  place. It decides on the typed value, never on the JSON. A test fails for a served command that
  takes a supervision and is not held to this, and for one that calls a method of the core listed as
  putting a session in one that nobody names (`that_carry_one` in the tests' `bypass.rs`): a new
  such method goes on that list. The rule is about what a device chooses, and no guard against what
  an agent's commands do: `swarmed` in an agent's shell counts as the Mac. Which agents ask nothing
  in Auto is in `agent_setup.rs` (`in_auto` of their `Capabilities`), with what that is known from:
  one not known to ask counts as one that does not. The UI shows and sends what a mode comes to in a
  paired window (`supervisionTaken` in `ui/src/unasked.ts`), wherever it starts or switches a
  session.
- **The user's terminal is the user's** (`terminal.rs`): its output is never stored, an agent
  cannot type into it, and an action's command is typed there, where the user sees it, unless
  the user set it to run in the background (`action_runs.rs`). No terminal gives a program the
  clipboard's contents: OSC 52 only writes (`TerminalBox.tsx`).
- **A path from a front end** is refused unless it stays inside the worktree, by its wording
  (`stays_inside`) and once links are followed (`files::inside`). A diff is held to the wording
  alone, since it follows no link: it shows one by where it points.
- **Attaching a file is naming its path** (`attach.rs`): nothing is uploaded or copied. A pasted
  image is the one part kept, as a file in the session's `attachments/` (`pasted.rs`), then
  attached by path: no agent is sent image content, and `UserMessage` stays text.
- **A photo added on the phone screens leaves the phone as pixels alone** (`phone/pixels.ts`): it is
  drawn anew, as its file says where and when it was taken and by what. One that cannot be drawn is
  refused, never sent as it was picked. It is then kept as a pasted image is.

## Untrusted content

- **Agent HTML never runs as the app.** A view (an `html-view` block, `show_html`, or a changed
  HTML file's preview in Changes, `versions.rs`) is shown only in a sandboxed frame from
  `swarmed-view://`, for a paired browser from `swarmed-serve`'s views port (its `views.rs`), or for
  a phone app through a door of its own (`phone/requests/view.rs` there), under its own policy
  (`views.rs`, `view_response` in the app crate). Opened in the user's browser it is in such a frame
  too, inside a page of Swarmed's own (`views/opened.rs`), never a page by itself. Tauri checks no
  capability for that scheme: never show agent HTML in the app's own origin, never loosen the
  app's policy for it, never hand a frame the invoke key or the token. On the phone screens only the
  user's press has one fill the screen, under a head of the app's own that is never hidden. How
  views are shown is in [HTML views](../architecture.md#html-views).
- **Every door that gives such a document out sends both headers of its `DocumentPolicy`**
  (`views/policy.rs`): its text as `Content-Security-Policy`, to a page elsewhere with `sandbox
  allow-scripts` and the `frame-ancestors` of the one page that may frame it, and its
  `connections()` as `Connection-Allowlist`. Every other answer there gets `()`. Never send the
  second empty, which counts as none, and never write one by hand. The phone's door
  (`phone/requests/view.rs`) does the same, and what it refuses comes with `()` as well: the phone
  app hands a frame what it got there.
- **Not every browser heeds the second, so no page elsewhere shows a view or an app before it knows
  its rule** (`views/rule.rs`, `viewRule.ts`). The core decides it, from what the check said that
  came by the same door; a new door gives out the check as it does a view. Never go by a browser's
  name, never decide it in the page, and take the check's word from its own frame alone. Where a
  press is needed, nothing of the document is loaded before it.
- **The app's own window goes by what its page sees of itself.** Two features of WebKit's are turned
  off in every web view the app makes (`webkit.rs`, `crates/webkit`), and the core has views show by
  themselves only where the page says that both are off. The server never calls the window's side of
  it (`view_rule_in_window`), so that no page elsewhere is taken for the window. Nor may the window
  go to a document that the app does not serve (`navigation.rs`).
- **Somebody else's HTML is in the page of the phone app too, and Android asks the app, not the page,
  for what a frame wants.** WebView does not say which frame it is that asks for files. So the page
  announces each field for photos (`choosing` in `bridge.ts`), and the app gives it a word for that
  field, which no frame can read. An announcement alone would not do: a frame could ask in the moment
  after it. The app serves only the field with the word, and only once. The word goes into no log and
  no error. Whatever else a frame could have Android ask for goes the same way, or is refused.
- **What another app shares with the phone app is anyone's,** since any app can start that by
  itself. It fills a message box that the user then sends, as a `swarmed://` link does, and goes by
  the same rule for text. An image of it is decoded only after the user chose where it goes. The
  rules are in [The phone app](phone.md#what-other-apps-share).
- **What a view or an app asks the user stands in one bar** (`AskedBar.tsx`), which stays as it is
  until it is answered and takes no press in its first moment, nor just after it was moved. While it
  is in sight, a conversation that follows what is written pauses for it (`useScrollSpot.ts`). An
  address is read by `askedAddress.ts` alone, shown with its host by itself, and opened as it is
  shown, never as it was sent. The page round a view opened in the browser does the same by itself
  (`views/opened.html`): one table of cases holds the two together (`askedAddressCases.ts`).
- **An MCP app is a third party's HTML** (`apps.rs`, `mcpApps.ts`): every rule of a view and
  more. What it may do is decided in `mcpApps.ts`; anything else is refused.
- **What others wrote on GitHub is anyone's.** An issue is drawn only with `UntrustedMarkdown`,
  in the window, never in a view or a frame. Nothing may make the window fetch an address: it
  loads images only from `data:` addresses (`session_image`, `Markdown.tsx`, `issueHtml.ts`). A
  review or comment is told by who, never what; with `fix_pull_requests` on, its text goes to the
  agent alone, inside `<github_data>` tags (`pull_fixes.rs`). With `push_pull_request_fixes` on
  too, that agent is asked to push what it makes of it, so neither is ever within an agent's reach.
- **What a phone calls itself is a stranger's text** (`phone_pairing.rs` in the core): whoever has
  the code chooses it, before anybody said yes. The core makes it one short line of what can be
  seen. A front end shows it as a name somebody gave, never as what to go by: that is the number.
- **A custom layout or `terminal.json` holds values, never structure** (`layouts.rs`,
  `termconfig.rs`): agents save a layout at once only because it can hide or move nothing.
- **The user's stylesheet can hide anything** (`stylesheet.rs`): nothing of an agent's reaches
  it through Swarmed, and the window applies only what the user saved or accepted, never the
  file as it is on disk.
