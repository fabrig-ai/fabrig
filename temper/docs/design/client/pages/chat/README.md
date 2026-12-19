# A chat's page

## Purpose

The page where a person talks with an agent: a chat, an Ask temper
chat, a new chat and a talk share it. It shows the chat's conversation,
its status, its composer, what its copy offers and asks, its files and,
on an Ask temper chat, its document. One state, the root's, serves the
browser, the terminal and the TUI; each draws it its own way. The other
pages are the parent's, [`../README.md`](../README.md).

## Ideas

- **One layout for every chat:** a bar (the path "Chats /", the heading
  "TN · TITLE", then Start over on Ask temper, Rename, Pause or Resume,
  Close, and Chat, Split and Draft where a document is offered), the
  conversation, a status line above the composer, and the composer.
- **A chat's title** is jig's: the name its requester gave it, else its
  first message's first line. Every page shows the title it reads. The
  heading shows a short form, the first line or sentence cut on a word
  within 72 characters, the whole title in its name and hint. Rename is
  jig's `Amend` with a name, for the requester while the chat is live.
- **A person's pause** is that person's own placed Stop hold over the
  chat; any other hold says "Held" and keeps its card. Sending to a
  paused chat is one compound act, the message then a Release.
- **A chat's status** is jig's, narrowed: waiting on delegates says what
  it waits on, counted from the delegates' own documents; "waiting on
  your words" where its wake policy wakes on them; "Paused", "Held: …",
  "Cannot start yet" as jig words them.
- **A chat in its own copy:** the page watches the chat's copy and draws
  its standing offers, each with Accept, the cards waiting on its person,
  and its files. `NewChat` starts such a chat with `StartChat`; a
  suggested request and words from How work runs start or fill it.
- **The composer** holds the words, the files and the model picker,
  whose closed line names the model, effort, speed and, where it
  matters, the account a run would take: the person's choice, else the
  template's configured choice, else the first model a usable account
  serves in the charter's order. A choice applies from the next run.
- **The conversation** is the chat's own, from jig's thread: its request,
  the person's and the agent's words, the answer being written, runs of
  calls, cards (delegates, changes, goals, proposals, questions), a
  document's write and the chat's end. Never its runs' mechanics.
- **A run of calls** is one line in words, "Read 7 docs, checked
  settings 3×", with its time, opening to a row a call; a tool without
  words of its own is its name, counted.
- **The answer being written** grows in place: closed blocks stay as
  they were, the last is read as if closed, "▍" ends it, and the
  committed turn takes the same place. Reasoning is not drawn, and
  nothing says what was cut.
- **Reading by scrolling:** jig's thread holds a window bounded by bytes.
  Earlier lines load as the log's head nears the view; past the bound
  the lines furthest from the page just read go, and come back when
  scrolled to. "Latest" returns to the end, reading it again if the
  window let it go. The terminal reads `up` and `down` lines.
- **Views in a reply:** a top-level fenced `view` block holds an address
  (a way, a path, a proposal, a charter, a rule, the roles), read through
  the forge's `View` when shown and drawn as temper's path or the ways
  rail; a `chat` block is Ask temper's hand-off.
- **An Ask temper chat's document:** the lowest-numbered note of its
  scope not described `work:`, read again after each note call; the page
  shows it beside the conversation in Split or alone in Draft.
- **Files:** given to the composer whole or refused, sent one at a time
  before the words; a handed file is downloaded in pieces, checked by
  SHA-256 and saved by the host.
- **The terminal look:** a browser's other look of a chat's pages, as a
  coding agent's terminal, full screen: the same page and acts. The
  browser keeps the choice; no control enters it now.

## Invariants

- The domain decides; the shells only draw what it holds.
- Leaving the page closes its watches and reads.
- At most one accept, one rename, one send and one document read is
  out at a time; a refusal keeps the words and the files.
- Every line's outer node is keyed by what it is, so lines read in above
  are inserts and nothing drawn is rewritten.
- The window never passes its byte bound; lines go and come back whole.
- Nothing of a chat's page is stored but the browser's kept look.

## Edges

- **jig's client:** the thread and its window (`older`, `newer`,
  `latest`), the task's documents, notes, and the acts `Message`,
  `Amend`, `Stop`, `Release` and `Compound`.
- **The engine and the forge's side:** `StartChat`, the copy's watch and
  its offers' accepts, views, file sends and downloads, over the client
  wire.
- **skein:** the Markdown reader and its growing read, the log node's
  bounds, the page part's measure and keyed patches, the kept store.
- **Neighbours:** the parent pages' map; the TUI draws this state
  ([`../../tui/pages/README.md`](../../tui/pages/README.md)); the browser's
  paths and looks are [`../../web/README.md`](../../web/README.md)'s.

## Decisions

- The bar draws no status; the status line does, so no word moves the bar.
- No "Older" button: it was in the way; the head nearing loads earlier.
- A window by bytes, not lines: its `lines` is what its bytes hold.
- Opening reads earlier until 2,880 bytes are held, a screen and a half
  of an 80 by 24 terminal: the domain measures no screen.
- Past the bound the lines furthest from the page just read go, not those
  furthest from the reader: a thread measures no view.
- A run's time runs from the line before its first turn: storing a turn's
  start would change a stored format and a protocol.
- Each delivery rebuilds and diffs the page; keeping parsed blocks needs
  invalidation rules not yet written.
- In a committed turn's budget calls' names come first and outcomes are
  priced before inputs, so a name is never cut.
- One title, jig's: no page chooses between a name and a first line.
- No terminal button while temper has its TUI; the look's code stays, so
  a browser that kept it is never stranded.
- On an agent's page "Latest" reads to the end a page at a time and
  sending does not: its log has no end request.

## In the code

- `temper-client-domain-pages`: `pages::chat` (`Chat`, `thread_limits`,
  `OPENING_WEIGHT`; `copy`, `document`, `doing`, `files`, `views`,
  `talking`), `chat_name` (the rename), `chats` (`NewChat`'s state),
  `terminal` (`Look`), `chat_offers_draft`.
- `temper-client-view-work`: `pages::chat` (the conversation and its
  log), `new_chat`, `document`, `offers`, `terminal`.
- `temper-client-view-parts`: `common::chat_line` (a run's line),
  `common::chat` (the short heading), `views`, `common::ways::rail`.
- `temper-client-shell-web`: `records` (the kept look), handed files.
- `jig-client`'s `thread`: the window and its reads.

## Contracts

- [`terminal.md`](terminal.md): the browser's kept `look` record.

## Open questions

- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
