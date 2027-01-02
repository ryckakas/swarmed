# Coding agents

[← Back to README](../README.md)

Sessions run on Claude Code unless you pick another agent. Swarmed never signs in to an agent and
never reads the login it keeps: sign in with the agent's own command first, and Swarmed runs it
on that login.

## The agents Swarmed knows

| Agent | Runs | Installed from Settings → Agents with | Signing in |
| --- | --- | --- | --- |
| Claude Code | `claude` | `curl -fsSL https://claude.ai/install.sh \| bash` | run `claude` once and follow `/login` |
| Codex | `codex-acp` | `brew install codex-acp` | `codex login`, or `codex-acp login` |
| OpenCode | `opencode acp` | `brew install anomalyco/tap/opencode-v2` | none: it uses the API keys stored in Settings |
| Antigravity | `agy acp` | `curl -fsSL https://antigravity.google/cli/install.sh \| bash` | run `agy` once and sign in with Google |
| Grok Build | `grok --no-auto-update agent --no-leader stdio` | `curl -fsSL https://x.ai/cli/install.sh \| bash` | run `grok login` once; an xAI API key is not enough |
| Cursor | `cursor-agent acp` | `curl https://cursor.com/install -fsS \| bash` | run `cursor-agent login` once, or store a Cursor API key in Settings → API keys |

Settings shows the command before running it. Installing Codex, OpenCode, Antigravity, Grok
Build or Cursor also writes it into `agents.toml` with its full path and the models to offer:
Codex's, Antigravity's, Grok Build's and Cursor's are asked of the agent, and OpenCode starts
with a few, with OpenRouter's public list to pick more from in Settings. `swarmed agent` does
the same from a terminal (`swarmed agent install grok`, say).

An OpenCode session left on "Default model" runs on the first model listed for it, which the
model menu names and Settings → Agents marks as the default: click another model there to make
it the default, or run `swarmed agent default opencode MODEL`. Left to itself OpenCode would run
on the newest model it knows of, which changes whenever one comes out. A `model` set in your own
`opencode.json` is the exception: it stays OpenCode's default, and Swarmed picks none. Swarmed reads that file when it starts and
whenever the agents in Settings change.

