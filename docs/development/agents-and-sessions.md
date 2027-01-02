# Agents, their sessions and their tools

[← Back to README](../../README.md)

How a session runs is in [Architecture](../architecture.md#sessions). These are the rules a change
to agents, sessions, roles or Swarmed's own tools keeps to.

## Speaking to agents

- **Claude Code is one agent of several.** Agents sit behind `AgentBackend` (`agent/`). Never
  assume for ACP agents what only Claude Code has (allow rules, appended instructions, its
  config). `agent/claude.rs` alone knows Claude Code's JSON shapes, and tolerates unknown
  messages.
- **Ask what an agent can do or how it does it, never which agent it is**
  ([why](../decisions/0007-strategies-for-what-differs.md)). What is specific to one goes:
  - what it can do, as a yes, a no or a value: a field of `Capabilities` (`agents.rs`), set in its
    entry in `agent_setup.rs`. An agent the user set up by hand has the default, none of it;
  - how a session on it runs, and what it is asked or sent there: a method of `AgentBackend`
    (`agent/mod.rs`);
  - what Swarmed reads of its own files: a method of `OwnConfig` (`own_config.rs`);
  - where the models offered for it come from: a `ModelSource` (`model_sources.rs`), named in its
    entry in `KNOWN` (`agent_setup.rs`);
  - a table that needs no running agent (usage, commands): a static registry by id, as `READERS`
    (`account_usage/readers.rs`), `TABLES` (`commands.rs`) and `own_configs()` (`own_config.rs`)
    are. `KNOWN` (`agent_setup.rs`) is one more, for how an agent is installed, signed in to and
    brought up to date, and for the files of a repository that it sets up MCP servers from, which
    are looked at before each start (`repo_servers.rs`).

  With a `Core` at hand, ask `agents_now().capabilities(id)`; without one,
  `agent_setup::capabilities(id)`, which says the same. The agent taken where none is named is
  `DEFAULT_AGENT`, not `CLAUDE`. The core's test `asks_by_id.rs` fails for a comparison with
  Claude Code's id that is not on its list, in the core or the command, and for one that is gone
  and still listed. The list only gets shorter.
- **What Swarmed reads of an agent's own files** is one `OwnConfig` per agent
  (`own_config.rs`), such as whether the user turned its own updates off (`holds_updates`); how it
  speaks is detected from what it says (`agent/acp.rs`), never looked up by id. Whoever asks says
  what for (`Where`): the repository, the worktree, and the files of the account. Claude Code's are
  read from the session's account's directory (`ClaudeDirs`, `accounts.rs`); only what no session
  asks for reads the main account's.
- **What an agent has is not what it may be handed.** A repository's file can hold a server the
  user never approved. It counts as had (`mcp_names`), so that no other takes its name; it is never
  given to another agent (`mcp_servers`) nor back to its own (`mcp_handed_back`), where it would
  start without being asked about. A new use of an agent's servers asks the method that is for it.
- **A plan and a question are named by a backend, never by an agent's words for a call.** The core
  and the front ends act on two names (`ACTED_ON` in `agent/mod.rs`). The ACP backend gives one only
  to what it makes into one itself (`on_plan`); of the title, the name and the kind that an agent
  sends, it takes the first that is not on the list (`tool_name`). A new name that is acted on goes
  on the list, which the tests go through. A plan that is asked about has a row in the conversation
  with its whole text, above the request: the window's prompt does not print it, and the command
  line prints it with its question.
- **Guidance has one way in** (`Core::guidance`, `SessionSpec::append_system_prompt`): Claude
  Code takes it as its system prompt, an ACP agent with its first message after each start.
- **A short text outside every session is asked for through `Core::asks` alone** (`asking.rs`): a
  title, a commit message, a pull request's text, a guide, a side question. How an agent is asked
  is its backend's to say (`AgentBackend::text_way`), never an id's. The user's API keys go to a
  conversation alone, and the account to an agent's own call alone.
- **A `UserMessage` is what the user typed** (`send_text` in `sessions/handover.rs`). What Swarmed
  adds for the agent (an earlier conversation after a fork or rewind, terminal output, a moved
  worktree, a skill's text, a change of role or parent) goes to the agent only.
- **A command that Claude Code carries out itself goes alone,** such as `/config verbose=true` or
  `/compact`: it reads all that follows as part of the command. What would have been added waits
  for the next message to the model. Each command in the agent's table says which it is (Claude
  Code's is in `agent/claude/commands.rs`), and `Turn::of` (`sessions/handover.rs`) is what every
  way to an agent asks.
- **Whatever Swarmed starts** (hooks, stacks, the status command, agents) gets the `PATH` of the
  user's shell (`shellenv.rs`).
- **Sub-agents are only events** (`AgentEvent::Sub`, read in `subagents.ts`): no table or row
  holds one. ACP agents' are shown the same way (`agent/acp/children.rs`).
- **A rewind deletes nothing** (`rewind.rs`): whatever hands a conversation on (forks, carried
  text, the cloud, `said_in`) reads `rewind::counted`; costs, search and the event list read
  everything.

## Tools and what they may do

- **Few tools, general ones** (`toolserver.rs`): every tool's description is sent to every agent
  in every session. Widen a tool there is before adding one. There is no browser tool of
  Swarmed's: agents drive a task's Chrome with their own Playwright or Chrome DevTools MCP,
  pointed at it (`browser/agents.rs`); `show_browser` only opens the pane.
- **Claude Code has Swarmed's tool server as `swarmed`, any other agent under a name of the
  installation's own** (`Capabilities::plain_server_name`, `server_name.rs`). A text for agents
  that names the server has `{server}` there, filled in with the name that the session's agent was
  given, and a call counts as one of Swarmed's only by that name (`peers/own_calls.rs`,
  `roles::uses_unasked`), never by `swarmed` for every agent. An agent with a name of the
  installation's own is handed no shared server that is called `swarmed` or by that name
  (`mcp_servers_for` in `sessions.rs`).
- **Configuration through `configure` alone, in three kinds** (`configure.rs`): done at once,
  proposed to the user, not reachable. A new setting goes into one on purpose; when unsure,
  propose. Out of reach: what widens what an agent may do or spend, what lets other devices in
  (`remote_access`, `remote_port`, `remote_shell`, `remote_phone`, pairing), says where they find
  the Mac (`remote_relays`), tells them through Google's push service what waits (`remote_push`,
  `remote_push_always`) or keeps the Mac awake for them (`remote_keep_awake`), not even as a
  proposal, what keeps it awake while Swarmed runs or works (`keep_awake`,
  `keep_awake_while_working`), what acts by itself (sending messages, stopping agents:
  `continue_after_limit`, the put-away rules), and what holds secrets.
  The exceptions: a schedule or a watch sends by itself, and a repository's secret holds a value,
  but each is only proposed and made on the user's yes; a secret's value is typed into the card
  by the user and never passes through the agent's words (`secrets.rs`). An environment's
  variable values are never told to an agent, only their names. The key in `phone-push.key` and a
  phone's push address are never told to one either: see
  [Secrets](secrets-and-untrusted-content.md#secrets). `ENVIRONMENT_GUIDE` stays true
  as hooks and their variables change.
- **Only `show_html` is on Claude Code's allow list** (`spec_for` in `sessions.rs`). Session
  tools, `start_task` and `show_browser` are asked about; a session with a role uses its session
  tools unasked, but for a start in plan mode, a reopen too (`roles::uses_unasked`). A request
  counts as one for a session tool only where the agent's backend says so for sure (`mcp_call`),
  never by its `tool_name`, which can be a title.

## Sessions that work together

- **Who may reach, start, close and reopen whom is checked in one place:** `Reach` and
  `in_reach` in `peers.rs` (what `@` lists is what `read_session` can read; from a chat every
  open session, and a repository's sessions may write to a chat but never list or read one),
  `may_start` and `room_for_another` (`Settings::max_workers`), `peer_close`, `peer_reopen`, and
  `parents.rs`. A new way to start or reach a session goes through them. A plain message never
  starts a closed one: only an explicit reopen (`send_message` with `reopen`), by the session it
  works for and whose agent started it, does.
- **Roles are told and documented alike** (`roles.rs`): `docs/coding-agents.md` and the
  dictionary's `ROLES_FOR` (`wording.ts`) hold the same roles and table, and tests keep them
  together: change all three. Only the user sets a role.
- **Who answers a request is decided in one place** (`Core::decides_for` in `deciding.rs`), and
  whom a session waits on is `Session::waits_on`. What counts, lists or notifies of a session that
  needs the user goes by it (`standing` in `deciding.ts` for the window), never by the status
  alone; whether a turn is under way goes by the status. A decision in the user's place counts
  only when the architect's own agent is seen making the call with all that the decision says,
  and outside Auto and Bypass only once the user allowed that call (`peers/own_calls.rs`). What
  changes who decides publishes `TreeChanged` or `ConfigChanged`, by which open requests go to
  whoever decides them now. A new kind of request stays the user's unless it is a permission
  request.
- **Agents keep to the task's branch.** Every agent is told it already works in an isolated
  worktree, to make no other branch, worktree or clone, and to start a task for work that needs
  one (`publish::worktree_instructions`). `docs/coding-agents.md` has to agree.
