# The core, its front ends and what is stored

[← Back to README](../../README.md)

How it is built is in [Architecture](../architecture.md). These are the rules a change keeps to.

## Where things go

- **Core first.** Everything lands in `swarmed-core`, as typed operations that know nothing of
  their front ends, and is driven from the CLI before any UI touches it.
- **What differs by kind goes behind a strategy**
  ([why](../decisions/0007-strategies-for-what-differs.md)). An agent, an issue tracker, a device
  platform and a cloud provider are kinds. Shared code asks what one can do or how it does it, never
  which one it is, and one place for each set turns the stored name into its strategy. For agents,
  [Speaking to agents](agents-and-sessions.md#speaking-to-agents) says where each thing goes. Devices
  ([#1022](https://github.com/ryckakas/swarmed/issues/1022)), trackers
  ([#1023](https://github.com/ryckakas/swarmed/issues/1023)) and cloud providers
  ([#1024](https://github.com/ryckakas/swarmed/issues/1024)) still have a `match` on their enum
  wherever they differ. Add no arm and no comparison to those: put the part that needs it behind a
  strategy first.
- **A value from a set is an enum, never a bare string**
  ([why](../decisions/0016-closed-sets-are-types.md)). Text from outside becomes one where it is
  read, in a function of the type's own that is given the `&str` and gives `Self`; free text, names
  and ids stay strings. The core's test `bare_words.rs` fails for a comparison with a word such as
  `"changes_requested"` in any crate. A file that only reads what others wrote goes on its first
  list, with the reason. Its second has the places still to be given a type, and only gets shorter:
  add no word to those, give the value its type first.
- **The app crate holds no logic.** A command in `crates/app/src/commands.rs` calls one core
  function; anything new is added to the core and tested there first. A command that reads much
  or waits runs off the main thread (`#[tauri::command(async)]`); one whose order matters stays
  on it. A command that is not `async` runs on a thread with no Tokio runtime: nothing it reaches
  may spawn with Tokio, which aborts the app; use `std::process` (`stacks.rs`, `mcp.rs`).
- **`crates/app/src/tests.rs` calls every command** as the UI does: a new or changed one gets a
  call there, with the argument names `ui/src/api/tauri.ts` sends.
- **Every command `tauri.ts` invokes is classified in `swarmed-serve`** when it is added: served
  to paired browsers and phone apps alike, served to browsers alone and only while `remote_shell` is
  on, or not, with the reason. A served command is held to the app's command of its name, so change
  both together.
  [Remote access](../architecture.md#remote-access) says how, and which tests hold it.
- **Updating is the one thing the app crate decides** (`crates/app/src/update.rs`). The updater
  plugin's own commands are in no capability.
- **Little leaves this machine by a client of Swarmed's own.** The core has one HTTP client that
  does, the trackers' MCP client (`trackers.rs`), which downloads nothing; the app has the updater;
  and `swarmed-serve` has two for the phone app: the client that sends pushes, below, and the iroh
  endpoint (`phone/`), which also listens on every interface. The endpoint opens only where
  `Core::phone_endpoint_wanted` says so, which is while a phone is paired or being paired and the
  user has it on, and in one function, which turns off what iroh does by default: `clippy.toml`
  refuses opening one anywhere else. Tests hold each part off
  (`phone_quiet.rs`) but port mapping, which the ban on its crate in `deny.toml` keeps out of the
  build. Nor is [a log call of iroh's](lints-and-ci.md#dependencies) in any build.
  [What runs where](../architecture.md#what-runs-where) lists them, and the clients that stay on
  `127.0.0.1`.
- **Pushes to phones go to one host, by a client that one function makes** (`push/client.rs` in
  `swarmed-serve`): over `https` alone, with no redirect followed and no proxy used. Make none with
  `reqwest` anywhere else: `clippy.toml` refuses [the usual ways](lints-and-ci.md#dependencies). A
  phone names the address, so the core alone judges it (`phone_push/address.rs`), as the phone
  registers and again before each push. What the
  client says of a failure is passed on without its text, which has the address in it. No setting,
  variable or parameter of a released Swarmed changes the host: the stand-in for Google's push
  service is in the tests alone.
- **TLS is the system's, for all but iroh.** The updater, the trackers and the pushes use the
  certificates macOS trusts; iroh brings rustls and Mozilla's. Both are in one `reqwest`. The client
  for pushes names the system's, and a new client does the same. The updater and the trackers take
  what `reqwest` prefers, which is the system's unless its `http3` is on, so `deny.toml` refuses
  that feature.

## Projects, tasks and the disk

- **Nothing is written into a user's repository.** Config and state live in the data directory
  (`Paths`), worktrees under `~/swarmed/<project>/<task>`. The one exception: an empty first
  commit for a repository with none (`git::ensure_first_commit`). Checkpoints write nothing there
  either (`checkpoints/trees.rs`; a test holds `.git` to the byte).
- **Chats have no repository** (`chats.rs`), and a group has none of its own (`groups.rs`).
  Make any git call on a project's path through `Project::repo()`, never `repo_path`; what only
  a repository has is refused with `Error::NoRepository`.
- **What a task keeps on disk** goes with its removal, counts in `usage.rs`, and is listed by
  `cleanup.rs` once its task is gone, as browser profiles and checkpoints are.

## Data and compatibility

- **Session events are stored one row each, their contents as JSON** (`AgentEvent`): variants and
  fields are only added, never renamed ([why](../decisions/0004-events-as-rows-in-sqlite.md)). Front
  ends act on a session by its id and hear every session's events on one stream, `Core::subscribe`.
  Events are stored before they are published, except those only shown (`TextDelta` and the like);
  one published on session id 0 is never stored. So a front end's list is longer than the core's:
  point into a conversation by message number (`session_fork`), never by event index.
- **The store is SQLite** (`store.rs`): schema changes are appended to `MIGRATIONS`, never
  edited. Every table's integer id is `INTEGER PRIMARY KEY AUTOINCREMENT`, so no id is given
  twice; a test holds every table to it.
- **What a version cannot read costs only itself** (`lenient.rs`). Swarmeds of different versions
  share one data directory: configuration is read with `serde_ignored`, never
  `deny_unknown_fields`, so an unknown key or a bad value costs only its key or entry and is named
  in `Core::config_problems`. Saving the settings writes unknown keys back. A new configuration
  file is read the same way. A value an older Swarmed must not trip on goes in a database column,
  not a config file (`environments.rs`: the default environment).
- **A file of the user's is changed with `whole_file::write`, never with `std::fs::write`,** which
  empties it first: whoever reads just then takes everything for its default. Three are still
  changed in place: environments and notes, of which a new file is the user's alone to read, and a
  skill's text.

## Several Swarmeds on one data directory

What each does beside the others is in
[Several Swarmeds on one data directory](../architecture.md#several-swarmeds-on-one-data-directory).
A change keeps to this:

- **What is done once for all is the house's** (`presence.rs`): settling busy sessions, stopping
  every stack and browser on quitting, notices of what others run, pushes to phones, and the
  followers. Any other Swarmed, and the command line, stops only what it started.
- **Each process publishes only on its own stream** (`elsewhere.rs`). A window learns of another's
  work only from what that one stored (events, the tree's rows, run records, configuration files),
  through `Core::notice_others`.
- **One process per session's agent** (`run/sessions/<id>.lock`, `claim_run`): starting,
  stopping, closing, deleting or answering a session, and removing its task or repository even by
  force, is refused with `Error::RunsElsewhere` while another process runs it
  (`none_run_elsewhere`, `or_elsewhere`).
- **An agent's program is replaced only under its lock** (`run/agents/<id>.lock`, `claim_agent`),
  and what runs on the agent is asked once that is held, as `claim_run` asks for it once it holds the
  session's: whichever comes second sees the other. Homebrew holds the same open file while it
  replaces the program (`AgentHeld::lent`), so the lock ends with Homebrew and not with this process:
  until it has ended, that file is only ever closed, since unlocking it here unlocks it there.
- **A start is refused with `Error::AgentUpdating` meanwhile,** and only a person is told so. What
  Swarmed or an agent sends goes through `session_start_unless_updating` or `resume_queue_or_wait`,
  waits in the session's queue, and goes once the program is in place (`send_what_waited`).
- **Lock order:** the store is never held while the lock on the running sessions is taken
  (`Core::settings_told`); the lock on `Queues::kept` is taken before the store's, never after.
  `Live::deciding` is taken before the store's and the one on the open requests, and those two are
  never held together. Around handing an agent something the order is `Queues::pressing`, the
  session's lock on its handovers (`Live::handover`), `Live::taking_back`, the running sessions, the
  store; `Live::deciding` comes before the lock on the handovers, and no two sessions' are ever held
  at once.
- **Whatever hands a session's agent something, or gives the session another agent or none,** does
  it under that session's lock on its handovers (`sessions/handover.rs`), and nothing slow under it:
  no git, `ps`, keychain or settings. An agent's end is dealt with under it too, on a thread of the
  runtime, and never waits for `Queues::pressing`, which is held while a message's worktree is kept.
