# The UI

[← Back to README](../../README.md)

The front end is React and TypeScript, in `ui/`. These are the rules a change to it keeps to.

## Where things go

- **The UI reaches the app only through `Api`** (`ui/src/api/client.ts`; `mock.ts` for
  `pnpm dev`). `types.ts` mirrors what the core serialises by hand, in its snake_case: change
  both together.
- **UI logic lives in pure, tested functions** (`tree.ts`, `transcript.ts`); components and the
  store stay thin.
- **One place each:** a shortcut in the `ui/src/hotkeys.ts` table, never a key handler of its
  own; every dialog is `Dialog` (`Dialog.tsx`, the one `<dialog>`, as `dialogs.test.ts` checks),
  never a frame or class of its own.
- **References under a message follow one pattern** (`mentions.ts`, `githubMentions.ts`,
  `attach.rs`): a menu opened by a sign, a token in the text, a fixed list under the words that
  front ends read back. A new kind reuses it. Sending asks the network nothing.
- **No built-in button for one person's workflow**: that is what an action is for
  (`actions.rs`).
- **The game is walled off** (`ui/src/game/`): it imports nothing of the app, and the app reaches
  it only through its `index.ts`, loaded lazily (`game/boundary.test.ts`).
- **A part loaded on demand goes through `lazyPart`** (`components/lazyPart.ts`), never `lazy`
  itself (`components/onDemand.test.ts`): a page open across an update finds the part's file gone,
  and an error React is handed takes the whole window down. The game, which is no component, offers
  the same (`ReloadOffer`).

## How it looks and moves

- **Size things with the tokens**, so every layout follows; a new fixed-size icon goes into the
  `zoom` lists of `ui/src/styles/layouts.css`.
- **Nothing shown moves when the pointer comes** (the user's rule). What shows only under the
  pointer or with the keyboard is laid over what is there, or takes its room from text that gives
  way, never from beside something that shows anyway. Hover changes colour and opacity; only what
  the user asks for (a fold, a menu) moves things. A new sidebar icon goes into `offered` or
  `shown` of `RowParts` (`Sidebar.tsx`).
- **Running work is never hidden, and is drawn moving**: still means nothing runs. A running
  stack or browser is marked in the sidebar (`TaskOverview`); work left in the background keeps
  a session idle but marked (`inBackground.ts`, `StatusMark.tsx`).
- **Unread and the background count are flags beside the status, never statuses**
  (`Session::unread`, `BackgroundCount`). The core decides them and says so on its events
  (`SessionEvent::unread`, `SessionEvent::background`); the UI follows. A mark is the agent's
  word and a highlight the user's (`marks.rs`, `highlights.rs`): colours are names each theme
  draws, never values; a mark never stands in for the status, and no agent sets a highlight.
- **Figures being refreshed are never dimmed** (the user's choice): a line beside them says so.
- **What is read or takes a while holds its room while it loads** (the user's rule): a skeleton
  where the content will be (`Skeleton.tsx`), or room kept at the content's size, so nothing
  flickers, pops in or moves what is around it when it arrives.

## State

- **Unsent text and per-session UI state are in the store** (`ui/src/store.ts`): drafts, recall,
  scroll spots and the like, in memory only. Never in a component, which goes when another
  session opens, and never on disk. A new kind goes with its session in `forgotten` and `closed`.
- **A new kind of unsent text counts in `unsentPlaces`** (`ui/src/unsent.ts`) and goes in
  `withoutUnsent` (`store.ts`). A page in a paired browser loads itself again once the Mac serves
  a newer UI (`newerUi.ts`), and what does not count is lost then; what counts and is never
  dropped keeps the page waiting for good.
- **Whatever sends into a session queues while its agent is busy** (`sendOrQueue` in
  `ui/src/actions.ts`): sent straight in, it would take away a request the agent waits on. What
  appears by itself takes the keyboard only while nothing has it (`focus.ts`).
- **An answer from the core can arrive after an event published later.** Store state that is
  both read and published takes an answer only if nothing was heard since it was asked
  (`queueAnswer`, `treeReads`); the tree is read only through `readTree`.
- **Core and sidebar count the same siblings** (`session_siblings` in `order.rs`,
  `nestedSessions` in `tree.ts`), or a drag lands short.
- **The centre never holds on to a session that is gone.** Every way a session on screen, in
  any pane or a window of its own, goes (closed, deleted, its task or repository removed, here,
  elsewhere or by an agent) passes through `leaving` in `store.ts` before anything of it is
  forgotten; a session's own window closes then (`connectWindow`).

## Checking a change

Check it in a browser with `pnpm dev`: sample data and a scripted agent. Every trigger word and
sample state is listed at the top of `ui/src/api/mock.ts`, with details in the `mock*.ts` beside
it. The README's screenshot and GIF are of this sample data, never of anyone's real projects.