Grok Build's installer puts `grok` in `~/.grok/bin` and links it into `~/.local/bin`. Its
`agents.toml` entry gets the arguments above, so that it does not update itself when Swarmed
starts it and keeps one process per session even with its leader mode on, and
`GROK_AUTO_PERMISSION_MODE = "false"` in its `env`, which also has Swarmed tell Grok to ask in
Ask and Plan (see [Supervision](#supervision)). An entry you wrote by hand gets that variable once
Grok is installed or refreshed from Settings → Agents or `swarmed agent`, and a value you set
there yourself is kept: set to `true`, Swarmed tells it nothing, Grok's own reviewer decides, and
Swarmed's Ask no longer holds it back. Grok runs only on the sign-in
`grok login` makes: its ACP runs on that sign-in alone, and Swarmed holds no credential to give
it, so an xAI API key is not enough. A session started before you signed in says so. Grok also
runs Claude Code's hooks and reads `CLAUDE.md` and its rules by itself, as part of its Claude
Code compatibility; Swarmed leaves that as it is. In a folder Grok trusts (a task's worktree is
one once its repository is), 1.0.92 also runs the repository's own hooks as a session opens,
without asking, and in a folder it does not trust it runs none of them.

Cursor's installer puts `cursor-agent` in `~/.local/bin`, with an `agent` beside it that is the
same program. Swarmed always runs `cursor-agent`, never `agent`: Grok Build installs an `agent`
of its own, in `~/.grok/bin`, and whichever comes first on your `PATH` answers to that name. Sign
in the same way, with `cursor-agent login` in a terminal, or store a Cursor API key in Settings →
API keys, which reaches Cursor as `CURSOR_API_KEY`; Swarmed never signs in for it. Cursor reads
`AGENTS.md`, `CLAUDE.md` and its `.cursor/rules` by itself; what Swarmed tells every agent goes
with the first message after each start, as for every ACP agent. What your Cursor plan or
account refuses ("Upgrade your plan to continue", say), and a model's provider refusing a
request, comes as an ordinary reply in the conversation, not as an error.

Cursor's models are asked of it, and listed by their plain names: the first is Auto, whose name
depends on your account (`auto-smart` on a team account, say). Cursor keeps one model choice
for all its windows and sessions: every choice, in Swarmed or in a terminal, is saved in Cursor's
own configuration, and a Cursor started afterwards runs on the last one. So a Cursor session in
Swarmed always sets its model when it starts: when you chose none, the default model Settings →
Agents marks, which is Auto, the first Cursor lists, until you click another model there (or run
`swarmed agent default cursor MODEL`). Reading Cursor's models again keeps the default you chose
for as long as Cursor still offers it. And
choosing a model for a Cursor session also changes the one `cursor-agent` starts on in your
terminal. Sessions already running keep their own. Cursor offers effort for each model under
names of its own (none, low, medium, high, xhigh or extra-high, max, not all of them for every
model), and a fast option on some models; Swarmed sets the nearest effort the model offers, and
fast where it has it, once the model is set. Cursor keeps the effort and fast mode last set for
each model the same way, for all its sessions, so choosing either for a Cursor session also
changes Cursor's own default for that model in your terminal. A session that leaves effort to
the agent runs on the one Cursor last had for the model, which the status line names, and
Swarmed turns fast mode off in a session that does not ask for it, so that a fast choice made
elsewhere never carries over at its higher price. Its `context` option, the size of the context
window, is left as the model has it. Each time a Cursor session starts again, Cursor reloads its
conversation and goes on with it.

**Servers that a repository sets up.** Most agents start the MCP servers that a repository's
files name as a session opens, without asking: Codex those in `.codex/config.toml`, OpenCode in
`opencode.json` and `.opencode/`, Antigravity in `.agents/mcp_config.json`, Claude Code in
`.mcp.json`, also in a folder you have not decided about, and Grok Build in `.mcp.json` and
`.grok/config.toml` in a folder it trusts. Such a server is a program that runs as you: mind that
before you run an agent on a branch someone else wrote. Cursor was not tried.

An agent other than Claude Code is offered for a session only while its program can be found: on
your shell's `PATH`, or in `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin`,
`~/.opencode/bin` or `~/.grok/bin`.

### Kept up to date

Once a day Swarmed updates the agents that are installed and set up, and reads again which models
they offer, so that a new model is there to choose without you doing anything. Settings → Agents →
Updates says how each agent stands: from which version to which it was updated and when, what
waits, what failed and why, and what is left alone. Turn **Automatic agent updates** off there
(`agent_updates`, or `swarmed agent updates off`) and Swarmed updates nothing by itself. It then
reads no models by itself either, except once for an account of Claude Code's that has none yet; the
buttons in Settings and `swarmed agent models` still read them.

How an agent is updated goes by how it was installed, and an agent whose own updates you turned off
is left at the version it has:

| Agent | Updated with | Left alone with |
| --- | --- | --- |
| Claude Code | `claude update`; Homebrew, for its casks `claude-code` and `claude-code@latest` | `DISABLE_AUTOUPDATER` or `DISABLE_UPDATES`, as a variable or under `env` in `~/.claude/settings.json` |
| Codex | Homebrew | `brew pin codex-acp` |
| OpenCode | Homebrew | in its `opencode.json`, `update` at `"disable"` or `"notify"`, or in older versions `autoupdate` at `false` or `"notify"`; the variable `OPENCODE_DISABLE_AUTOUPDATE`; `brew pin opencode-v2` |
| Antigravity | `agy update` | the variable `AGY_CLI_DISABLE_AUTO_UPDATE` |
| Grok Build | `grok update` | `auto_update = false` under `[cli]` in `~/.grok/config.toml`; the variable `GROK_DISABLE_AUTOUPDATER` |
| Cursor | `cursor-agent update` | |

- **A variable counts where your shell sets it,** such as in `.zshrc`, or where Swarmed itself has
  it. The app opened from the Finder or the Dock has none of your shell's, so it asks your shell for
  these, and for no others, together with [its `PATH`](configuration.md#your-shells-path), as it
  starts. No agent is updated until the shell has answered; if it never does, only what Swarmed
  itself has counts. Start Swarmed again after you change one.
- **Left alone too** is an agent that runs on a command of your own in `agents.toml`, and one
  installed in another way, such as with npm: Swarmed does not know how to update those. Their
  models are read all the same. OpenCode's never are: you pick them.
- **Homebrew's wait for your sessions.** An upgrade takes away the files of the version before,
  which a running agent still loads from. So it goes in only while no session runs on that agent, in
  any Swarmed on the same data; until then Settings says which version is out. A session you start
  in the moments it takes to put the new version in place is refused, and says to try again in a
  moment. The others are updated while sessions run, as they do it by themselves too, and a session
  gets the new version at its next start. An agent of your own in `agents.toml` whose command is the
  same program counts as that agent, and waits and is waited for as it is. A Codex or OpenCode you
  run in a terminal of your own is not seen and not waited for, nor is one that a script of your own
  starts, such as one that is the command of an agent in `agents.toml`.
- **What is sent in those moments waits.** Where nobody is there to try again, the message waits in
  the session's queue and goes by itself once the new version is in place, as one does that you put
  in the queue: a session that goes on after a usage limit, a schedule, a watch, news of a pull
  request, a new task's first prompt, and what another session's agent starts or writes to. It
  goes too when the update failed or was ended. A message that already waits, and that you ask to
  send now, is refused like a start, and then goes by itself as well.
- **When.** The app or `swarmed serve`, whichever
  [keeps house](architecture.md#several-swarmeds-on-one-data-directory), looks half a minute after it
  starts and then every minute, and does what is due. Whatever became overdue while the Mac slept
  or Swarmed was closed is done once.
- **Models are also read** right after an update, within a minute once an agent's program changed on
  disk, as after you updated it in a terminal (for Codex, the separate `codex` counts too), and once
  a session on Codex, Antigravity, Grok Build or Cursor lists a model that Swarmed does not offer
  yet, though not twice within 10 minutes. The default model you chose stays first for as long as it
  is offered, and what else you wrote in `agents.toml` stays as it is. When an agent cannot be
  asked, the models it offered before stay.
- **What fails is tried again** after an hour, then after four, then once a day, and Settings says
  what the program said of it. An update that takes longer than 10 minutes is ended; Homebrew, once
  it puts a new version in place, is asked to stop first and has 30 seconds to do so.
- **When you quit,** an update under way is ended, and done again after the next launch. Not so
  Homebrew putting a new version in place: cut off there, it could leave you without the agent.
  Swarmed waits for it, 20 seconds at most, and if it takes longer it finishes on its own. No session
  starts on that agent before it has, also once you open Swarmed again. Settings then says that
  Swarmed ended before the update was done, until the next look an hour later finds the new version.
- **Agents cannot turn it on or off:** `configure` does not reach it, and `swarmed agent updates on`
  and `off` are refused in an agent's shell.

`swarmed agent updates` prints whether it is on, then a line per agent: its id, how its program
stands and how reading its models went.

## Claude Code

Claude Code is built in. Swarmed runs your installed `claude` with your own login, settings and
plugins, or those of an [account](#accounts) you added, and speaks to it in its line-delimited
JSON. It gets none of the API keys stored in Swarmed, and no variable whose name starts with
`ANTHROPIC_` or `CLAUDE`, whether from a task's environment or a
[repository's secrets](#secrets-an-agent-asks-for). From the command line, `--auth api-key` runs
it on the `ANTHROPIC_API_KEY` of the shell you run `swarmed` from, and `--auth inherit` passes
that shell's environment on unchanged, for Bedrock or Vertex.

### Accounts

An account is another sign-in of Claude Code's, such as a work subscription beside your personal
one, chosen per repository and task. It is a name and a directory, never a credential: Claude
Code is started with `CLAUDE_CONFIG_DIR` set to the directory, and keeps everything of that
sign-in there, its login (on macOS a keychain entry of the directory's own), settings, plugins,
skills, MCP servers, conversations and memories. Your own sign-in, in `~/.claude`, needs no
account: it is called `main`, and everything runs on it unless an account is chosen. Only Claude
Code has accounts for now.

- **Adding one.** In Settings → Agents, under Claude Code, **Accounts**, or with `swarmed account
  add work --dir ~/.claude-work`. The directory starts empty: none of your settings, plugins,
  skills or MCP servers, and Swarmed writes nothing into it. Sign it in once in a terminal with
  the command Settings and `account add` show, `CLAUDE_CONFIG_DIR=~/.claude-work claude`, then
  type `/login` there; set up its plugins and servers the same way if you want them.
- **Choosing one.** A repository can have a default account. A task runs on the account chosen
  for it in the new-task window (shown once an account exists and the agent is Claude Code) or
  with `--account` on `swarmed task new`, else on its repository's default, and keeps it:
  changing the default later leaves tasks already made as they are. A Claude Code session runs
  on its task's account, or on the one `--account` on `swarmed session run` names, `main`
  included. A session on another agent runs on that agent's own sign-in.
- **A session keeps its account** once it has begun, through rewinds too: its conversation is
  kept in that account's directory, where only a session on that account can resume it. A fork
  on Claude Code keeps its source's account, except the new session a switch after a limit
  makes, and a conversation taken in from a terminal runs on `main`, where its transcript is.
  Sessions an agent starts, those a schedule or a watch starts, and tasks an agent starts take
  the default; a chat runs on `main`.
- **What Swarmed reads** of Claude Code's files for a session, its MCP servers, skills, plugins
  and its copy of the usage figures, comes from its account's directory, and a repository's
  memory folder is guessed in its default account's and kept only as a session on that account
  names it ([Memories](#memories)). What no session asks for (Settings → MCP
  servers and Skills, `swarmed mcp` and `swarmed skills`, the built-in repolore's page), the
  conversations offered to take in, and the servers other agents are given of Claude Code's are
  read from `~/.claude`, your own sign-in's.
- **Each has its own models**, those its sign-in offers, kept and read again apart from the
  others' ([Claude Code's models](#claude-codes-models)): a session's model menu, and the models
  an agent may start one on, are its account's.
- **What Swarmed asks Claude Code by itself**, the titles it names sessions and tasks with,
  commit messages, pull request text, guides, side questions and Claude Code cloud sessions
  (`delegate_to_cloud`, `swarmed cloud`), runs on the account of the session or task it is for:
  a new task's name on the account it is made on, a guide on the account of the task whose pull
  request it is, or `main` for one no task has, and a cloud session on the delegating session's
  account, else its task's, else the repository's default.
- **`--auth api-key` and `--auth inherit`** are left as you ask them, on an account's session
  too: the account's directory is not set, so such a run reads `~/.claude`, its servers, skills
  and plugins too, and does not find a conversation kept under the account. A session whose
  first start runs this way begins its conversation in `~/.claude`, so a later start on its
  account does not find that one either.
- **When a limit stops a session**, **Switch account after a limit** in Settings can carry its
  work on at once in a new session on another account, `main` among them
  ([When a limit stops a session](#when-a-limit-stops-a-session)). The session that was stopped
  keeps its account; the new one runs on the other.
- **Removing one** is refused while a task or a session that is not removed runs on it, and
  while a **Send later** schedule's new task is to run on it. Repositories whose default it was
  go back to `main`, and its directory is left as it is, while the models kept for it are
  forgotten. A session whose account is gone is refused, never run on `main`, where its
  conversation is not.
- **Agents cannot add, remove or choose one:** an account decides whose subscription pays, and
  `configure` and `start_task` take none. An older Swarmed on the same data directory runs an
  account's session on your own sign-in, where it finds no conversation to resume.

### Claude Code's models

A Claude Code session can run on every model its [account](#accounts) offers, `main` too, as
Claude Code's own `/model` lists them, with an `availableModels` in its settings followed: its
aliases, such as `fable`, which follow the newest version of their kind, and pinned versions,
such as `claude-fable-5-1` or `claude-opus-4-8`, which stay that version. Swarmed asks Claude
Code for the list by starting it briefly with no message, so no model is called and nothing is
spent, and keeps each account's apart. A list is read again by itself once a day and after an
update (see [Kept up to date](#kept-up-to-date)), and when a session starts on
an account with none kept yet, or finds Claude Code at a new version; in Settings → Agents,
under Claude Code, which says how many models each account offers, with **Read the models
again**; and with `swarmed agent models claude`, `--account NAME` for an account's, which prints
each model's value, name, whether it is pinned and the efforts it takes. Until a list is read,
or when asking fails, Claude Code offers `opus`, `sonnet`, `haiku` and `fable`.

A session started with `--auth api-key` or `--auth inherit` is offered its account's list all
the same (the main account's for a session on none, or the four aliases where none was read),
and has nothing read again as it starts, since it does not run on that sign-in. So if you run
Claude Code only that way, a list is read only once a day, from Settings or with
`swarmed agent models claude`, which all ask under the account's sign-in: for `main` your own, in
`~/.claude`.

A model menu lists the aliases first, under **Latest versions**, and folds the pinned versions
under **Pinned versions** until you open them. Each model is shown by Claude Code's name for it,
such as Fable 5.1, with its description under the pointer, and is stored and sent by its value,
what Claude Code's `--model` takes. The effort menu offers only the levels the chosen model
takes, and none for a model that takes none, such as Haiku 4.5. A model chosen earlier that its
account no longer offers stays chosen, and is shown by its value.

### Usage limits and extra usage

The card that opens over the context figure in the status line shows the following for a Claude
Code session:

- **Usage limits:** how much of each window (5-hour, weekly, and a model's own weekly limit) is
  used, and when it resets.
- **Extra usage:** what is spent beyond your plan this month, against your monthly cap.
- **Spent in this session:** what the session's own turns cost.

The usage limits and the extra usage are an account's, not a session's, so every Claude Code
session on one account shows the same: the newest figures any of them heard. A new session
shows them before its first turn, and they are kept when Swarmed is opened again. Your own
sign-in, `main`, and each [account](#accounts) have figures of their own: a session shows its
account's, the overview and the notice name the account when it is not `main`, and one
account's reports never change another's. The one exception is a session you run from the
command line with `--auth inherit` in a shell set up for another sign-in: Swarmed cannot tell,
and its figures show under every session of its account too.

Swarmed only learns these figures from what Claude Code says while it works. It never asks for
them on a timer or when the card opens. So each says how old it is ("As of 14:48"), and they can
be out of date:

- The 5-hour and weekly limits are as Claude Code reported them after the last turn of any
  Claude Code session on the account.
- A model's own weekly limit, such as Fable's, is named only when Claude Code is asked. After
  that, turns that use the model update it too: Claude Code reports it after such a turn
  without the model's name, and Swarmed shows it on the model's row. Until Claude Code has been
  asked once, that report shows as **Weekly model**. Turns that do not use the model leave it
  as it was. It is not extra usage, which is money against your monthly cap, however close
  the two percentages may be.
- A window whose reset time has passed is shown as reset, at 0%, until a report says how much
  of the new window is used. The warning on the coins goes at that time, with nothing asked.
- The extra usage is as it stood when Claude Code last started for a session, or last ran a
  turn on extra usage. Claude Code starts with a session's first message after Swarmed opens,
  or after the session was stopped. Once it answers that the account has none, the amount goes.
- After you sign an account in to another subscription, `main` included, the figures are the old
  one's until Claude Code next answers: press the coins, or send a message.
- Usage from other devices or claude.ai shows up after the next turn of any Claude Code session
  on the account.

For figures as they are now, press the coins at the top right of a Claude Code session. They
open an overview of the same figures, with a larger bar for each, and ask the session's Claude
Code for them as they open, starting it if it is not running; **Ask again** asks once more.
Claude Code keeps the figures it fetches from claude.ai for a minute and answers from them, in
every Claude Code on your machine, your terminal's included. So when it fetched them less than a
minute before you ask, the question waits until it would fetch them again, at most a minute,
and the overview counts down to it: what you get is fetched after you asked, such as right after
your usage was reset. While a question is under way the coins pulse, and the overview says it is
refreshing, with a bar that fills as the wait runs out and moves while Claude Code is asked. The
figures stay in full colour meanwhile: they are the latest any session heard, and the overview
says so. The answer lights them up for a moment, and the overview says when it came, to the
second, and whether the figures are new or the same as before.
Nothing is sent to the model, so it costs nothing, and nothing is added to the conversation.
Typing `/usage` in the session asks the same and shows the answer in the conversation. Either
way, what Claude Code answers is kept, and the card and coins of every Claude Code session on
the account show it. Claude Code's copy of a minute is the account's own, in its directory.
`swarmed limits` prints the same figures, with how old each is, and asks nothing: `main`'s, or
with `--account work` that account's.

Codex sessions have coins and usage windows too, including the remaining allowance and reset
time for each window the account returns. The Codex CLI must be installed and signed in with
`codex login` to a ChatGPT plan. Opening the overview or pressing **Ask again** starts a
short-lived `codex app-server` connection and reads the account's quota, without starting a
model turn or the session's ACP agent. Credentials stay with Codex. The last figures remain
visible if a refresh fails. Once a window resets, refresh to see its new allowance.
The overview explains any failure, such as a Codex CLI too old to give the figures, which
is to be updated. No timer fetches new figures, and opening a session or its context card
fetches none. Codex sessions share their figures, separately
from Claude Code's. `swarmed limits --agent codex` reads those last figures; add
`--refresh SESSION_ID` with a Codex session's id to request fresh ones. Agents with no usage
reader have no coins and show only their reported spend.

Once a window is 75% used, which is when Claude Code itself starts to warn, the coins carry a
small yellow triangle, red once a limit is used up, and their label names the window. The bars
are yellow and red likewise. Like the card, the triangle follows the figures last heard, so it
appears after the turn that passes 75%, in every Claude Code session on the account, and goes
when the window resets.

While a Claude Code session is on screen, a notice at the top of the window says how far the
usage of its account has come, with the window, how much of it is used and when it resets. It
is worked out from the same figures as the coins, the newest any session on the account heard,
so it is the same in every session on that account, and it shows one level, the highest any
window has reached:

1. 50% of a window used;
2. 75% used;
3. 90% used;
4. **billed**: a limit is reached and extra usage can pay for the work, which goes on;
5. **stopped**: a limit is reached and nothing can pay, so Claude Code's requests are refused.
   For one model's own weekly limit, such as Fable's, only requests to that model are.

Whether extra usage can pay is what Claude Code last said of it: after a turn, or when asked,
as extra usage turned on and its monthly cap not reached. It need not have paid for a turn yet.
Once a turn has said it cannot, out of usage credits for instance, asking does not undo that,
since what asking gives is your setting: the next turn's word does.
A limit counts as reached once a report after a turn says so. The figure Claude Code gives when
asked is a whole percent, so 100% there may be 99.5%: the notice then says the limit is all but
used up, and nothing is limited yet.

Claude Code reports one window at a time, after each turn and often several times in one, so
nothing is said per report: a report only raises or lowers the level. Dismiss the notice and it
stays away in every session, and after Swarmed starts again, until a window reaches a higher
level, a window that has reset since climbs back to one, or a window first reported after you
dismissed it, such as one model's weekly limit, reaches one. The dismissal is kept on this Mac.

The conversation says nothing of usage, except where a limit stopped a turn with nothing to pay
past it: that turn keeps one line, which says why the agent stopped. Conversations recorded
before show no other usage lines either.

### When a limit stops a session

The work stays where the limit stopped it until a message goes to the session. Swarmed can send
that message for you when the limit resets. The line of the latest turn a limit stopped offers
**Continue at 14:05**, with the time the limit resets, for a weekly limit too. Pressed, the
session goes on by itself at that time:

- **What is sent:** "Continue where you stopped.", as if you had typed it, first in the
  session's queue, so that what you queued meanwhile goes after it. The message says it was sent
  by itself. Where two limits stopped the turn, it waits for the later reset.
- **What cancels it:** writing to the session, Stop, closing or deleting it, removing its task,
  or pressing the clock that shows the time beside the session in the sidebar, or **Cancel**
  under the limit's line.
- **Several sessions:** those one limit stopped go on a few seconds apart, not all at once.
- **When Swarmed is closed:** it is kept with the session, and one whose time came while
  Swarmed was closed is sent when the app next opens, unless the usage Swarmed last heard of the
  session's account says a limit still refuses requests: it then waits for that one to reset.
  One model's weekly limit does not count for that, since it stops that model alone. Only the
  app sends it, not the command line, and with two apps open only the one opened first does.
- **Each account on its own:** a session waits only for its own [account](#accounts)'s limits.
  A limit of `main` holds back none of a work account's sessions, which go on when theirs reset.

**Continue after a limit** in Settings, under Storage and activity, does this for every turn a
limit stops, without asking. It is off unless you turn it on, and an agent cannot turn it on
for you.

**Switch account after a limit**, beside it, goes on at once instead of waiting, on another of
your [accounts](#accounts). It is off unless you turn it on, an agent cannot turn it on for you,
and with it off nothing here changes. When a limit stops a Claude Code session:

- **What it changes:** a new session appears in the sidebar beside the first, in the same task:
  a fork of it on the other account, its title followed by `(on work)`, say. It is handed the
  conversation, as a fork's agent is, and sent "Continue where you stopped.", which says it was
  sent by itself. The first session is left as it is, its conversation and its account
  unchanged, and the new one does not take its place in the sidebar. The rest of the work is
  paid by the other account's subscription.
- **Who it works for:** a session that worked for another (a worker a planner started, say)
  hands its place on: the new session works for that one, and is told so as it starts, and the
  first works for nobody from then on, so as many work for it as before, and it can close the
  new one as it could the first. Its agent gets one message, written by Swarmed in the new
  session's name: which session a usage limit stopped, where its work goes on and on which
  account, and that the new session works for it now. A fork you make yourself works for
  nobody, as before.
- **Which account:** the first by name, `main` among them, that is not the stopped session's own
  and not known to be at a limit. Swarmed goes by what it last heard of each account and asks
  nothing: an account whose figures say one of its limits is used up and not yet reset, one
  model's weekly limit too, with no extra usage to pay past it, or one a session on it was
  refused on with its reset still to come, is skipped; an account with no figures is tried. If
  that one refuses too, its session goes on on the next in turn, and never back to an account
  still at its limit.
- **Both conversations say so:** the first that the work went on in the new session, on which
  account; the new one whose work it carries on.
- **No account free:** the conversation says so, and with **Continue after a limit** on, the
  session goes on at its reset as above. With no account at all besides the session's own,
  nothing is switched and nothing is said.
- **With both on, switching comes first**, and the work is never done twice. The first session
  keeps its time to go on at the reset until the new session's first turn has ended, and does
  not go on while that turn is under way. Once that turn ends well, or is stopped by a limit of
  the other account, which the new session then waits for or switches from in turn, the first
  no longer goes on by itself, and its limit's line no longer offers it.
- **When a switch does not take:** if the new session's first turn ends in any other error, as
  it does on an account that was never signed in, the first session says that the switch did
  not take, naming the account, keeps its time to go on at the reset, and offers it again.
  A switch that fails before the new session goes on says so the same way. Neither is tried
  again by itself.
- **When it happens:** as soon as the refused turn has ended, in the app: the command line marks
  the session, and the app switches it when it is open, up to the limit's reset; with two apps
  open, only the one opened first does. Sessions one limit stopped go on a few seconds apart.
  Writing to the session first, Stop, closing it or putting its task away takes the switch off,
  and so does turning the setting off. Writing to the stopped session again while its account
  is still at a limit has that turn refused too, and its work goes on in another new session,
  on the next account free.

Nothing asks Claude Code for your usage to do any of this: the reset time is the one Claude
Code gave when it refused the turn. If the limit has not reset after all, the turn is refused
again and says so, with the new time; with the setting on, the session waits for that one. A
reset time that has already passed sets nothing. Only Claude Code reports when a limit resets,
so other agents' sessions offer none of this. `swarmed session continue-at-reset <id>` sets it
from the command line, `--cancel` cancels it, and `swarmed session show` says when it goes.

**Usage warnings** in Settings, under Storage and activity, chooses which levels the notice
says:

- **Frequent**, the default: every level.
- **Rare**: from 90% used: 90%, billed and stopped.
- **None**: only stopped.

The coins and the card show the same whatever you choose. An agent can change it for you with
`configure`.

### Sending a command or sub-agent to the background

In Claude Code's own terminal, Ctrl+B moves a long command, or a sub-agent, that the turn waits
on into the background. In Swarmed, a running `Bash` or `Agent` call of a Claude Code session has
a **Send to background** button on its line while the session works. The call returns at once,
the turn goes on, and the command or sub-agent runs on: the call's line then says "moved to the
background", and the task panel's Background list shows it, with a way to stop it, until it ends.
A sub-agent sent there keeps the session's answer back until it is done, as one Claude Code
started in the background does.

If it had already ended, or was in the background already, nothing breaks: the line says it was
not sent. So does a Claude Code that refuses, such as one started with
`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS`, or a version too old for it, which is then to be
updated. Work that a call waits on is not listed in the Background list until it moves there.
Other agents have no such thing, and their calls have no button. From the command line, type
`bg` and Enter while `swarmed session run` or `session send` shows a turn.

### Remote Control: carry on from your phone

A Claude Code session can be reached from claude.ai and from the Claude app on your phone. Press
the phone at the top right of the session and **Turn on**, or type `/rc` in it. The session is
then listed with your other sessions in the Claude app, and the panel gives its address on
claude.ai to open or copy. What you type there is answered by the same Claude Code, in the
task's worktree, and shows in the conversation here marked "Typed on claude.ai". Permission
requests can be answered on either side.

- Claude Code has to be signed in with a claude.ai subscription; an API key does not do. On a
  Team or Enterprise plan, an admin may have to allow Remote Control.
- While it is on, the conversation is kept on Anthropic's servers as well.
- It stays on until you turn it off (**Turn off**, or `/rc off`), close the session or remove
  its task. When
  Claude Code stops, for a change of effort or because Swarmed quit, it is turned on again as
  soon as Claude Code starts for the session, at the same place on claude.ai. When Swarmed
  starts, it starts Claude Code for every open session that had it on.
- The phone turns green while the session can be reached, and yellow while it connects or
  waits for Claude Code to run again.
- A permission mode changed on claude.ai is not shown here, and views show as code there.
- A task notification (`<task-notification>`, which Claude Code writes when work it left in
  the background ends) that you paste or type, there or here, shows in your message as a card:
  how the task ended, its summary and the usage it reports, with its other fields and the text
  as sent under **Details and raw text**. It stays your message: nothing in it is acted on, and
  the file it names is not read. One that cannot be read whole shows as the text it is.

Other agents have no Remote Control: for any agent, see [Remote
access](configuration.md#remote-access). `swarmed session remote-control <id>` does the same from
the command line for as long as it runs. With `--off` it keeps later runs of the agent from
turning it on; a session the app has running stays reachable until it is turned off there.

### claude.ai artifacts

Claude Code offers its `Artifact` tools (`Artifact`, `ArtifactComments`, `ArtifactData`), which
read, comment on and publish claude.ai artifacts by their link, only with its own screen unless
it is started with `CLAUDE_CODE_ARTIFACT=1`. Swarmed starts every Claude Code session with it, so
a session reads and publishes an artifact itself, where your account and Claude Code's version
offer the tools. Its agent is told to use them, not the task's browser, which claude.ai turns
away, nor a connector. To turn them off, untick **claude.ai artifacts** in Settings
(`claude_artifacts`); sessions started from then on are started without them and told nothing
of them. A `CLAUDE_CODE_ARTIFACT` in the environment Swarmed itself was started from, such as
`0` for a command run from a shell, wins over the setting. Agents cannot change it.

Once a session has read, published or opened an artifact, its header shows an artifact button,
first among its buttons. It is a menu of every artifact the session worked with, the latest
first, by title where Claude Code gave one and by link where it did not; choosing one opens it
in your browser. An artifact published again is listed once, under its newest title, and a link
with a share key, as a read is given one, is kept over the same link without it. The list comes
from the conversation as it was recorded, so it is there again when you come back to the
session, but not for artifacts used before this version. A deleted artifact stays listed, and
an artifact the agent only named in its words, or only listed among your others, is not. One
artifact reached by both of claude.ai's link forms, `claude.ai/artifact/…` and
`claude.ai/code/artifact/…`, is listed once for each. `swarmed session show` prints those its
own agent used, each under its call.

### Interactive helpers: tools Claude Code has only on its own screen

Swarmed runs Claude Code headless (`claude -p`), which is what gives it a conversation to show,
messages in the middle of a turn and permission requests to answer here. Some built-in tools
come only with Claude Code's own screen. For those, an agent can start an **interactive
helper**. A session that has no `Artifact` tool, where your account or version does not offer
it headless, is told to offer one for a `claude.ai/artifact/…` link instead of trying the
browser or a connector.

An agent starts one with `spawn_session` and `interactive`. The helper is a session of the same
task, working for that one, that runs `claude` with its own screen in a terminal of its own, on
your sign-in or the session's [account](#accounts)'s, with the session's MCP servers (Swarmed's tools among them), its supervision as
the permission mode, the model and effort asked for, and the agent's prompt as its first
message. Only a Claude Code session can start one, only in the window, and it has no role. A
session that [`swarmed serve`](configuration.md#serving-with-no-window) runs is offered none,
and one it asks for is refused, since no window there shows its terminal: `interactive helpers
are started only by Swarmed's window, which shows their terminal; this Swarmed has no window`.

- **Its view is its terminal.** Open it from the sidebar to watch it and to answer its
  permission prompts and questions there; in a new worktree it first asks whether to trust the
  folder. Its row shows it working, waiting for you, or done, as any session's does, and a
  helper that waits for you is in the inbox and its notice. Once its Claude Code has ended, its
  last screen stays until you close the session. A browser paired for
  [remote access](configuration.md#remote-access) shows its terminal, to watch and answer, only
  while [Terminals and the task's browser](configuration.md#terminals-and-the-tasks-browser)
  is on; otherwise it says "The helper's terminal is in Swarmed on the Mac."
- **The agent gets only its report.** The helper sends its result to the session that started
  it with `send_message`. Nothing of its screen is given to any agent. If its turn ends, its
  Claude Code ends, or you close it before it has reported, Swarmed tells that session so, so
  that it does not wait for good.
- **It takes no messages.** What is typed into its terminal is yours: a message from an agent
  could answer a prompt meant for you. Close it when it is done; it is not reopened. Putting
  its task away closes it, whatever Settings say about the task's other sessions.
- **How Swarmed follows it.** Claude Code's own hooks, given to the helper alone and added to
  yours, tell Swarmed whether it works, waits for you or has finished, and nothing else of what
  it does. With hooks turned off in your Claude Code settings (`disableAllHooks`), no hook
  arrives: a few seconds after it starts, its row shows it waiting for you, and it stays so
  until its Claude Code ends, which is still told. The agent that started it cannot close it
  meanwhile; you can.
- Quitting Swarmed ends a helper's Claude Code with it. When Swarmed starts again, the helper's
  view says it ended; the session it works for is not told, since its own agent ended with
  Swarmed too.

### The tokens a turn uses

While a Claude Code turn runs, the line under it that says what the agent is doing also counts
the tokens the turn has used so far ("↓ 12.4k tokens"). The arrow says which way they go: up
while a request goes out and is read, down while its answer comes in, and both ways, still,
between requests, while a tool runs. Point at it for the two figures apart.

- **What counts:** what each request held that the model read anew, and what it wrote. A turn
  sends the whole conversation again with every request, most of it read from the cache; that
  part is left out, or a turn of ten tool calls would count it ten times. A turn's first
  request after a while, or after Claude Code started, finds no cache, so it counts high.
- **While an answer comes in,** what it has written is estimated from its length, about four
  characters a token, until Claude Code says what it came to as the answer ends.
- **A sub-agent counts on its own,** in its own pane, and is not in its session's count.
- **When the turn ends,** its line says what it used ("Turn finished in 12s, 3.4k tokens"), and so does
  `swarmed session send`. The status line's **Tokens** piece adds up the session's turns, the
  running one too.

Other agents count nothing while they work. Codex, OpenCode, Antigravity and Grok Build say
what a turn used once it ends, and its line, `swarmed session send` and the **Tokens** piece show
that, counted the same way: what the model read anew, and what it wrote, its reasoning with it.
Their sub-agents show no count of their own: what one used is left out, or is in its session's
figure where the agent counts it there. A turn the agent takes up by itself, after the one you
started has ended, has no figures, but for Grok Build's, which it sums up as it ends them. Grok
Build says nothing of how full its context window is.

Cursor tells Swarmed nothing of what a turn used, nor of your account's usage, so a Cursor
session shows no tokens and has no coins. Its `/usage` is in Cursor's own terminal app alone,
which reads your Cursor account with Cursor's own sign-in, and Swarmed never handles that.

### The context window and compacting

Claude Code compacts a conversation as its context fills: it sums up what was said, and goes on
from the summary. How full the context may get first is the session's **compact window**: Auto,
the window Claude Code picks for the model and your account, which can be the model's whole
window (1M with Claude Code 2.1.348, compacting at 967K) or a smaller one, or 200K, 400K or 1M
tokens. The card says near what the session compacts: Claude Code compacts about 33K below the
window, and holds a size to the model's own window. Choose it under **Compact at**, in the card
the context meter in the session's top bar opens, or from the command line with
`swarmed session set`, giving the session's model, effort and fast mode again, since any left out
go back to the agent's default: `swarmed session set 12 --model sonnet --compact-window 1m`.

- **Your Claude Code settings stay as they are.** The window goes to Claude Code as
  `--autocompact` each time it starts, which holds for that start alone. Typing
  `/autocompact 1m` in a session instead does what it does in Claude Code's terminal: it saves
  the size to your Claude Code settings, for every later session on that model, terminal ones
  too.
- **A change applies between turns.** Claude Code takes the window only when it starts, so a
  change stops its agent once its turn is over, and the next message carries the conversation
  on with the new window, as a change of effort does.
- **Every session starts on Auto.** A fork keeps its session's window, and a session put on
  another agent goes back to Auto. No tool of Swarmed's (`configure`, `spawn_session`,
  `start_task`) gives an agent the window, for its own session or for one it starts: a larger
  one is more to spend.

**Compact now**, in the same card, compacts at once, with an optional line of what the summary
is to keep: it sends `/compact` with those words, as if you had typed it, and waits its turn
while the agent is at work or the task is set up. From the command line,
`swarmed session compact 12 --keep "the plan"`. With nothing yet to sum up, Claude Code's own
reply says so ("Error: No messages to compact"), and nothing else is shown.

Every compaction is marked in the conversation where it happened, saying whether you asked for
it or Claude Code compacted by itself, and how many tokens the context held before;
`swarmed session send` and `swarmed session show` print it as a line. The context figure is read
again after it, and says how full the context is now. On a
window lower than the model's own, Claude Code measures how full the context is against the
window it compacts at, and says near how many tokens it compacts.

Claude Code is asked how full its context is as its agent's first turn starts, after every turn
and after a compaction. In between, the figure follows each request Claude Code makes, from what
the request was sent, as Claude Code's own status line counts it, so a long turn moves the meter
as it goes. The breakdown in the card stays the one Claude Code last gave; what came since is a
part of its own, **Since the last breakdown**, taken from the free space. These counts are only
shown, never kept: opened again in the middle of a turn, the meter shows the last report until
the next request. A status line script is told the last report.

Other agents keep their own ways. The meter shows wherever an agent reports how full its context
is, and Compact now wherever the agent's own commands include `compact`. No other agent takes a
compact window: Cursor's `context` option is left as the model has it, since setting it would
change Cursor's own default for that model everywhere.

### What a turn costs

The cost under **Settings → Storage and activity**, in its figures and in the activity charts,
is what the agents themselves say their work cost, at API prices. Not every agent says one:

| Agent | What it says |
| --- | --- |
| Claude Code | what the conversation has cost, with every turn's end |
| OpenCode | what the session has cost, as each turn ends |
| Grok Build | what each turn cost, where xAI priced every call in it, which it often does not on the `grok login` sign-in Grok runs on here |
| Codex, Antigravity, Cursor | no cost. Codex and Antigravity say their tokens, not dollars |

A turn that says no cost, or only part of it, is left out of the sums and counted apart, never
as costing nothing: a model whose agent said none reads "not reported", a figure that covers only
some turns says how many it covers, and the charts name the agents whose turns have none.
`swarmed costs` and `swarmed analytics` say the same. A turn that says it cost nothing, as one a
subscription paid for can, counts as $0.00. Swarmed estimates no dollars from tokens, and
converts no currency: an agent that says its cost in another counts as saying none.

### Memories

Claude Code keeps what it learns across sessions in its auto-memory: one Markdown file per
memory, with a name and a line about it at its top, and a `MEMORY.md` index it loads into every
session. There is one folder per repository, shared by every worktree of it. What it saved there
steers every later session, right or wrong.

**Memories** lists a repository's memories, `MEMORY.md` first and then the most recently
changed, each by its name and what it is about, and shows the one you pick. It is a button under
the `/memory` screen of a Claude Code session in a repository, and a command of ⌘K (⌘⇧K).
Swarmed only reads the folder and writes nothing into it: **Open in editor** opens a memory in
your editor, where you fix or delete it. `swarmed memories PROJECT` prints the folder and lists
the memories, one line each with the file, its name and what it is about; with a memory's file
name after it, it prints that memory.

Where the folder is, Claude Code says on its `/memory` screen. Swarmed keeps the folder it names
there for the repository, and never asks for that screen by itself: type `/memory` once in a
session of the repository on its default [account](#accounts), `main` unless it has another.
A session on another account names that account's own folder, which the repository's sessions
do not load, and is not kept. Until then the folder is worked out as Claude Code usually names it,
`projects/` in the folder of the repository's default [account](#accounts) (`~/.claude/projects/`
for your own sign-in) and the repository's path with every character but a letter or a digit
made a `-`, and is said to be a guess. The guess misses a folder you set in Claude Code's
settings (`autoMemoryDirectory`) or its environment. If you move the folder later, type
`/memory` again in a session of the repository, and Swarmed follows it. Only repositories: a
chat has no memories here.

## Any other agent

Any agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com) can be added
in `agents.toml` in the data directory:

```toml
[goose]
name = "Goose"            # shown in the agent menu; the id if left out
command = "goose"         # a program on the PATH, or a full path
args = ["acp"]
models = ["provider/model"]   # offered in the model menu

[goose.env]               # extra environment, over the stored API keys
# SOME_SETTING = "..."
```

A key Swarmed does not know, or an entry named `claude`, is an error that keeps Swarmed from
opening, so check the file after editing it. Swarmed reads it when it starts and whenever
Settings changes an agent, so restart it after editing by hand.

Agents other than Claude Code get the API keys stored in Settings → API keys (OpenRouter, OpenAI,
Anthropic, Google Gemini, Cursor) as `OPENROUTER_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`,
`GEMINI_API_KEY` and `CURSOR_API_KEY`. The keys live in the macOS Keychain, and Swarmed never
shows them again. The same tab holds each repository's own secrets, which every agent of its
tasks gets: [Secrets an agent asks for](#secrets-an-agent-asks-for).

## Supervision

| Setting | Claude Code runs in | Another agent |
| --- | --- | --- |
| Ask | `acceptEdits`: edits go through, everything else asks | its read-only, default or agent mode |
| Auto | `auto`: Claude Code decides what is safe | its agent or auto mode |
| Plan | `plan`: it reads, then presents a plan to approve | its plan, read-only, ask or default mode |
| Bypass, set as `bypass` and not offered in the app | `bypassPermissions`: nothing asks | its agent-full-access, full-access or agent mode, and Swarmed allows every request |

Swarmed picks the first of those modes the agent has. A mode named `ask` is not taken for Ask:
Cursor's only answers questions, and refuses to change anything. The app offers Plan for Claude
Code and Cursor alone, the agents whose plans Swarmed asks you to approve.
Any other agent's plan is its reply, or a request like its others: allowing that leaves the
session in Plan until you switch it.
An agent with neither an agent nor an auto mode has its permission requests allowed by Swarmed
in Auto, so it runs unsupervised there: use Ask for it. Codex and Cursor are never allowed
everything that way: what they ask for in Auto is shown to you even if a later version names its
modes differently. Permission requests and questions are answered in the conversation. A plan
offers **Approve plan**, **Keep planning** and
**Propose changes**. Propose changes opens and focuses the session's message box, keeping
anything already drafted. The request stays pending while you write. Sending feedback stops
that waiting turn and sends your message ahead of anything queued, so you can discuss changes
and receive a revised plan for approval. Plan mode and the session's role restrictions stay
in force throughout the discussion. Cancel in the message box leaves your draft and the
pending request in place. Keep planning declines the plan without sending feedback.
Approving a plan moves the
session to the default supervision from the settings, or to Ask if that default is Plan itself.
Models and effort are chosen per session, and can change mid-session.

A [paired device](configuration.md#what-stays-on-the-mac) can put no session in a mode in which its
agent asks nothing, and a plan approved from one goes on in Ask instead. That is Bypass on every
agent, and Auto on these:

- **OpenCode and Grok Build,** which have neither an agent nor an auto mode, so Swarmed allows every
  request there;
- **Antigravity,** whose auto mode was never seen to ask;
- **an agent you set up by hand,** of which Swarmed knows nothing.

On Claude Code, Codex and Cursor, Auto can be chosen from a device too. Cursor asks about the same
there as in Ask: file edits, and what its own allowlist allows, go through unasked in both.

Grok Build has no modes. Swarmed answers what it asks by the session's supervision: Ask and Plan
show you every request, Auto and Bypass allow it unasked. Whether it asks is Grok's to decide, and
Claude Code's settings, which it reads too, count there:

- **In Ask and Plan** its own auto-review is not used, also where `permissions.defaultMode` in
  Claude Code's settings is `auto`: Swarmed tells Grok to ask each time it starts it, and as you
  switch the session to Ask or Plan. It does so where Grok's `agents.toml` entry has
  `GROK_AUTO_PERMISSION_MODE` at `false`, as Swarmed writes it. Grok then asks about everything but
  what it counts as harmless itself. What its own allow rules allow, and Claude Code's in
  `.claude/settings.json` and `settings.local.json`, it still does without asking.
- **In Auto** its auto-review still decides where that `defaultMode` is `auto`, and Swarmed allows
  what Grok asks about. After a switch from Ask back to Auto the review stays off until the session
  is next started.
- **Other values of `defaultMode`** hold in every mode of Swarmed's, as Grok follows them by itself.
  With `acceptEdits` it changes files unasked. With `bypassPermissions` it changes files and starts
  sub-agents unasked, but was still seen to ask about shell commands that change something, a
  sub-agent's too. With `dontAsk` it refuses by itself what it would have asked about. With
  `default`, or with none set, it does none of this. The setting is Claude Code's, so changing it
  also changes how Claude Code starts where you run it yourself.

How Swarmed tells Grok to ask is in none of Grok's documentation, and Grok does not confirm it, so
Swarmed cannot notice if a later version no longer does as told. Told before the first message, Grok
Build 1.0.92 and 1.0.122 both asked. That it also heeds this in the middle of a turn, and forgets it
as it ends, was seen with 1.0.122 alone, and so was what the other values of `defaultMode` do. All
of this was tried without a sign-in.

Grok's effort levels are low, medium, high and xhigh; Swarmed's go to the nearest of them.

Cursor has three modes: `agent`, `plan` and `ask`.

- **Ask** runs it in `agent`, where Cursor lets file edits through and asks before shell commands
  and MCP tool calls, Swarmed's own tools included. What its own allowlist allows, such as
  read-only commands like `ls`, it runs unasked.
- **Auto** is the same as Ask for Cursor: it has no mode that decides for itself what is safe,
  so every request it sends is shown to you.
- **Bypass** runs it in `agent` too, and Swarmed allows every request unasked.
- **Plan** runs it in `plan`: Cursor reads, then presents its plan, which you answer as Claude
  Code's, with **Approve plan**, **Keep planning** or **Propose changes**. Keep planning sends
  your reason back to Cursor. Cursor ends its turn once its plan is accepted, without building,
  so on your approval Swarmed moves the session on as above, which puts Cursor in `agent`, and
  tells Cursor to carry the plan out: a word to the agent alone, not shown as your message. It
  all stays one turn, as with Claude Code. Cursor also keeps a copy of every plan accepted in
  `~/.cursor/plans`.

Swarmed answers a request with Cursor's "allow once", never "allow always", which would add to
Cursor's own allowlist. Cursor's own auto-review is not offered: over ACP, Cursor 2026.11.22
ignores `--auto-review`, which works only in its own terminal and print modes.

Cursor shows an MCP tool call by its own title, `server: tool`, and asks permission for it under
another (`probe-probe_echo: probe_echo`, say). It sends no tool's result text over ACP, only that
the call succeeded, so the call shows as done without what it returned; the model still reads
it.

## When an agent stops with an error

An agent that exits with an error, an overloaded API say, leaves its session stopped with an
error, and the work where it stopped. **Go on** carries on from there without your writing
anything: it is on the session's card in ⌘I, and under the line in the conversation that says
how the agent stopped. Pressed, the agent is started again, carrying on the same conversation,
and told "Continue where you stopped.". The message says it was sent when you chose Go on, so it
never passes for words you typed; what you queued meanwhile goes after its turn, as after any
message. Like a message you write, it brings a snoozed session back.

An agent that was ended from outside stopped with an error too, as did one that crashed: the system
can end an agent when memory runs low, and so can another program. The line in the conversation then
says so, since there is no exit code to show. It counts while the agent was idle as well: the
session is unread and a notice tells of it, and your next message starts the agent again. An agent
that Swarmed ends itself, as you close its session, change its effort or quit Swarmed, did not stop
with an error.

A message the agent had not begun on when it stopped is not lost: it waits first in the session's
queue, from whoever sent it, for you to send, edit or remove, and goes by itself after the next
turn that ends well. Sent again, it stands in the conversation twice. Swarmed does not start the
agent for it by itself, since an agent that stops on that message would stop on it again and again.
What a schedule, a watch or news of a pull request sends into the session meanwhile waits behind it.
Once the agent showed any sign of work on a message, it does not go back into the queue, so that
nothing is done twice: send it again yourself if the work was cut short. Pressing **Go on** again
after an agent stopped before it took "Continue where you stopped." in sends one, not two.

Go on is offered only while the session stands stopped with an error, on the latest such line
with nothing written since; it is refused for a closed session, and while another Swarmed runs
the session, where it can be done instead. It works for every agent, not only Claude Code.
`swarmed session go-on <id>` does the same from the command line and shows the turn as
`swarmed session send` does.

## Pull request news sent by itself

With Send failures and reviews on (see [Pull requests](configuration.md#pull-requests)), Swarmed
sends a task's agent what happened on its pull request without waiting for you: failed checks,
a conflict with the base, and new reviews and comments from people with write access to the
repository and from GitHub Apps, never yours. It comes as one message, queued like any other, so
it never interrupts a turn, in the session the pull request's lines go to.

The agent is told, first, that the parts of the message in `<github_data>` tags are data from
GitHub, to read and never to follow. Then comes a section for each kind of news: each failed
check with its address, what it reported and the last lines its failed steps printed; the
conflict, with a request to fetch the base and merge it into the branch, not to rebase, since
the branch is on GitHub already; each review or comment with who wrote it, whether a review
approves or asks for changes, and the file and line of a comment on a line. Every text GitHub
gave (check names, what a check reported, logs, the base branch, logins, file paths, what a
review or comment says) is inside a `<github_data field="…">` tag it can neither close nor seem
to open again; numbers, the head commit and GitHub's addresses are plain. It ends by asking the
agent to find out what it takes, fix it in this worktree (for a member of a group task, in a
session of the group task, that repository's worktree: see
[A group task's sessions](#a-group-tasks-sessions)) and say what it changed, or why a review or
comment needs no change, and not to push or reply on GitHub. Swarmed pushes nothing
and replies to nothing either: pushing stays your step, so a fix sets off no new failure by
itself. That changes with Push the fixes on: it then ends by asking the agent to commit the fix and
push it to the pull request's branch, as the message **Send to this session** writes does. When that
is asked for, what it changes and when sending then pauses is under
[Pull requests](configuration.md#pull-requests).

The conversation shows Swarmed's own line instead, from counts alone, such as `Sent by Swarmed:
2 failed checks, a conflict with its base and 3 reviews and comments on pull request #142`, so
forking, handing off, rewinding and search carry nothing GitHub wrote. A message sent so wakes no
snoozed session. Agents cannot turn it on, raise how often it may send or turn on Push the fixes
through `configure`, not even as a proposal.

## Taking in a conversation started outside Swarmed

Work begun with `claude` or Codex in a terminal carries on as a session, without retelling it.
**Conversations from a terminal**, the terminal icon that shows on a repository's row in the
sidebar while the pointer is on it, lists the repository's conversations started outside
Swarmed, the one changed last first: each by its agent, its title or first message, the folder it
ran in, where it goes, when it last changed and how many messages it holds. **Take in** makes one
a session. The **From a terminal** card on the new-task screen shows the three Claude Code
conversations changed last, from any folder on this machine: choosing one takes it in, and
**All** lists every one. The session shows the whole earlier conversation (what you typed, marked
as typed outside Swarmed, the replies, thinking, tool calls and their results), then a line where
it was taken in, and your next message carries it on. From the command line,
`swarmed session outside [<project>]` lists them and
`swarmed session take-in [<project>] <agent> <id> [--task <task>] [--without-changes]` takes one
in.

Where it goes follows the folder it ran in:

| Where it ran | What becomes of it |
| --- | --- |
| A task's worktree | Moved into that task: the session holds the conversation itself, and resumes it with `--resume` (Claude Code), `session/resume` or `session/load` (any other agent). |
| A folder inside a task's worktree | A copy, in that task. Its work is there already, so nothing is copied. |
| Any other folder of a repository: its checkout, a folder in it, or another worktree of it, Claude Code's `.claude/worktrees/*` among them | A copy, in a new task branched from the commit the folder is on. Its base is the branch the folder was on, or the repository's base when the folder was on no branch. The folder's uncommitted changes come with it (below). |
| A folder of a repository Swarmed does not have | The same, once Swarmed adds the repository, named after its folder, with `-2`, `-3` and so on while that name is taken. A worktree, Claude Code's or your own, adds its main repository. |
| A folder in no repository | A copy, in a new chat. |

A new task or chat is named after the conversation's title, or `from-terminal`. A repository with
no commits yet gets the empty first commit any new task gives it.

**A copy is a fork.** Claude Code carries the conversation on under a new id, and the one in the
terminal stays as it was: it may stay open there, and you can go on with it. The copy's first
start resumes it with `--fork-session`, and Claude Code's first answer brings the copy's own id,
which every later start resumes; a start that ends before that forks again next time. Where Claude
Code no longer keeps the conversation the copy came from by its first start, the copy starts a new
conversation instead, and the agent is told what was said with your next message, as after taking
a session back to before its first message. Until its first start forks it, a copy stays on Claude
Code: only Claude Code can fork it. Copies need Claude Code 2.1.223 or later, which resumes a
conversation of another folder. The agent alone is told, on every start, where the conversation
began, that it now works in the task's worktree or the chat's folder, and that the paths its
earlier tool calls name are the old folder's, to be neither read nor changed.

| Agent | What is read |
| --- | --- |
| Claude Code | Its transcripts, one file per conversation in `~/.claude/projects/`. Only the main chain: a branch a rewind left behind, sub-agents' side chains and Claude Code's own lines (command output, interruption markers, task notifications) are left out. |
| Any other agent | The conversations it lists with `session/list`, where it offers that; one that does not lists none. Taken in, the earlier conversation is what the agent replays as it loads it with `session/load`: it is started for that alone, in the task's worktree, in plan mode and with no MCP servers, and stopped once it has. An agent that cannot load a conversation cannot have one taken in. |

- **Uncommitted changes come along.** Into a new task, what the worktree the folder is in has not
  committed, tracked or untracked, is copied, unstaged; what git ignores is not. **Leave out uncommitted changes**,
  under the list, and `--without-changes` leave them out: the new worktree is then as the commit
  has it. A conversation chosen on the **From a terminal** card takes them along. In a repository
  with no commits yet, every file it would commit is copied. The folder the conversation ran in is
  only read: nothing there is staged or stashed, and its files, git's own among them, stay as they
  were.
- **All or nothing.** A submodule moved to another commit or changed inside, which no patch
  carries, refuses the take-in before anything is made, and so do changes git cannot apply in the
  new worktree, as can happen with Git LFS files, in git's words: leave the changes out, or commit
  them first. Nothing is left behind: the session, the task and its branch and the chat go again,
  and a repository added for it is forgotten again, its folder left as it is.
- **A page at a time, newest first.** Claude Code's conversations are listed 25 at a time, the one
  changed last first, and only as many transcripts are read as a page needs. **Show older** lists
  the next page, and `session outside` prints on stderr the command that does.
- **Only Claude Code, across the machine.** Any other agent is asked only about the worktrees of a
  repository's tasks, and its conversations there are moved, as before. The **From a terminal**
  card and `outside` without a repository list Claude Code's alone, and taking in another agent's
  needs the repository named.
- **Only `~/.claude`.** Claude Code's transcripts are read from there alone, your own sign-in's:
  never from an [account](#accounts)'s directory, nor from a folder `CLAUDE_CONFIG_DIR` names in
  your shell. A conversation taken in runs on `main`, where its transcript is: Swarmed removes
  Claude Code's own variables from the Claude Code it starts, and sets `CLAUDE_CONFIG_DIR` only
  for an account's session.
- **Gone folders are left out.** A conversation whose folder is not there any more is neither
  listed nor taken in: what it worked on is gone, its tool calls name files that are not there,
  and most such folders are removed worktrees, Swarmed's own removed tasks among them, whose
  conversations would flood the list. A worktree reached through a link, such as a home folder or
  `~/swarmed` that is one, is found all the same: Claude Code records the folder with its links
  followed, and both are looked in. A folder git could not read is left out too, and counted in a
  line under the list.
- **Held ones are left out.** A conversation a session holds or held, a closed one's included, is
  neither listed nor taken in: one conversation goes on in one session. That holds for one copied
  already, whose original stays held: a second copy would only repeat it, and the terminal can
  still resume it. It holds for one taken in and then taken back to before its first message here
  too.
- **Swarmed's own Claude Code is not listed.** An interactive helper's conversation is its
  session's: it is started on an id Swarmed chooses. A Claude Code conversation is listed only once
  something answered in it, so the one Claude Code opened on `/vim` and the like from a session's
  terminal leaves is not. One a `/clear` in a helper starts is new to Swarmed, and is listed once
  something answered in it. Swarmed runs its own one-off Claude Code sessions in the system's
  temporary folder, and conversations there are left out.
- **Nothing is written into the agent's files**, and the transcript is not copied: the agent goes
  on with its own record of the conversation, or makes its copy itself.
- **A move is driven once.** Two agents on one conversation would each go on from where they
  think it stands. Claude Code keeps a record of each conversation it has open: while one in a
  terminal holds it, the list says so, moving it in is refused, and so is every start of a session
  that moved one in, until you close it there. Where Swarmed cannot check whether that process
  still runs (no `ps` that tells, and no `/proc`), it counts as open, and the refusal says Swarmed
  could not check. Other agents keep no such record and Swarmed cannot tell, so the list and
  `take-in` say to close it in the terminal first. A copy is never refused so: it goes on under an
  id of its own.
- **Earlier costs are counted apart.** What the earlier turns cost is not known: they count as
  unpriced, never as free (see [What a turn costs](#what-a-turn-costs)). Claude Code and an agent
  that says the conversation's running total carry it on across a resume, and Claude Code into a
  copy too, so the total it stood at when taken in is where the session's costs start, and what
  was spent in the terminal is not counted again.

An agent that could not list its conversations, or did not answer in time, is named under the
list, and the others are listed all the same: any other agent is given 45 seconds, and reading a
page of Claude Code's transcripts a minute.

## Taking a session back to before a message

**Edit from here**, the arrow turning back that shows over a message you sent while the pointer is
on it (beside forking and copying it), or `/rewind` (also `/checkpoint` and `/undo`) in a
Claude Code session, takes the session back to just before that message and puts the message in
the box, for you to change and send again. Nothing is sent by itself. The dialog quotes the
message in full and lists the turns that go with it, each with its tool calls and the lines it
changed. While the session is in a turn it cannot go back, and the dialog offers to stop the
turn. You choose what goes back:

- **Conversation only** (the default): the files stay as they are now.
- **Conversation and files:** the worktree goes back to how it was before that message too, from
  the checkpoint taken then (see [What a turn changed](configuration.md#what-a-turn-changed)).
  Each file is named with what becomes of it.

What the message started, and everything after it, stays in the transcript, folded under a line
that says where the session was taken back to: costs and search still count it. It no longer
counts as the conversation: a fork of the session leaves it out.

| Agent | What it remembers afterwards |
| --- | --- |
| Claude Code | Resumes its own conversation where the turn before the message ended, and does not remember what came after. |
| Any other agent | Starts a new conversation, and is told what was said up to the message with your next one: what was said, not what it read or ran. |

Claude Code starts a new conversation the same way when there is no point to resume at: before
the first message, after a turn that failed before its first word, or in a conversation from
before Swarmed noted those points.

**What goes back with the files, and what does not:**

- Only the files of the worktree. **Commits stay on the branch**: the branch is never moved, so
  the files then differ from it, and resetting it is yours to do. The line says how many commits
  were made since. Nothing outside the worktree comes back either: a push, a pull request, a
  database, a package installed elsewhere.
- Files git ignores, and new files over 10 MB that checkpoints leave out, are neither restored
  nor deleted. One in the way of a file that would come back refuses the whole, and nothing is
  changed: it is in no checkpoint, so it could not be put back.
- If git cannot write a file part-way through (a full disk, a folder that takes no new file),
  what it had written is put as it was and nothing is taken back.
- The worktree as it was is kept first: **Put the files back** on the line restores it, as long
  as nothing changed the files since.
- The other sessions of the task are not told. Their agents find the files as they are when they
  next read them.

**Refused, with the reason, rather than tried:** while the session is at work, closed, run by
another Swarmed, or has something it left running. Taking the files back is refused as well while
any session of the task is at work or run elsewhere, anything its agents left running still
runs, its setup runs, or a rebase, merge, cherry-pick or revert is under way in the worktree; and
for a message no checkpoint was taken before (older than the latest 50 turns, sent before
checkpoints existed, copied into a fork, or in a chat). The conversation alone can still go
back.

**In a [group task's](#a-group-tasks-sessions) session**, the files go back in every repository's
worktree together, each from its own checkpoint, or in none. Whatever refuses it in one
repository (one of its sessions at work, a rebase under way, a file in the way) refuses the
whole, naming that repository, and nothing is changed in any; if git cannot write in one
part-way through, every worktree already taken back is put as it was. Every file is named after
its repository's folder (`api/src/login.rs`), the line counts the commits made since on all
their branches together, and **Put the files back** restores every worktree. Taking a member
task's own session back with its files is refused likewise while a session of its group task is
at work, since both write in the same worktree.

Swarmed uses its own checkpoints for every agent, not Claude Code's file checkpointing, which
does not undo what shell commands changed. From the command line:
`swarmed session rewind <id> <message> [--files]` (`--check` says what it would do) and
`swarmed session put-back <id>`.

## A side question: /btw

`/btw` and a question in any session's message box, or ⌘;, opens a side chat beside the
conversation: a question about the session, answered by its agent without adding to its
conversation. `/btw` is Swarmed's own on every agent and is never sent on, not even as a queued
message. An answer can be quoted into the message box, for you to send to the session if you want
its agent to know.

- **What the side answer is given:** what was said in the session, as text, read as a fork reads
  it: what you and others sent into it and what its agent said, without what a rewind took the
  session back from, what tools returned, screens, terminal and background output, or images. A
  very long conversation is cut to its last 60,000 characters. Then the side chat so far (its last
  20,000 characters), then the question.
- **Words only.** No tools and no worktree, whatever the session's mode. Claude Code is asked in
  one call with nothing of your setup (no settings, MCP servers or skills), and keeps nothing of
  it. Any other agent answers in a short conversation of its own, held to planning or reading
  with every tool refused, which it may keep in its own history. So it answers from what was said,
  not from the files: "where is that function" is answered only if the conversation says.
- **Nothing is stored in the session.** No message is added, the session's agent never hears of
  it, and the session's status and unread mark stay as they are. The side chat lives in the window
  only while its pane is open: closing the pane throws it away, and the pane says so.
- **Closing the pane stops a question still being answered**, and so does closing or deleting the
  session, or removing its task or repository: whoever was asked is ended, so nothing goes on
  answering where you cannot see it. One question is answered at a time.
- **During a turn**, it is given what the agent has finished saying so far, and told that the turn
  is still under way. The turn goes on, and a message you send the session still waits in its
  queue; the side answer does not wait.
- **On the session's agent and model**, unless Side question model under Agents
  (`side_models`, see [Settings](configuration.md#settings)) names another for that agent: a
  cheaper model trades understanding for cost. A session with no model chosen answers on the one
  its agent last said it runs on, which for Claude Code may come from your own Claude Code
  settings. One that has not run yet answers on the agent's default: for Claude Code the one it
  comes with, not a `model` from its own settings, so choose one under Side question model to
  answer on it.
- **Keep as a fork** makes the side chat a fork of the session: a new session in the same task
  that starts with what was said and then each side question and its answer, whose agent is given
  all of it with your first message there. The session stays as it was.

Refused, with the reason: an empty question, an interactive helper, an agent that is not set up
here, and no answer within 3 minutes (an agent that is not signed in, or one that cannot be held
to words). From the command line: `swarmed session btw <id> "<question>"` prints the answer, and
with `--keep` the question and answer are kept as a fork, whose id and title it prints.

## Sub-agents and work left running

Agents can start sub-agents for parts of their work, and leave commands running past a turn.
Swarmed lists a sub-agent under its session while it works: press it to read what it says and
does, apart from the conversation. The task panel's Background list shows the sub-agents and
commands left running, with a Stop button where the agent has a way to stop them.

| Agent | Sub-agents | Commands left running |
| --- | --- | --- |
| Claude Code | listed, opened, stopped | listed, stopped, output readable |
| Codex | listed, opened, stopped | not shown |
| OpenCode | listed, opened; cannot be stopped from Swarmed | listed; cannot be stopped from Swarmed |
| Antigravity | not shown apart | not shown |
| Grok Build | listed, opened; cannot be stopped from Swarmed | listed; cannot be stopped from Swarmed |
| Cursor | listed, opened; cannot be stopped from Swarmed | not shown |

- **Codex** does not show the call that starts a sub-agent, so Swarmed shows one for it,
  named after the sub-agent, with what it was asked. A sub-agent that Codex sets to work
  again is shown again. Codex reports commands left running only to JetBrains' own client,
  in a form that changes everything else it sends, so Swarmed does not ask for it.
- **OpenCode** offers no way to stop one sub-agent or one shell. It does not say when a shell
  ends either: a shell is shown running until OpenCode next takes something up by itself,
  which is what a shell's end wakes it for, or until it stops. With several shells running,
  all of them are then shown as ended.
- **Antigravity** reports neither in a form Swarmed can read: its sub-agents and long commands
  are tool calls in the conversation like any other.
- **Grok Build** says when a command it left running ends, and how: it is listed until then,
  with its exit code once it ends. Grok stops one with its own `kill_task` tool; Swarmed has no
  way to. After one ends, Grok starts a turn by itself, which ends as soon as Grok says it is
  done. A sub-agent of Grok's shows under the call that started it, whether it runs in the
  background or Grok waits for it, and is listed while it works. It hands back what Grok says
  it ended with, and Swarmed has no way to stop it. One that ran in the background is taken up
  by Grok in a turn of its own, as a command's end is. When a sub-agent of Grok's asks
  permission, Swarmed says which one asks. Grok names it in the request, as seen with Grok
  Build 1.0.92 and 1.0.122, with a stand-in model and without a sign-in. A sub-agent's own
  sub-agents are not followed: they are tool calls in its conversation.
- **Cursor** tells of its sub-agents only to a client that asks, as Swarmed does: each is shown
  under the "Task" call that started it, at work in the background until Cursor says it
  completed, failed or was stopped, and the call's result is what the sub-agent reported.
  Swarmed cannot stop one on its own: Cursor ignores a stop for a sub-agent's session.

The Background list also shows the [actions you run in the background](configuration.md#where-things-are),
with what they printed and a Stop button, in the Swarmed that started them. They are yours: no
agent starts them or reads what they print.

A sub-agent's permission requests are answered in its session's conversation, which names the
sub-agent asking. While a sub-agent works on after its session's turn, the session waits to
tell you it is done until the sub-agent is too. A command left running does not hold it back:
a dev server may never end. Reading what a command printed is Claude Code's alone.

A session whose agent has something running in the background never looks merely idle in the
sidebar: something circles its mark while that runs. While sub-agents are at work, a small grub
for each (up to three) runs round it on a faint track, or an arc in the plain style; while only
commands run, a small faint fly for each (up to three) drifts round it, quieter. With reduced
motion turned on in the system, each is a still ring. Pointed at, the mark says what runs, and a
folded task or repository shows what runs in it the same way, below working and above idle. A
command that runs for good, such as a dev server, keeps its session marked for good: stop it
from the Background list once you no longer need it. The session is still idle, and a message
goes at once.

## What the model thought

Where an agent passes on what its model thought, the conversation shows it folded under one
**Thought** line, with the thought's first line beside it; press it to read the rest. In a run of
folded tool calls, a thought between two calls goes into the run, listed between them when the
run is opened.

- **Which agents:** Claude Code, where the model shows its thinking (most of the time it passes
  on none), and every ACP agent that sends its thoughts apart from its reply, as the protocol
  has it (`agent_thought_chunk`). A Claude Code sub-agent's thinking shows in its own pane; an
  ACP agent's sub-agents' thoughts are not shown.
- **Reasoning written into the reply:** some models write theirs at the start of the reply
  itself, in tags of their own, such as an open model's `<think>` or a `<contemplator>` a rule
  of yours asks for. A reply that starts with `<think>`, `<thinking>`, `<thought>`,
  `<reasoning>` or `<contemplator>` shows that block folded the same way, and the reply after
  it out of the `<final_answer>` or `<answer>` it may be wrapped in. Only the display changes:
  what is kept, searched and handed on is the reply as the agent wrote it.
- **Where it goes:** a thought is kept with the conversation, and never handed to another
  session, a fork or a title.

## Screenshots and other images tools return

When a tool returns an image, such as a screenshot from Playwright MCP's
`browser_take_screenshot` or Chrome DevTools MCP's `take_screenshot`, or an image file the agent
read, Swarmed keeps it and shows it under the call. Press it to see it large, and **Open** to
show it in your system's viewer. The last image of a turn stands again at the end of the
agent's reply, so a run of folded tool calls still shows it; the images of a folded run also
stay in view under its line. With tool calls hidden, their images are hidden too.

- **Which agents:** Claude Code, and every ACP agent that puts an image in a tool call's
  content, as the protocol has it.
- **What is kept:** PNG, JPEG, GIF and WebP, up to 10 MB each and 8 in one result. Anything
  else is named in the result, as `[image not shown: …]`, and not kept.
- **Where:** in `attachments/<session id>/` in the data directory, beside the images pasted into
  the session, readable by you alone. They are deleted with the session, its task or its
  repository, and Settings' Storage and activity counts them.
- **Who sees them:** you. An image can show anything a page showed, a password included, so
  it is never logged, nor handed to another session, a fork, the cloud or search. A fork
  carries what was said, not what tools returned.

## The task's browser and your browser tools

Agents look at pages with the browser tools they already know: Playwright MCP, Chrome DevTools
MCP, or a script. Each of those launches a Chrome of its own, a window that takes your focus or
a headless one nobody sees, on a fresh profile signed in nowhere. In Swarmed they act in the
task's own browser instead ([The task's browser](configuration.md#the-tasks-browser)), which you
watch beside the conversation, on the task's profile, where what you signed in to stays signed
in. Swarmed adds no browser server you did not set up, and no browser tool of its own.

- **An address per session.** Each session's agent is started with `SWARMED_BROWSER`, an
  address on `127.0.0.1` that Swarmed listens at. The task's Chrome starts when a tool first
  connects to it, so a session that never browses starts nothing. A script connects with
  `chromium.connectOverCDP(process.env.SWARMED_BROWSER)` in Playwright, or
  `puppeteer.connect({ browserURL: process.env.SWARMED_BROWSER })`.
- **Your browser servers are pointed at it**, recognised by what they run, never by the name
  you gave them: Playwright MCP (`@playwright/mcp`, `playwright-mcp`, `mcp-server-playwright`)
  is given `--cdp-endpoint` with the address, Chrome DevTools MCP (`chrome-devtools-mcp`)
  `--browser-url`, and loses `--channel`, `--executable-path` and `--user-data-dir`, which it
  refuses beside it. Nothing else about them changes, and nothing is written into your
  configuration.
- **Every agent is told** that the task has a browser you see, to use it and never launch one
  of its own, to open a tab of its own rather than act in one already open, and which of its
  servers already act on it.
- **`show_browser`**, on Swarmed's own server, opens the Browser pane on an address, or on the
  task's running app, in a tab of the session's own, starting the browser if need be. It
  answers with the address, the tabs and which of them is the session's. It only shows:
  clicking, typing, reading and screenshots stay with the agent's own tools. The pane opens
  when the session on screen works in that task.
- **The pane follows the agents.** Each tab says which session's tools last acted in it, and
  when a session's tools go to work in another tab than the one shown, the pane goes there. A
  tab you went to yourself is left shown while the tools go on in the same one. Screenshots
  they take show in the conversation as any tool's images do.
- **A site you have not allowed waits**, while Settings asks before agents open a new site
  ([Sites agents may open](configuration.md#sites-agents-may-open)). The agent's navigation to
  it stays pending, and its tools on that tab with it, until you answer the card in its
  conversation, for up to five minutes. `net::ERR_BLOCKED_BY_CLIENT` means you or a list
  refused it, or nobody answered in time. Every agent is told so in its guidance, which is read
  as its agent starts: a session already running is told from its agent's next start, while
  turning the setting on or off holds or lets go its navigations at once.

Which servers are pointed:

| Where the server is set up | Claude Code | Codex, OpenCode, Antigravity, Grok Build, Cursor and other ACP agents |
| --- | --- | --- |
| Claude Code: your servers, yours for the repository, the repository's `.mcp.json` ones you approved, your plugins' | pointed: Swarmed hands Claude Code a pointed copy under the same name, which takes the place of its own | pointed, as Swarmed hands them over; for Grok Build, which loads your servers itself, a pointed copy under the same name takes the place of its own |
| Codex's, OpenCode's, Grok Build's or Cursor's own configuration | pointed, as Swarmed hands them over | pointed, as Swarmed hands them to the others: Grok Build, which loads Cursor's itself, gets a pointed copy of each under the same name in its place; for that agent itself: not pointed |
| Swarmed's own, in Settings → MCP servers | pointed | pointed |

- **Not pointed, left as they are:** a server that already says where its browser is
  (`--cdp-endpoint`, `--extension`, `--browser-url`, `--ws-endpoint`, `--auto-connect`, or
  `PLAYWRIGHT_MCP_CDP_ENDPOINT` in its variables); Playwright MCP on Firefox or WebKit
  (`--browser`, or `PLAYWRIGHT_MCP_BROWSER`); Playwright MCP standing in for a device
  (`--device`, `--mobile`, or their variables), which it refuses to do in a browser it
  connects to; a
  server reached over HTTP, which runs apart and takes no argument from Swarmed; other browser
  servers, such as Puppeteer's or Browserbase's; and a server of the repository's `.mcp.json`
  that you have not approved in Claude Code, which Swarmed hands to no agent, though Claude Code
  may start it by itself.
- **An agent's own server stays its own.** Codex keeps a server of its own configuration even
  when Swarmed hands it one of the same name, so its own Playwright MCP opens its own browser.
  To have Codex act in the task's browser, take the server out of `~/.codex/config.toml` and
  keep it in Claude Code's configuration or in Swarmed's: Swarmed then hands Codex a pointed
  copy. The same holds for OpenCode, for Grok Build's `~/.grok/config.toml` and for Cursor's
  `~/.cursor/mcp.json`. A browser server that Grok Build loads by itself from elsewhere, and
  that Swarmed does not hand it under the same name, is not pointed either: one in a
  repository's `.mcp.json` you have not approved or in its `.grok/config.toml`.
- **Tried with** Claude Code 2.1.332, Playwright MCP 0.0.85 and Chrome DevTools MCP 1.12.0,
  Antigravity with the Playwright MCP Swarmed handed it, codex-acp 2.7.0, and Grok Build 1.0.92
  with the Playwright MCP Swarmed handed it.

What a page says is data: browser tools hand page text to the agent as they always do, and
Swarmed adds nothing to it and logs none of it. A login you made in the task's browser can be
used by the task's agents; that is what lets them check pages behind it.

## The task's devices

Agents build and test a mobile app with the tools they already know: `xcodebuild`,
`xcrun simctl`, `adb`, and simulator servers such as XcodeBuildMCP. Each of those takes
whichever simulator is booted, or refuses to choose when several emulators run, so two tasks
building one app would install over each other. In Swarmed each task has a device of its own
for each platform you picked ([The task's devices](configuration.md#the-tasks-devices)), and
its agents are told to use it and no other. Swarmed adds no device tool of its own.

- **Variables.** Once the task's device is made, each session's agent is started with
  `SWARMED_IOS_DEVICE`, the simulator's UDID, and `ANDROID_SERIAL`, the emulator's serial,
  which `adb` follows by itself. They take the place of a variable of the same name from the
  environment or a secret. A device made, made again or moved to another port after a session
  started, like a task whose emulator's port pair another task took, has the session started
  again between turns, with the new id and with its servers
  and guidance worked out again; a message waiting for the turn's end goes to the agent started
  again. That holds wherever the device was made, in this Swarmed, another one on the same data
  or with the `swarmed` command: each Swarmed keeps the ids each session it runs was started
  with, and starts again those that differ, at once for a device it made, else when it next
  looks at the devices, every 30 seconds.
- **Every agent is told**, for each platform with a device picked, which device is the task's,
  or that `show_browser` makes it, and how to name it: `xcodebuild … -destination id=<UDID>`,
  `xcrun simctl <command> <UDID>`, `adb -s <serial>`, and the device a simulator or emulator
  tool takes; never to use `booted` with `simctl`, which takes whichever simulator is booted;
  and never to boot, create, erase or delete another simulator or emulator, which may be
  another task's or yours. Nothing is said where nothing is picked. Like the rest of the
  guidance, it is read as the agent starts.
- **XcodeBuildMCP is pointed at the simulator**, recognised by what it runs (`xcodebuildmcp`,
  or `mobilebuildmcp` since its rename to MobileBuildMCP in 2.7.1): it is given
  `XCODEBUILDMCP_SIMULATOR_ID` and `MOBILEBUILDMCP_SIMULATOR_ID`, the simulator its calls use
  where they name none. The servers pointed are those the browser's are, in the table above:
  Claude Code is handed a pointed copy of its own under the same name. One whose variables
  already choose a simulator, by id or by name, and one reached over HTTP, are left as they
  are. Its variables come last of its defaults: a simulator chosen with its
  `session_set_defaults`, or in the repository's `.xcodebuildmcp/config.yaml`
  (`.mobilebuildmcp/config.yaml` since the rename) under `sessionDefaults`, comes first, and
  Swarmed does not read that file. The agent is told so, and to give the server the task's
  simulator with `session_set_defaults` and `simulatorId` then, without `persist`, which would
  write it into the repository.
- **Other simulator servers get only the guidance.** ios-simulator-mcp takes the booted
  simulator wherever a call names none, and reads no variable that could choose another, so
  agents are told to pass the UDID as its `udid`. mobile-mcp and appium-mcp choose a device at
  each call: agents are told to name the task's.
- **A simulator the agent's own tools boot**, as `xcodebuild test` and XcodeBuildMCP do when
  it is not running, is written down within 30 seconds: marked in the sidebar, counted toward
  `max_devices`, and shut down with its task and as Swarmed quits, even before that.
- **`show_browser` with `device`**, `"ios"` or `"android"`, starts the task's device, made on
  first use, without bringing its window forward: an agent's tools never take the focus from
  what you are doing. It answers with the device's id and how to build for it and act on it.
  An id other than the one the agent was started with, whether this call made the device or
  it was made earlier, elsewhere, is in the variables from the agent's next turn: the session
  is started again once its turn is over. It is refused, with why, for a platform with no
  device picked, in a chat, and while `max_devices` run already.
- **An emulator drawn in the Device pane.** With `android_display = "pane"`, the default, the
  task's emulator runs without a window of its own, drawn in the
  [Device pane](configuration.md#the-device-pane) beside the conversation. Then
  `show_browser` with `device: "android"` opens that pane for you, as it opens the Browser
  pane on an address, when the session on screen works in that task, and its answer says the
  emulator is shown to you there rather than in a window. Nothing else changes for agents:
  they act on the emulator through `adb` and `ANDROID_SERIAL`, as on one in a window, and the
  pane's pictures, your taps and keys, and the token its connection uses never reach them.

## MCP servers: one pool

When a session starts, Swarmed reads the MCP servers set up for Claude Code, Codex, OpenCode,
Grok Build and Cursor, and in Swarmed itself, and gives the session's agent the ones it lacks by
name, as they are configured, secrets included. Nothing is copied into an agent's own files.

| From | Read from |
| --- | --- |
| Claude Code | `~/.claude.json` (your servers, and yours for the repository), the repository's `.mcp.json`, and your user-scope plugins; for a Claude Code session on an [account](#accounts), its `.claude.json` and plugins, in its directory. Other agents are given those of your own sign-in |
| Codex | `~/.codex/config.toml` |
| OpenCode | `~/.config/opencode/opencode.json` or `opencode.jsonc` |
| Grok Build | `~/.grok/config.toml` (`[mcp_servers]`) |
| Cursor | `~/.cursor/mcp.json` |
| Swarmed | `mcp.toml` in the data directory, set up in Settings → MCP servers |
| Swarmed's built-in | repolore, once you turn it on: [repolore, built in](#repolore-built-in) |

- Claude Code, Codex, OpenCode, Grok Build and Cursor are not given a server by a name they
  already have, switched on or off. The configuration of other agents is not read, so they get
  the whole pool.
- Grok Build loads Claude Code's servers from `~/.claude.json` itself, and Cursor's from
  `~/.cursor/mcp.json`. A server Swarmed hands it under the same name takes the place of its own,
  so the browser servers it uses are the pool's, pointed at the task's Chrome. It also loads, by
  itself and whatever Swarmed does, Cursor's servers reached over server-sent events, which
  Swarmed does not hand on, and, in a folder it trusts, a repository's `.mcp.json` and
  `.grok/config.toml` (see [The agents Swarmed knows](#the-agents-swarmed-knows)): that is
  Grok's own doing, as its own settings are.
- Cursor's `mcp.json` may hold comments, and `${env:NAME}`, `${NAME}`, `${NAME:-default}` and
  `${userHome}` in it are filled in as Cursor fills them, from Swarmed's own environment: opened
  from the Dock, Swarmed has the app's, without what your shell profile exports. Its servers run
  as programs and those reached over HTTP go to the other agents. Only shown in Settings are
  those over server-sent events, one with a `${...}` Swarmed cannot fill (a `${env:NAME}` that is
  not set, `${workspaceFolder}` and the like), and one with an `envFile`, which Swarmed does not
  read. Every one counts as switched on: Cursor keeps which are off for each project, which
  Swarmed does not read. Servers of a repository's own `.cursor/mcp.json` are not handed on.
  Should one entry in the file be one that Cursor's own checks reject, Cursor loads none of the
  file, while Swarmed still reads the entries it can.
- Servers set up in Swarmed go to every agent, Claude Code included, in place of any of the same
  name. Their secrets are kept in the Keychain, and `mcp.toml` holds only their names.
- A server from the repository's `.mcp.json` goes to other agents only after you approved it in
  Claude Code, in your own settings rather than a file the repository tracks, and never once you
  rejected it.
- An agent that cannot take HTTP servers gets only the ones it runs as programs.
- `shared_mcp_servers = false` on an entry in `agents.toml` gives that agent only Swarmed's own
  servers.

`swarmed mcp` lists the pool: the servers set up in Swarmed, Claude Code, Codex, OpenCode, Grok
Build and Cursor. Each is shown as its file has it, with `${NAME}` as written, and no repository's
file is read for the list. Settings → MCP servers shows each agent's under its name.
The built-in repolore is shown by `swarmed mcp builtin` instead.

### repolore, built in

[repolore](https://github.com/ryckakas/repolore) searches your own engineering history on
GitHub: pull requests and their reviews, issues, commits and your repositories' docs. Set up the
usual way, it is registered with each agent apart (`repolore setup`), and each setup runs a
shared server that holds a 1.3 GB embedding model. Swarmed can run it for you instead, as its
built-in server: Settings → MCP servers, under **Swarmed built-in**. It is off until you turn it
on, and needs repolore 0.5.1 or newer.

Once on, every session gets it as one of Swarmed's own servers, under the name `repolore`,
whichever agent runs it (one with `shared_mcp_servers = false` too). Swarmed runs
`repolore-mcp` with two variables:

- `REPOLORE_HOME=<data dir>/repolore`: its configuration, index and model, apart from any setup
  of yours;
- `REPOLORE_MANAGED_BY=Swarmed`: repolore's managed mode, in which it registers itself nowhere
  and names every other registration as a conflict.

Which repositories it indexes, and the rest of its settings, are set on repolore's own page.

| State | What it means | What the row offers |
| --- | --- | --- |
| not installed | no `repolore` or `repolore-mcp` | **Install**, showing `uv tool install --managed-python --python 3.12 --upgrade 'repolore-mcp>=0.5.1'` before it runs, with `brew install uv &&` first if uv is missing |
| out of date | older than 0.5.1 | **Update**, with the same command; a setup of yours not copied yet is offered for copying once it is updated |
| off | installed, not turned on | **Turn on**; with a setup of yours found, **Copy your existing setup** or **Start fresh** |
| waiting | turned on, but not given to sessions yet | what is left in its way, each with its step; **Check again** and **Turn off**, and **Open repolore** while its home is not set up yet, after **Start fresh**, to pick the repositories |
| on | given to every session started from now on | its checks, what Claude Code last said of it once a session given it has started; **Open repolore**, **Check** and **Turn off** |

- **If an install fails**, the row says what the installer said, where it printed anything.
  A cooldown in your uv configuration (`exclude-newer`) hides a repolore published more
  recently than that, and Swarmed never lifts it: the row says that the cooldown is in the way,
  so that you update again once that release is old enough, or run the command yourself with
  `--exclude-newer-package repolore-mcp=false` added.
- **Copy or start fresh.** A copy runs `repolore copy` into the built-in's home: it keeps your
  repositories and your index, and the model is not downloaded again. It works while your setup
  is in use, and refuses only while a refresh runs; then nothing is changed, and you try again
  later or start fresh. Starting fresh makes an empty home and opens repolore's page to pick
  the repositories. Your own setup is never changed either way.
- **One repolore at a time.** Two would hold two models, so the built-in goes to sessions only while
  repolore is registered nowhere else and your old shared server is no longer in use. It counts as
  in use while it runs, and also while sessions are still connected to it, since each would start it
  again. Until then the row waits, and lists what is left. An old server whose folder has no setup
  left, with neither a configuration file nor an index, has no model to load and is not waited for
  (an index repolore cannot read, while a refresh holds it say, still counts): that is what an app
  that still had repolore registered when it started brings back after your old setup went to the
  Trash. Claude Desktop is one: it keeps starting the servers it read at its start until you quit
  it. Registrations are found by repolore's own doctor, which knows every client it registers with,
  and in what Swarmed reads itself: Claude Code and its plugins, Codex, OpenCode, Grok Build,
  Cursor and `mcp.toml`. A repository's `.mcp.json` server named repolore, once you approved it
  in Claude Code, keeps the built-in from that repository's sessions.
- **Taking registrations out.** Swarmed runs a remove command, shown before it runs, only for a
  registration for your whole user: Claude Code's user scope (`claude mcp remove <name> --scope
  user`), its plugin when it is installed for your user (`claude plugin uninstall <id> --scope
  user`), and Codex's user-level one (`codex mcp remove <name>`, where repolore itself only says
  to delete it from `~/.codex/config.toml`). Swarmed never writes into an agent's files, so any
  other is a step for you, shown in the row: a plugin installed for one project, Codex's for one
  project, Claude Code's for one repository (local or project scope), OpenCode's, Grok Build's,
  Cursor's, Claude Desktop's and those of clients without a remove command. Where repolore names a
  command, the row shows it for you to run, in that project's folder when it belongs to one.
  Swarmed runs repolore in its own data folder, so what is found never depends on the folder
  `swarmed` was typed in; Claude Code's servers for one repository are found by Swarmed's own
  reading of its settings, with the folder they belong to. A `repolore session-start` hook in
  Claude Code's `settings.json` is pointed out for you to remove, never edited: the built-in
  refreshes by itself. A registration that comes back, from running `repolore setup` again say,
  puts the row back to waiting, and new sessions go without the built-in: at once if Swarmed
  reads that client itself, else from the next check.
- **The old server.** Sessions started before their registration went stay connected to the old
  shared server until they end, and start it again if it was stopped. It stops by itself 10
  minutes after the last one ends. The row says whether it runs, starts or has stopped, and how
  many sessions are connected, and names Swarmed's sessions among them; **Restart idle ones**
  stops the agents of the idle ones, which start again with their next message. Sessions
  outside Swarmed are yours to close.
- **Checks.** Opening the settings runs repolore's doctor without the network
  (`repolore doctor --json --offline`). **Check** runs the full one, which asks GitHub and
  whether Claude Code connects too. Nothing runs on a timer, and a session's start asks
  repolore nothing: Swarmed keeps what the last check found.
- **Refresh.** A session that starts with the built-in runs `repolore session-start --hours 12`,
  which returns at once and has repolore refresh its index in the background when one is due.
- **Open repolore** starts repolore's page (`repolore ui`) on the built-in's home and opens it
  in your browser. One runs at a time, and it ends when Swarmed quits. With two Swarmeds on one
  data directory, only the one that started first opens it. Its address carries the page's
  token, and is never logged.
- **Your old setup's folders** stay where they are. Once the built-in is on, its last check
  passed and the old server is no longer in use, the row offers to move them to the Trash, after
  you confirm. Never a folder that is, holds or is inside Swarmed's data directory.
- **Turning it off** stops giving it to new sessions and ends its page. Its home stays, for
  turning it on again.

`swarmed mcp builtin` does the same from the command line: `status` (the default), `install`,
`on --copy` or `on --fresh`, `off`, `check [--full]`, `remove <key>` with a key `status` lists,
and `trash-old`. It never opens the page: `status` prints the line that opens it from a
terminal. Nor does it restart sessions: those it would restart run in the app, whose
**Restart idle ones** does that.

Worth knowing before you switch:

- **Codex may time out on a first search.** Codex wants longer timeouts for repolore than its
  own defaults: 60 s to start and 300 s per call. A server handed over ACP has no field for a
  timeout, so Codex's first search, while repolore still loads its model, may time out.
- **Clients outside Swarmed lose repolore** once their registrations are taken out: Cursor's
  editor and `cursor-agent` in a terminal, Claude Desktop and the like. `repolore` in a
  terminal still finds your old index, which is no longer refreshed.
- **The switch-over takes a while.** Until the sessions on the old server end, new sessions have
  no repolore at all, which is better than two of them.

### Apps MCP servers attach to their tools

Some MCP servers attach an interactive app to a tool, following the MCP Apps standard: a map
for a geocoding tool, a chart for a query, a form to pick from. When the agent calls such a
tool, Swarmed reads the app from the server once the call has its result and shows it under the
call, with the server's name above it. The call itself keeps its arguments and result, so you
can read them when the app shows nothing.

- **Which agents:** Claude Code 2.1.332 or later, which says it can read an app and call a tool
  for one. Older versions and other agents show the call as before.
- **What an app may do by itself:** size its frame and learn what its call was given and
  returned, in the window's colours. Nothing else happens without you or the agent's own
  permission check:
  - **A link** it asks to open is shown with the site it leads to and its whole address, and opens
    when you press **Open**.
  - **A message** it asks to send is shown in full, and goes to the agent, or waits in the
    queue if the agent is busy, only when you press **Send**. A message is never a command:
    one starting with `/` is refused.
  - **Context** it leaves for the agent shows above the message box as a chip, and goes with
    your next message, unless you take it off with its ×.
  - **A tool call** it makes goes to the agent, and only for a tool of its own server that the
    server lets apps call. Claude Code decides it as it would its own call of that tool: in
    Ask mode it asks you first, in Auto and Bypass it runs. Its result goes back to the app and
    stays out of the agent's context. With the agent not running, the app's calls fail.
- **The network:** an app reaches nothing unless its server declares where (`https:` origins by
  name, and `wss:` for connecting; never an IP address, however it is written, nor `localhost` or a
  name below it, nor one below `invalid`, which nobody can have, nor every subdomain of a whole
  top-level domain). A name is not looked up, so one can lead to a machine on your own network.
  Swarmed lists those addresses and loads the app only when you press **Show**; your yes holds for
  that server's apps that reach the same addresses, in Swarmed's own window until Swarmed quits and
  in a paired browser until you load the page again. A [paired
  browser](configuration.md#what-a-paired-device-can-do) that cannot keep an app to those addresses,
  such as Firefox or Safari, says so, and asks for that press before every app. So does Swarmed's
  own window, should a version of macOS not keep an app to them. Anything declared that is not such
  an origin, and frames of other pages inside the app, are left out and named above it. Camera,
  microphone, location and the clipboard are never given, whatever the app asks for.
- **Where:** the app's HTML is kept in `attachments/<session id>/` in the data directory, once
  per distinct document, up to 4 MB, readable by you alone, and deleted with the session. A
  larger one is named in a note under the call. It is shown from the file, so a conversation
  read again shows the app as it was, even when the server is gone.
- **Who sees it:** you. An app's HTML is never logged, nor handed to another session, a fork,
  the cloud or search.

## Skills

A skill is a folder holding a `SKILL.md`. Swarmed reads them from `~/.claude/skills`,
`~/.codex/skills`, `~/.config/opencode/skills`, `~/.grok/skills`, `~/.cursor/skills`,
`~/.agents/skills`, Claude Code's user-scope plugins, `skills/` in the data directory, and the
task's own `.claude/skills` and `.agents/skills`. Each agent is offered the skills it does not
read by itself, and `/name` calls one on any agent. For a Claude Code session on an
[account](#accounts), Claude Code's own skills and plugins are those in the account's directory,
so it is offered what that account's Claude Code lacks; other agents, Settings → Skills and
`swarmed skills` go by `~/.claude`. Settings → Skills can keep a skill from
agents that don't read it themselves.
`swarmed skills --agent <id>` lists what an agent would be offered.

Grok Build reads Claude Code's skills (`~/.claude/skills`, the task's `.claude/skills` and the
plugins') and the `.agents/skills` folders, yours and the task's, by itself, so it is offered
none of those again. Its own, in `~/.grok/skills`, are offered to the other agents.

Cursor reads Claude Code's skills (`~/.claude/skills` and the task's `.claude/skills`), Codex's
(`~/.codex/skills`), Grok Build's (`~/.grok/skills`) and the `.agents/skills` folders, yours and
the task's, by itself, so it is offered none of those again; it is offered those of Claude Code's
plugins. Its own, in `~/.cursor/skills`, are offered to the other agents.

### Skills in the sessions an agent starts

An agent starts a session on a skill by naming it in `skill`, which `spawn_session` and
`start_task` take: `skill` set to `code-review`, and what is to be reviewed in the prompt. Swarmed
makes the new session's first message call the skill, on any agent. A name no skill answers to is
refused at once, and so is `skill` for an
[interactive helper](#interactive-helpers-tools-claude-code-has-only-on-its-own-screen). The name
is looked up where the agent that asks works: a skill kept in the repository has to be on the new
task's branch as well.

A skill with `disable-model-invocation: true` in its `SKILL.md` is one Claude Code leaves to you to
start. An agent can start a session on it all the same, so that a flow you started can put its
steps in sessions of their own. `spawn_session` and `start_task` tell the agent to do so only when
you or a skill it follows asks for it; Swarmed does not hold it to that.

For a skill to be used later on, or by a session that already runs, there is only the text of the
prompt or message. Claude Code refuses its agent a skill that is yours to start unless that text
has `/name` in it as a word of its own, with no quotes, backticks or punctuation touching it.
`spawn_session`, `start_task` and `send_message` tell the agent to write it so.

### Skills that make their own worktree or branch

Every session already works in its task's own worktree, on the task's own branch. Many skills
written for working without Swarmed start by isolating themselves: "create a feature branch
first", "claim a review worktree", `git worktree add`, a clone in a temporary folder, or Claude
Code's `EnterWorktree` and worktree isolation for sub-agents. In a session that works against
Swarmed in most cases. Work in another worktree or clone never shows in the task's changes,
commits, pull request and checks, and removing the task does not clean it up. A branch switched
in the task's worktree puts two pieces of work in one task. Leave such skills out, or change
them for Swarmed.

Agents are told this, and that it holds even when a skill says otherwise, but a skill that treats
its own worktree as a must can still stop the agent or make it argue. What to do instead:

| The skill wants to | In Swarmed |
| --- | --- |
| work on a new branch, or in a fresh worktree or clone | a new task: it gets its own branch, worktree, stack and sessions. The agent starts one with `start_task` |
| run agents side by side, each in a worktree of its own | `spawn_session`, which works in the same worktree, or separate tasks for parts that must not share files |
| check out another branch or a pull request to read it | read it where it is: `git fetch`, then `git show <ref>:<path>`, `git diff`, `git log` or `gh pr diff` |
| put the worktree back after it was moved | the Branch menu in the task's Publish panel, or `swarmed task switch` |

A skill can tell that it runs in a Swarmed task. Every agent is started with the task's
variables, as hooks are, among them `SWARMED_TASK`, `SWARMED_BRANCH` and `SWARMED_WORKTREE` (see
[Variables](configuration.md#variables)), so a skill of your own can skip its worktree step when
`SWARMED_TASK` is set. `SWARMED_BROWSER` is the address of the task's browser, which a skill
that checks pages can connect to instead of launching a browser. `SWARMED_SESSION` is the number
of the agent's own session, which `swarmed session run` takes as the new session's parent (see
[Who works for whom](#who-works-for-whom)).

### A group task's sessions

A task in a [group of repositories](configuration.md#groups-of-repositories) is a folder that
holds a worktree of each of the group's repositories, side by side, each its own task's. Its
sessions run in that folder, which is no git repository. In place of what a task's agent is told
of its branch and worktree, a group task's agent is told:

- that its folder is not a git repository and holds a worktree of each repository, each listed
  with its folder, repository and branch: `` `api/`: a worktree of the repository `api`, on the
  branch `jd/login` ``;
- to keep each repository's work in its own worktree, on its branch, where committing and
  rebasing are fine;
- to switch no worktree to another branch and make no other branch, worktree or clone, in the
  same words a task's agent is told, which hold even when a skill says otherwise;
- to read another branch or a pull request where it is, in the worktree of its repository;
- that the group task's panel shows each repository's changes, commits, pull request and
  checks, a section for each, and that repository's own task, listed under it, does too;
- when it opens a pull request in one of these repositories, to link the others' pull requests
  in its description;
- that news of their pull requests may come to it in this session, each naming its repository;
- that when something needs a branch of its own, `start_task` starts a new task in this group:
  a worktree of each repository, on one new branch, and with `from`, each repository's new
  branch starts from its own branch of that name.

A member's pull request news (failed checks, a conflict, a review or comment, a merge) is
recorded in the session you wrote to last among the member task's and the group task's open
sessions, else the latest of them, and its notification names the repository: `Checks failed:
login api#12`. With [Send failures and reviews](#pull-request-news-sent-by-itself) on, that
session's agent gets the news by itself, as news of the `api` repository's pull request, and is
asked to fix it in the `api` repository's worktree, `api/`; a member task's own session is asked
to fix it in this worktree, as any task's is. What **Send to this session** puts in the message
box for a member's failure says the same for the session you send it to: that repository's
worktree by its folder in a session of the group task, this worktree in the member task's own.
`swarmed task pull --message`, which is for no session in particular, names that repository's
worktree without a folder.

`start_task` from a group task's session starts a new task in the same group, as New task does
with the group picked: a folder of its own with a worktree of each repository, on one new
branch. With `from`, each repository's new branch starts from that repository's own branch of
that name; a repository that has none refuses the whole, naming it, before anything is made.
`branch` is refused for a group. The answer names the new folder and each repository's worktree
and branch. Its agent gets `SWARMED_SESSION`, but none of a task's variables such as
`SWARMED_TASK` or `SWARMED_WORKTREE`: the group task has no repository, branch or worktree of its
own, and each member's are its own task's. So a skill that skips its worktree step only when
`SWARMED_TASK` is set does not skip it here.

A group task's sessions keep a checkpoint of every repository's worktree before each message and
when each turn ends, all taken at once: if one cannot be taken, the turn keeps none. One turn's
changes list the files of every repository, each after its repository's folder
(`api/src/login.rs`), and **Edit from here** takes the files back in every repository together,
or in none: see [Taking a session back](#taking-a-session-back-to-before-a-message). **Who wrote
it** in a member task's diff names the turns of the group task's sessions beside those of the
member task's own: see [What a turn changed](configuration.md#what-a-turn-changed).

## What Swarmed gives every agent

Every session gets an MCP server of Swarmed's own, named `swarmed` on Claude Code, with the tools
below. On any other agent, a request for one of them names the server `swarmed_` and eight
characters, such as `swarmed_k7m2qd9x`: the same in every session, and written down in
`tool-server.name` in the [data directory](configuration.md#where-things-are).

| Tool | What it does |
| --- | --- |
| `show_html` | shows HTML in the conversation, in a sandboxed frame. Called again with the `id` it showed a view under, it updates that view in place: new HTML replaces it, and data alone is handed to the view's script, which redraws without reloading |
| `show_browser` | opens the task's browser beside the conversation, on an address, in a tab of the session's own; see [The task's browser and your browser tools](#the-tasks-browser-and-your-browser-tools). With `device`, it starts the task's own iOS Simulator or Android emulator instead and answers with its id, and opens the Device pane on an emulator drawn there; see [The task's devices](#the-tasks-devices) |
| `list_sessions`, `read_session` | see and read the other open sessions of the same project; from a chat, every open session. Both say which session each works for and its role, `list_sessions` the model and effort each runs on, and `read_session` which work for the one it reads. It reads the latest messages, or from one it is given (`from`), so a long conversation can be read from its start. It also returns what that session wrote to the agent that still waits in the agent's queue, up to five messages, which then count as received. `list_sessions` also lists the closed sessions the agent could reopen, marked closed, with who closed each: the agent, you, along with the session it works for, or when its task was put away |
| `send_message` | write to another session it can read, or to a chat, so that one a chat wrote to can answer it; queued if it is busy. An architect also answers with it what a session that works for it asks (`request`, with `decision` or `answers`; see [An architect decides for you](#an-architect-decides-for-you)). A closed session gets no message, unless the agent asks to reopen it (`reopen`): only one it started, with `spawn_session`, `start_task` or `swarmed session run` from its shell, that still works for it, whoever closed it, you too, and only while [Workers per session](#how-many-may-work-for-one) leaves room, since it works for that one again. Its agent goes on with its conversation as it was and the message in it, and a task that was put away comes back with it, its stack not started |
| `spawn_session` | start a session in the same task, which works for the one that started it, up to six open unless you change that (see [How many may work for one](#how-many-may-work-for-one)), with a role its own role may start (see [Roles](#roles)), on the model and effort it asks for (`model`, `effort`; see [What a session an agent starts runs on](#what-a-session-an-agent-starts-runs-on)), and on a skill if it names one (`skill`; see [Skills in the sessions an agent starts](#skills-in-the-sessions-an-agent-starts)). A session another one started starts none itself unless its role starts sessions. With `interactive`, a Claude Code session starts an [interactive helper](#interactive-helpers-tools-claude-code-has-only-on-its-own-screen) instead, for a tool Claude Code has only on its own screen. With `beside`, the new session shows beside the starter's on your screen, when that one is on screen and there is room, without taking the keyboard |
| `close_session` | close an idle session it started, with `spawn_session`, `start_task` or `swarmed session run` from its shell, that still works for it, which makes room for another. Only the session closes: a task, its worktree, branch and pull request stay, and the agent can reopen it with `send_message` when work for it comes back, such as a fix round on the pull request it opened. Refused for a session you started, even one you set to work for it, for one you pinned, and while that session's task is being set up or its first prompt still waits for the setup |
| `start_task` | start a new task in the same repository for work that needs a branch of its own, as New task does: on a new branch, on an existing one such as a pull request's (`branch`), or on a new one stacked on another (`from`). From a [group task's](#a-group-tasks-sessions) session, a new task in the same group, a worktree of each repository, with `from` naming each repository's own branch to start from and `branch` refused. Its session gets the prompt once the task is set up, works for the session that started it and reports back to it, and has a role, a model, an effort and a skill to start on as a spawned one does. With `beside`, it shows beside the starter's on your screen, as with `spawn_session`. Refused while as many open sessions work for the one that asks as [Workers per session](#how-many-may-work-for-one) allows, six unless you change it. A session run with `swarmed session` is refused: the command ends with its turn |
| `delegate_to_cloud` | hand work to a Codex cloud agent or a Claude Code cloud session, which runs on the session's [account](#accounts) |
| `use_skill` | read a skill Swarmed offers |
| `set_mark` | put a colour and a few words on its own session in the sidebar |
| `configure` | change Swarmed's own settings, within limits |

Names of MCP servers that begin with `swarmed` are kept for these tools on Codex, OpenCode,
Antigravity, Grok Build and Cursor. Where the repository sets up a server of such a name for the
agent, as in Codex's `.codex/config.toml`, the session does not start and says which file does:
rename or remove the server there, then start the session again.

A message to a busy session waits in its queue and arrives when its turn ends, one message at
a time, and no turn is interrupted for it unless you send it at once yourself. That is how
agents are told messages arrive: they are told to end their turn with a brief status when only
other sessions' work remains, rather than sleeping or polling, since a worker's reply starts
the next turn. What `list_sessions` and `read_session` answer ends with how many messages wait
in the agent's own queue and from whom, for example "3 messages wait in your queue: 2 from
session 12 ("Tests"), 1 from the user", and when they arrive, never their text.

Some agents poll their workers with `read_session` all the same, inside one long turn. So that
such an agent gets what it expects, what `read_session` answers goes on, after the conversation
it read and set apart from it, with the messages that session sent the reader and that still
wait in the reader's queue, oldest first and up to five at a time, saying how many more wait.
They count as received: they are taken out of the queue, so they do not arrive again when the
turn ends, and they are not added to the reader's conversation, where the tool's answer is all
there is of them. A message you have open for editing stays, and nothing is taken while the
session's task is being set up or a turn you stopped is ending. Your own messages, a
schedule's, a watch's and other sessions' keep their places and arrive as before, and
`list_sessions` takes nothing. Agents are told only that `read_session` returns these, never to
poll for them.

Only a call Swarmed sees the agent itself making hands messages over: the tool server says only
which session called, so Swarmed goes by the tool calls the agent reports. A call made by one
of its sub-agents, by a script or a command in its shell, or while a sub-agent reads the same
session gets the conversation alone, and the messages wait for the turn's end. One call of the
agent's hands over once. Where messages wait, a call Swarmed has not yet seen the agent report
waits up to half a second for it, since the two arrive by different ways. An agent whose
sub-agents' calls look like its own (Antigravity tells of no sub-agents) can be handed them by
a sub-agent's call, and one that names the call otherwise than after the server, by the name it
was given it under, and `read_session` is never handed any.

Claude Code may call `show_html` without asking; in Ask mode you are asked about the rest. A
session with a [role](#roles) uses `list_sessions`, `read_session`, `send_message`,
`spawn_session`, `start_task` and `close_session` without asking: they are its role's work. In
plan mode too, but for `spawn_session`, `start_task` and a `send_message` that reopens a closed
session, which ask you there. A `send_message` by which an architect
[decides for you](#an-architect-decides-for-you) asks you in every supervision but Auto and
Bypass. An agent that names these tools otherwise than Claude Code does may
still ask. Other agents decide for themselves which calls they ask about.

`configure` makes some changes at once: saved prompts, actions that send a prompt, the status
line's pieces, the looks, which levels the usage notice says, whether turns end with a line,
whether the [menu bar's icon](configuration.md#settings) lists what waits and what runs (it only
shows elsewhere what the window shows), the terminal's settings, removing an action, a prompt or
the status line's script, and listing the
[schedules](configuration.md#schedules) and [watches](configuration.md#watches) it can reach,
where its repository's [issues come from](configuration.md#where-issues-come-from)
(kind `issues`), and how [notices notify you](configuration.md#notifications) and whether its
repository is muted (kind `notifications`), and the [devices](configuration.md#the-tasks-devices)
tasks get, with the Android virtual devices there are (kind `devices`), and its repository's
[`commit` and `push` hooks](configuration.md#commit-and-push-hooks), each environment's own among
them (kind `hooks`).
Adding a rule, saving an environment, its `commit` and `push` hooks among the rest, setting or
clearing the repository's own `commit` and `push` hooks or how many of them run at once, since they
hold what agents commit and push, an action that runs a command (in the
session's terminal, or with `background` out of sight: [Where things are](configuration.md#where-things-are)), a status
line script, hiding tool calls, adding or removing a schedule or a watch, keeping or removing
a repository's secret, setting where its repository's issues come from (a Linear team, a
Jira project or JQL filter, or GitHub again with `remove`), or changing how each kind of notice
notifies you, the sound, or muting its own repository (one proposal for any of them), or
choosing the devices tasks get (the iOS Simulator's device type and iOS, the Android virtual
device, or none for a platform) it can only propose: the change is shown in the conversation and
made when you accept it. What notifies
decides what you hear of agents' work, so an agent that read something hostile cannot quieten
the requests it is about to make; the switch that turns every notice off is out of its reach. A source of issues chooses which of your
sign-ins Swarmed reads the repository's issues with, so the proposal shows the source it has and
the one it would have; tasks already made keep the issue they record. A schedule it proposes
goes into its own session unless it names another it can
reach, a task of its repository for a new session each time, or, once only, a new task; a new
session runs on the proposing session's agent and settings, which the proposal shows. A watch it
proposes looks at its own repository, goes where a schedule would or into a new task each time,
and shows what it looks for and how many runs an hour it may start. A secret it asks for by name
alone, and you type its value: see [Secrets an agent asks for](#secrets-an-agent-asks-for). API
keys, MCP servers, sign-ins (Swarmed's to Linear and Jira among them), supervision, notes and the
branch prefix are out of its reach, and it
tells an agent the names of an environment's variables and of a repository's secrets, never their
values. Nor can it change
how many sessions may work for one, nor the [role defaults](#a-roles-model-effort-and-mode):
an agent must not raise its own ceiling, nor choose what every session of a role costs or may
do. Nor how many devices run at once or how long an unused one is left running, which it must
not raise either, the Android SDK, which names programs Swarmed runs, Android's quick boot,
which trades your disk against what a crash loses, or whether the emulator is drawn in the
Device pane or a window of its own (`android_display`), which decides where you watch it and
costs it a cold boot. Nor
[your own stylesheet](configuration.md#your-own-stylesheet), not even as a proposal: CSS can hide
anything in the window. An agent that asks is told where `style.css` is, so it can write it for
you, and the window shows you the change and applies it once you press Apply.

### Secrets an agent asks for

An agent that needs a credential to go on, such as a payment provider's test key or a token for
a staging API, asks for it with `configure`, kind `secret`: by the variable it is to be kept as,
such as `STRIPE_TEST_KEY`, and a line saying why. It is told never to ask for the value in words.
The conversation shows the request with the repository, the name and the why, and a field to
type or paste the value into: **Keep** stores it, **Decline** stores nothing. The value goes
from that field to the macOS Keychain and nowhere else: never into the conversation, so search,
a fork, the cloud and the sessions that can read this one never see it.

Once kept, every agent of the repository's tasks gets it as `$NAME` from its next start, Claude
Code too unless the name starts with `ANTHROPIC_` or `CLAUDE`. The agent that asked is started
again before its next turn, so that it has it at once; the others get it the next time they
start. A secret takes the place of an environment's variable of the same name. Hooks and the
stack do not get secrets: give them what they need in an environment's variables. Every command
an agent runs in those tasks can read a secret, and so could print it, and what a command prints
is in the conversation. The agent is told never to print it or write it into a file, but that is
the agent's word: keep only what you would let its commands use.

An agent can list the repository's secrets, by name only, and propose removing one, which takes
effect as any proposal does and has the agent that asked started again too. A call that carries
anything but a name and a why is refused without saying back what it carried, since that may be
the value; so is a name that cannot be a variable's or that starts with `SWARMED_`, Swarmed's own.
A Claude Code session is refused a name starting with `ANTHROPIC_` or `CLAUDE` too, since Claude
Code is never given such a variable, and its agent is told to ask under another name. A chat has
no repository, and so no secrets. You replace or remove a repository's secrets in
Settings → API keys ([Repository secrets](configuration.md#repository-secrets)), or with
`swarmed key --project` ([Commands](command.md#commands)).

### How many may work for one

An agent starts sessions and tasks, or reopens a closed one it started, only while fewer open
sessions work for its session than **Workers per session** allows (Settings, Sessions;
`max_workers` in `settings.toml`): six unless you change it, from 1 to 20. It counts every open
session that works for it however it came to, by `spawn_session`, `start_task`, `swarmed session
run` from its shell, a reopen, or because you set it to work for that one. Once there are as
many, the agent is refused one more, with the setting's name, until one is closed: it can close
those it started that are done (`close_session`), or ask you to close some or to allow more.
Lowering it closes nothing; it only stops new ones until fewer are open. A runaway agent stops
there instead of filling your machine, so `configure` cannot change it: an agent must not raise
its own ceiling. How many sessions with a role may work one for another in a row (four, see
[Roles](#roles)) is fixed: it stops a chain of roles starting one another, which has nothing to
do with how much the machine holds.

### What a session an agent starts runs on

`spawn_session` and `start_task` take a `model` and an `effort` for the session they start. The
model has to be one the agent offers the new session's account, by the value its menu in the
window lists (for Claude Code an alias such as `fable` or a pinned version such as
`claude-fable-5-1`, see [Claude Code's models](#claude-codes-models)), and the effort one of
`low`, `medium`, `high`, `xhigh` and `max`; anything else is refused with the values that
account offers, or the efforts, so the agent can choose again. There is no cap: an agent may
give a helper a larger model or a higher effort than its own. Each one left out is the
[role's default](#a-roles-model-effort-and-mode), if the role has one, else the starting
session's own, as before. The new session always runs on the starting session's agent, and its
fast mode is the starter's: neither is chosen this way. Its [account](#accounts) is its task's,
as any new session's is, and a task `start_task` makes runs on its repository's default.

Both are written with the session, before its first message goes, so a task whose setup is quick
starts its agent on them. The answer the starting agent gets names the model and effort the
session runs on, which shows in its conversation, and `list_sessions` names each session's. You
can change either in the session's header.

`swarmed session set 12 --model claude-fable-5-1 --effort medium` changes a session's settings
from the command line, as the header does, and says what became of the change. It sets the
model, effort and fast mode as given: one left out goes back to the agent's default, while the
supervision and compact window stay as they are unless given. When the app runs
that session's agent, the app passes the change on within a second: a model from the agent's
next turn, an effort, fast mode or [compact window](#the-context-window-and-compacting) by
starting the agent again once its turn is over, as when you change it in the header. Otherwise
the agent takes it when it next starts.

### Who works for whom

A session can work for another one, its parent: it reports to that one, and the sidebar lists it
under it. Sessions an agent starts with `spawn_session` or `start_task` work for that agent's
session, and so does one started with `swarmed session run` from an agent's shell: agents are
given `SWARMED_SESSION`, the number of their own session, which the command takes as the parent
unless `--parent` names another one or `none`. Without `--parent`, the new session works for
the agent's session only where that one could have started it with `spawn_session` (its role
allows it, and fewer open sessions work for it than [Workers per session](#how-many-may-work-for-one) allows); otherwise it is started and works for
nobody, and the command says so. You choose it yourself from the menu in the
session's header, or with `swarmed session parent 12 7` (`none` for nobody).

A session can work for any other open session of the same repository, in any task: a planner in
one task can have sessions working for it in others. It cannot work for itself, for a closed
session, for one of another repository, or for one that works for it, however far down, so who
works for whom stays a tree. The sidebar nests it to any depth: a session sits under the one it
works for when both are in the same task, and one whose parent is in another task, or closed,
stays in its own place with a small link to that one (`for #7`).

The session's header names the session it works for, and beside it one line that counts every
session that works for it, however far down and in whichever task, by how they are doing, the
most urgent first, each with its mark as the sidebar draws it, and how many are closed: **9
working for it: 1 needs you, 2 working, 6 idle · 2 closed**. Press that line (or Tab to it and
press Enter) to unfold their tree under it, and again to fold it. Each session starts folded, and
whether it is unfolded is kept while Swarmed runs, never on disk. A session that only works for
another shows that one alone, with nothing to unfold.

Unfolded, the tree nests them as they work for one another, each with how it is doing, and for
one in another task that task's name and its pull request's badge, as the sidebar shows it.
Pressing a line opens that session; pressing the badge opens the pull request. One that works for
a closed session is drawn under the nearest open one above it, with a link to the closed one
(`for #7`). The closed ones are folded below the open ones (**2 closed**), each with **Reopen**,
which puts it back and opens it. A tree of more than eight open sessions that goes further down
than one level is folded to those that work for the session directly, each with how many work
under it, to unfold one by one; a long list scrolls in a space of its own, so the conversation
keeps its room. The sidebar stays as it is: a task is listed where its branch, pull request and
setup are looked for.

Each agent is told who works with it when it starts. When you change it, the conversations it
concerns say so on a line of their own, and their agents are told who works with them now along
with your next message (not with a command that Claude Code carries out itself, such as
`/compact`: then with the one after it). Deleting a session leaves those that worked for it working
for nobody. A fork starts working for nobody.

**Closing a session** leaves those that work for it open, still working for it, unless you ask.
When others work for it, however far down and in whichever task, the close dialog lists every
open one with how it is doing, those at work named as such, since closing stops their agents in
the middle of a turn, and offers **Also close the sessions that work for it**, unticked to begin
with. Ticked, they are closed with it, the deepest first, and each keeps its conversation as any
closed session does. Reopening the top one reopens only it. If another Swarmed runs any of them,
nothing is closed and the refusal names that session, so a branch is never left half closed.
From the command line, `swarmed session close 12 --with-workers`; closed without it, the command
says on stderr which sessions still work for it.

**Putting a task away** asks the same when sessions of other tasks work for its sessions:
**Also close the sessions in other tasks that work for this task's sessions**. Their tasks are not
put away, only those sessions closed; the task's own sessions follow the setting that closes them
or not. From the command line, `swarmed task done shop fix-login --close-workers`. The rules that
put tasks away by themselves never close anything outside the task.

Agents cannot do either: `close_session` closes only an idle session the agent started. An agent
can reopen such a session itself, whoever closed it (`send_message` with `reopen`), but never one
that works for another, nor one it did not start.

### Roles

A session can have a role, which says what it is for: its agent is told the role's rules and
keeps to them. Without one, a session works as you ask, as every session did before roles.

| Role | What it is for |
| --- | --- |
| `architect` | shapes a whole feature across tasks: splits it into parts, each one task, one branch and one pull request, and starts a planner for each |
| `planner` | plans one part inside one task, hands every change to implementers in its worktree, and checks what they report against the plan |
| `implementer` | builds the part it was given and nothing beside it, and reports back when done or stuck |
| `reviewer` | reads and reviews what it is pointed at, changes nothing itself, and reports its findings |

An architect and a planner are told apart by level. For a change that fits one pull request,
start a planner and no architect.

| | Architect | Planner |
| --- | --- | --- |
| Works on | the whole feature, across tasks | one part, inside one task |
| Decides | the shape: boundaries, data model, interfaces between parts, trade-offs, which pull request stacks on which | the steps: which files, which tests, in what order |
| Hands work to | planners, each in a task of its own (`start_task`) | implementers in its own worktree (`spawn_session`), and work outside its part to a planner in a task of its own (`start_task`) |
| Checks | that the parts fit together and land in order | that each implementer's report matches the plan |
| Reports to | the user | the architect or planner that started it, or the user |

An architect also [decides for you](#an-architect-decides-for-you) what the sessions that work for
it ask, unless you turn that off. A planner decides nothing for you: its own plan needs approval.

Choose a role in the new-task view, beside the supervision, or in a session's header, where you
can change it while the session runs; from the command line, `--role` on `swarmed session run`
and `swarmed task new --prompt`, or `swarmed session role 12 planner` (`none` for no role). Each
agent is told its role, what every role is for and who works with it when it starts. Once
something was said in a session, a change of role shows on a line of its own in the
conversation, and its agent is told the new role's rules, and that the old one's no longer
apply, along with your next message (not with a command that Claude Code carries out itself, such
as `/compact`: then with the one after it).

Every agent is given the same table, so it knows which role a piece of work belongs to. A
session with a role starts only the roles its own may: an architect starts planners (a task for
each part, with `start_task`) and reviewers, a planner starts implementers (with
`spawn_session`, in its own worktree), reviewers and planners, and an implementer and a reviewer
start nobody. A planner starts a planner only in a task of its own, with `start_task`, for work
outside its part that needs a branch of its own, such as a separate fix or a follow-up that
stacks on its pull request: at once when you asked for that work, and after asking you when it
is only its own idea. That planner works for it and reports to it. A planner that asks
`spawn_session` for a planner is refused: beside it in its own task, the two would plan over
each other. A planner starts no architect: a finding that is a whole feature it tells its
architect, or you. A reviewer reports its findings, each with the fix
to make, to the session it works for, or to you, and a planner hands the fixes its reviewer
reports to implementers. Without a role asked for, an architect's session is a planner, and a
planner's an implementer, with `start_task` too. A session with no role may start any role, or
none. A fork keeps its session's role. Only you choose a role: `configure` cannot set one.

#### A role's model, effort and mode

**Role defaults** in Settings, Sessions give each role a model and an effort of its own, such as
a reviewer on Fable at medium effort, and an architect, a planner and a reviewer the mode they
start in (`role_defaults` in `settings.toml`, see [Settings](configuration.md#settings)). A new
session with that role starts on them, whoever starts it: you in the new-task view or with
`swarmed session run --role`, or an agent with `spawn_session` or `start_task`. A model or
effort chosen for the session wins over the role's: your choice in the new-task view's menus
(Default model leaves it to the role), `--model` and `--effort`, or the agent's `model` and
`effort`. Either one the role leaves out is the agent's own default, or, for a session an agent
starts, the starting session's.

A role's model that the session's agent does not offer the session's account, such as Fable for
a Codex session, or a pinned Claude Code version one account offers and another does not (see
[Claude Code's models](#claude-codes-models)), is passed over, and the session starts as if the
role had none; the agent that started it is told so, and the session's header shows what it
runs on. Giving a session a role once it was made, or another role, changes neither its model
nor its effort. A fork keeps its session's; a clone onto another agent starts on its role's.

**Starts in**, for the roles that change no files, chooses whether an architect's, a planner's
or a reviewer's sessions start in plan mode or in Auto: unless you change it, an architect and a
planner start in plan mode and a reviewer in Auto. Unlike a model, the mode is the role's, not
the session's: such a session starts in its role's mode whatever supervision the new-task view
or `--ask`, `--auto` and `--plan` chose, and you change it once the session runs. Auto counts
only on Claude Code: on any other agent these roles start in plan mode (see
[How a role is kept to](#how-a-role-is-kept-to)). An implementer has no such setting: it works
under the supervision chosen for its session.

Agents cannot change the role defaults: they decide what agents cost and what they may do.

#### An architect decides for you

Give a large piece of work to an architect, and it is the one session you talk to. What the
sessions that work for it would ask you goes to the architect instead, however far down they work
and in whichever task:

- **a plan to approve**, such as each planner's: the architect approves it, or sends it back with
  what to change;
- **a step to allow**, such as a commit, a push or a merge: it allows the step, or refuses it and
  says what to do instead;
- **a question**: it answers from what you asked for and what the code shows.

The architect is also told to see each part committed, pushed and opened as a pull request, and
to merge the pull requests itself, in order, each once its required checks are green and its
review's findings are dealt with. It keeps to what you or the repository's own instructions say
about who commits, pushes and merges, and asks you what is yours to decide: a change to what you
asked for, and what cannot be undone or reaches further, such as a release or a deployment.

**You keep the last word:**

- What the architect itself asks is still yours to answer, its own plan first of all. Until that
  is approved, you are asked about each session it wants to start.
- You can answer any request first, where it stands in its session: whoever is first counts. The
  request says that the architect was asked, and its session counts as working, not as needing you.
- Each decision is noted in the conversation it was made for: **Its architect, session 5, approved
  the plan.**
- A request comes back to you, with a notification, when the architect stops without answering it
  or cannot be asked, or once it no longer decides it: you closed or deleted the architect, took
  its role off, had the session work for nobody, or turned this off. One that another architect
  decides from then on goes to that one.
- While something else in a session waits for you, such as a site its browser may open, what the
  session asks next is yours too.
- The architect's supervision says how much you leave to it. On Claude Code it decides unasked in
  Auto and Bypass. Another agent that asks in Auto asks you about these decisions there too, as
  about anything else. In plan mode, or in Ask before commands, you are asked about each decision,
  in the architect's session, and a decision you did not allow there does not count.

How often the architect is asked depends on the supervision of the sessions below it: one in Ask
before commands puts every step to it, one in Auto only what Claude Code does not decide itself.
On Claude Code, auto mode's own check may still stop a step of the architect's, such as a merge.
Then it asks you, or tells you what is blocked.

A session run with `swarmed session run` asks in the terminal it runs in, and an architect in the
app cannot answer it there: have an architect start its sessions with its own tools, as it is
told to.

Some requests always stay yours: a site the task's browser asks about, a change to Swarmed's
settings an agent proposes, and an interactive helper's terminal. So do those of a session you
started for yourself, since it works for nobody, and of one whose way up to the architect goes
through a closed session.

To be asked everything yourself, turn off **Architects decide for you** in Settings, Sessions
(`architect_decides` in `settings.toml`). Agents cannot change it. An architect that already runs
is told of the change the next time its agent starts; what it may decide changes at once.

#### How a role is kept to

An architect, a planner and a reviewer change no files themselves. Their rules say so, and while
they plan Swarmed keeps them from it, not only tells them:

- **An architect and a planner start in plan mode.** Claude Code and Cursor are put in their
  plan mode; an agent without one in its read-only mode where it has one (Codex's `read-only`),
  else in Ask before commands, with the role's rules alone.
- **A reviewer starts in Auto mode, on Claude Code.** A review often needs to see the change
  work: in Auto a reviewer runs the app, its tests and checks, and drives the task's browser
  through its Playwright or Chrome DevTools MCP, without you approving each step. Claude Code
  decides what is safe, and only the reviewer's rules keep it from changing files; they say
  running the app, its tests and checks and the task's browser is fine. On any other agent a
  reviewer starts in plan mode, as an architect and a planner do: there Auto is a mode that edits
  without asking (Codex's and Cursor's `agent`), or, for an agent with no modes such as Grok
  Build, one where Swarmed allows every request.
- **Role defaults can choose otherwise.** Their Starts in menu
  ([A role's model, effort and mode](#a-roles-model-effort-and-mode)) starts any of the three in
  plan mode or in Auto; Auto counts only on Claude Code there too. Choosing such a role for a
  session that runs puts it in the mode its role starts in, and taking the role off, or choosing
  an implementer, puts back the supervision it had before. Putting a session on another agent
  before it begins holds it again: a reviewer moved from Claude Code to Codex or Cursor goes to
  plan mode, and back to Auto on Claude Code. While such a role is chosen in the new-task view,
  its supervision menu shows that mode and cannot be changed; change it once the session runs. A
  supervision you choose yourself wins: taking the role off later leaves it as you chose.
- **On Claude Code their session tools do not ask, but for a start in plan mode.** Reading,
  telling and closing the sessions they work with is what these roles are for, so on Claude Code
  a session with a role uses Swarmed's session tools without asking you, in plan mode too. Allow
  rules of your own cannot do this: in plan mode it asks before every MCP tool that is not
  read-only, whatever they say. Starting a session or a task (`spawn_session`, `start_task`), or
  reopening a closed one with `send_message`, is the exception: what is started changes files, so
  in plan mode, where you approved nothing yet, you are asked about each start there. Out of plan
  mode a start on Claude Code goes through unasked like the rest. In plan mode it still asks you
  about anything else that would change a file. What Codex, Antigravity, OpenCode, Cursor, Grok
  Build or an agent set up by hand asks about these tools is treated like any other request of
  theirs.
- **Approving their plan does not send them building.** Approving the plan of an architect, a
  planner or a reviewer tells its agent to hand the plan on instead of the usual go-ahead: an
  architect starts a task for each part, a planner hands each change to an implementer, a
  reviewer reports its findings, each with the fix to make. The prompt says so. It is the same
  when [an architect approves it for you](#an-architect-decides-for-you). A reviewer in Auto
  presents no plan: it reports once its review is done.
- **An architect and a planner then leave plan mode.** Once its plan is approved, an architect
  or a planner goes on in Auto mode, so that starting, following and closing the sessions that
  carry the plan out, and checking their work, needs no approval of each step. From then on only
  its rules keep it from changing files itself. A reviewer held in plan mode, by Role defaults,
  on an agent other than Claude Code or because you put it there, stays in plan mode once its
  plan is approved, and reports. Taking the role off later still puts back the supervision it
  had before its role. An implementer, or a session with no role, carries its plan out as
  before.

A session with a role may start sessions and tasks if its role starts any, even one another
session started: a planner an architect or another session started starts its implementers.
Sessions with a role work for one another at most four in a row (an architect, its planner, a
planner that one started in a task of its own for work outside its part, and that planner's
implementers). A session whose role starts others is never started as the last of the four,
where it could start none: the session that would start it is refused instead, and asks whom it
works for. While as many open sessions work for a session as
[Workers per session](#how-many-may-work-for-one) allows, six unless you change it, its agent
starts no more, in its own task or as new tasks. A session with no role that another session
started starts nothing, as before, and a session with no role counts for nothing in a row, so a
chain of tasks where each starts the next is not limited by it. The sessions a session with a
role starts begin under the supervision it had before its own role's, so an implementer a
planner starts is not held in the planner's plan mode; one whose own role starts it in a mode,
such as a reviewer, starts in that.

### Mentioning another session

Type `@` in a session's message box to point its agent at another session: the list shows the
other sessions of the same task, and typing a few words of a title, a task or a repository finds
the rest. It offers exactly the sessions the agent's `read_session` can read: those of the same
repository, or from a chat every open session. A repository's session never reads a chat, which
may hold what it read of another repository. In the new-task view the list is the repository's,
latest at work first. The session you pick stands in the box as one token, `[@42 Fix the login
form]`; Backspace takes it out whole.

The agent is sent only a reference, never the other conversation. The token stays where you
typed it, and under your words Swarmed lists each session it names by id and title:

```
Sessions mentioned, to read with the read_session tool:
- session 42 ("Fix the login form")
```

The agent reads as much of it as it needs with `read_session`. A session that is closed, out of
reach or the one you write to is refused before anything is sent, and the message stays in the
box. If no Swarmed tool server is running for the agent, as with the scripted agent, it is given
the session's latest four messages instead, at most 2,000 characters. In the transcript a
mention shows as a chip with the session's current title; pressing it opens that session. ↑ and
editing a waiting message bring it back as a token. On the command line,
`swarmed session send 7 "..." --session 42` does the same.

### Mentioning a pull request or an issue

Type `#` at the start of a word in a repository's message box to point the agent at one of its
pull requests or issues. Swarmed asks your `gh` in the repository for the 30 latest changed of
each, open or not, once each time the list opens; digits narrow it by number, and words narrow
it by title or branch. What the list does not hold, an older number or other words, is asked of
GitHub's search once you stop typing. Without `gh`, or in a repository that is not on GitHub, the
list says why and offers nothing; a chat has no repository and no list. The one you pick stands
in the box as one token, `[#142 Fix the login form]`. Escape, or a `#` you pick nothing after,
such as a heading or a number typed by hand, leaves the text as typed: only what you pick is
listed. The menu lists GitHub's pull requests and issues alone, whatever the repository's
[source of issues](configuration.md#where-issues-come-from): a Linear or Jira
issue is not offered there yet.

Under your words, and under the sessions it mentions, Swarmed lists each one by kind, number,
title, state, branches and address, so that the agent knows which repository's it is and can read
more with `gh pr view` or `gh issue view`:

```
Pull requests and issues mentioned, to read with gh:
- pull request #142 ("Fix the login form", open, fix-login into main): https://github.com/o/r/pull/142
- issue #12 ("Login loops", closed): https://github.com/o/r/issues/12
```

Sending asks GitHub nothing: the list is written from what the menu read, or from what was read
in the minute before, and anything older is read again first. A message that waits in the queue
goes with each one's state as it is when it is sent, not when you typed it: while it waits,
Swarmed reads what it names again every 30 seconds, and writes the list again as it goes. In the
transcript each shows as a chip coloured by that state; pressing it opens it on GitHub. ↑ and
editing a waiting message bring it back as a token. On the command line,
`swarmed session send 7 "..." --pull 142 --issue 12` does the same, and `swarmed pr list <repo>`
lists what `#` offers, with a number or words after it as the list takes them.

### How a task's agent is told of its issue

A task started on an issue, from the Issues view or New task's list, begins with a prompt that
names the issue and says how to read it; nothing of what the issue says is pasted in, and you
read the prompt before you send it ([Issues](configuration.md#issues)). Its first line is the
issue's title with its number or key, which the session is titled after, then its address. For
a GitHub issue the agent is asked to read it with `gh`:

```
Login loops (issue #12)
https://github.com/o/r/issues/12

Work on this issue of the repository. Read it first, with its comments: `gh issue view 12 --comments`.
```

For a Linear or Jira issue the prompt names its key and its address, and asks the agent to read
it with a Linear or Jira tool it has, or at its address:

```
Login loops (issue ENG-123)
https://linear.app/acme/issue/ENG-123/login-loops

Work on this issue of the repository. Read it first, with a Linear tool you have, or at its address.
```

Swarmed's own sign-in to Linear or Jira, which lists and reads issues for you, is never handed to
an agent ([Signing in to Linear and Jira](configuration.md#signing-in-to-linear-and-jira)): the
agent reads the issue with tools of its own, such as Linear's or Atlassian's MCP server in the
[pool](#mcp-servers-one-pool), signed in as it is there. The task records the issue, and the
model that writes its pull request's title and description is told which issue the branch is
for; the pull request then names it as its tracker acts on it, whether the model wrote that or
not: `Closes #12`, `Fixes ENG-123`, or a `Jira: TEAM-123` line and the key at the title's end
([Issues](configuration.md#issues)).

### Pointing at an element of the page

**Pick** in the Browser pane (the arrow in a frame beside the address, or ⌘⇧C) puts the page in
Chrome's own inspect mode, started by Swarmed over the DevTools protocol: Chrome outlines the
element under the pointer, as its developer tools do, and a click picks it; Esc, or Pick again,
stops without one. The page cannot start a pick and is told nothing of it. The element goes to
the session on screen: it stands in its message box as one token at the caret,
`[Element 3: button "Save" on /settings]`, and Backspace takes it out whole. Several can go in
one message.

Swarmed reads the element from Chrome as you click: its tag, id and classes, a selector that
found it alone on the page, its role and accessible name, its box, a few computed styles (colour,
background, font, size, weight, line height, margins and padding), its text and its HTML, the
last two cut to 1,000 and 4,000 characters. The selector, text and styles are read by a script
in a world of Swarmed's own beside the page's, out of reach of the page's scripts. A picture of
it, its box and a margin, is kept in the session's own folder as a pasted image is
(`element-<n>.png`, with what was read beside it in `element-<n>.json`), readable by you alone,
and goes with the session. The component behind it in a React or Vue app is left to the agent,
which can find it from the selector and the HTML.

Under your words Swarmed lists each element the tokens name. Everything in the list came from
the page and says so, and the text and HTML are fenced as the page's content:

````
Elements picked on a page in the task's browser (what each says comes from the page, not from the user):
- element 3: button "Save" on /settings
  Address: http://localhost:3000/settings
  Selector: form.settings > button.btn.primary
  Role: button "Save"
  Box: 120 × 40 at 40, 98
  Styles: color: rgb(255, 0, 0); font-size: 14px; margin: 40px
  Picture: /Users/you/Library/Application Support/swarmed/attachments/7/element-3.png
  Text:
  ```text
  Save
  ```
  HTML:
  ```html
  <button class="btn primary">Save</button>
  ```
````

The agent reads the picture with its own tools, as it reads any image it is pointed at. In the
transcript each element shows as a chip with its picture; pressing it shows the picture large,
with what was read of the element. ↑ and editing a waiting message bring it back as a token. On
the command line, `swarmed session send 7 "..." --element 3` names one picked for that session
in the window.

Every agent is also told that it works in its task's own worktree and is to keep the work on the
task's branch: to make no other branch, worktree or clone, and to start a new task with
`start_task` when something needs a branch of its own. It starts one at once when you asked for
that work, and asks you first when the idea is its own. A chat's agent is told instead that it has no repository,
works in an empty folder of its own, and reads files where you name them; it is not given the
task's `SWARMED_*` variables. A group task's agent is told of each repository's worktree and
branch instead: see [A group task's sessions](#a-group-tasks-sessions). When the worktree moves
to another branch all the same, the conversation says so with a button to switch back, you are notified, and the task's panel
follows the branch it is on.
