# One layer under the browser and the TUI

Draft, 2026-12-06, from a chat with the user (task 37175). The user saw
the TUI end a chat that scheduled work with "Waiting on a milestone:
Agents judge; mechanics wait and prove", and the web end the same chat
with "waiting on 1 delegate", which the TUI said too before its waiting
row (`../client/tui/pages/waiting.md`). They asked that the two align,
and how much the two views could share, files included. The two already
share most of the client: the root, the view's vocabulary and its shared
surface. What they don't share are facts the TUI works out in its own
crate from the root's state, which the browser then works out otherwise
or not at all. This draft says where such a fact lives (2), aligns what a
chat waits on through that rule (3), puts the chat files' protocol,
written twice, in one module (4), and moves the other facts found
re-derived (5).

## 1. In one page

- **The layer exists:** the client root (`temper-client-domain`, its
  pages `temper-client-domain-pages` and its forge side
  `temper-client-domain-forge`, about 64,000 lines of code) holds both
  views' state, reads and acts; the view's vocabulary
  (`temper-client-view-words`) and its shared surface
  (`temper_client_view_parts::shared`, `../client/README.md`, 2) hold
  words both say. The TUI's own crate, `temper-client-tui`, is about
  16,300 lines; a read of it found 2,000 to 2,500 of them deriving facts
  from the root, and with them the divergences this draft repairs.
- **The rule** (2): a fact of the root's state both views draw is the
  root's; words both views say are the vocabulary's, said through the
  shared surface; a view keeps its layout, keys, look, fitting and its
  own words.
- **What a chat waits on** (3): its live delegates, in the order that
  most needs the person, become a fact of the chat page; the waiting
  row's words move to the shared surface; the web's status line, its
  terminal look's running line, its Chats page's lines and Home's rows
  say them. The browser's cards and the TUI's row, list and keys stay
  where they are.
- **One protocol for a chat's files** (4): the piece walk, the ack's
  check, the download's checks, in one module of
  `temper-client-domain-forge`, called by the root and by `temper ctl`.
- **Other facts** (5): the Needs count, from one root function in both
  views; "Behind", moved where the TUI can say it; and the TUI's close
  confirmation's words into its phrasebook.
- **Landed with this draft** (6): the web gives the root no file
  dropped or pasted while no page draws the composer's files.
- **Unchanged** (7): the engine, the wire and the store; jig's words on
  a goal's header and a task page; the files' drawing, the user's later
  design.

## 2. Where a fact lives

- **A fact of the root's state that both views draw** is the root's: a
  method of the page that holds its reads, or a pure function of the
  domain (`temper-client-domain-pages`; `temper-client-domain-forge`'s
  `delegation` for a delegate's own facts). `Chat::waiting_delegates`
  and `rail::facts` are such facts today.
- **Words both views say** are the view's phrases
  (`temper-client-view-words`), said through the shared surface, as the
  TUI's design already has it for the launchpad and a chat
  (`../client/tui/pages/README.md`, *Its words*). A view's own mark
  around them stays its own: the TUI's "◷ ", the web's "✦".
- **A view keeps** its layout, keys, look and theme, its fitting to its
  width, the words only it says, and a narrowing for what its screen
  can't draw, its reason in its design: the TUI offers no `/close` on a
  chat with delegates outside a copy, having no sheet for their
  decisions (`../client/tui/pages/README.md`, 2, *Offered*), where the
  browser's terminal look opens that sheet.
- **Not divergences, so unchanged:** the TUI's Chats tab hiding closed
  chats until asked, its quit question counting a chat that waits on
  delegates as working, and its "landed since you looked" in its own
  words over the root's count: each is the TUI's own design. The TUI's
  "triage" on its Team tab and the Team page's "Anything else" name
  two things, the triager and the holder of what has no area
  (`../client/tui/pages/launchpad.md`, 7; `../client/pages/team.md`, 1).

## 3. What a chat waits on

### 3.1 The chat page's fact

- **`Chat::waited`,** given the client and the person signed in: the
  chat's live delegates, each its task document, its tag
  (`delegation::tag`) and whether it is a question that person is to
  answer; and their count.
- **Which:** the chat document's `delegates` whose own documents say
  they are live (`delegation::facts`'s `state` `Running` or `Held`,
  `../client/tui/pages/waiting.md`, 3, *Live*), and a delegation whose
  document the page holds, says this chat requested it
  (`Chat::requested`) and says it is live, though the chat's document
  doesn't list it yet; not one listed whose own document says it ended.
  This is `Chat::waiting_delegates`'s reconciliation
  (`../client/pages/chat/README.md`, 1, *A chat's status*), which the
  TUI's row doesn't make today. A delegation not yet listed counts only
  while the page holds its document, within the page's watches'
  bound (`delegation::bound`), as today.
- **The count** is that reconciliation's: the chat's chip's
  `live_delegates`, less a listed one whose document says it ended, more
  an unlisted one whose document says it is live, so that a listed
  delegate whose document hasn't arrived counts.
  `waiting_delegates` becomes it, so the root reconciles once.
- **Named** are those whose documents have arrived, in the order that
  most needs the person (`../client/tui/pages/waiting.md`, 3, *Their
  order*): a question the person is to answer, its phase a person's and
  its executor that party (3, *Its state*); held; its last run failed;
  the rest; within each the newest started first, then the lower task
  number. The count can pass the named ones while documents arrive.
- **The TUI's** `waiting::waited` and `your_question` go: its row and its
  list (`../client/tui/pages/waiting.md`, 1 and 2) read this fact. The
  list opens only with a row to show, live or ended, as today (2,
  *Opening*): while no live delegate is named and none has ended, the
  waiting row stands with no key's hint, and Up and Ctrl-g open nothing.

### 3.2 The shared words

- **The line,** for a chat with a count above zero, as parts a view
  lays out, the TUI's row's words (`../client/tui/pages/waiting.md`,
  1, *One delegate* and *Several*):
  - *for one:* the lead, "Waiting on " and its tag in the row's form
    ("Waiting on a milestone", "Waiting on your answer"); ": " and its
    title (`delegation::facts`'s `title`, on one line); its state
    ("waiting on you" for the person's question, else the card's,
    `shared::delegation_line`'s `state`); and its time since its
    document's `made`, with when those words next change (3, *Its
    state* and *Its time*): "Waiting on a milestone: Agents judge;
    mechanics wait and prove · Running · 2 min".
  - *for several:* the lead, "Waiting on N", N the count; ": ", the
    first named one's tag in the row's form, ", " and its title; then
    ", and M more", M the count less one, named or not; no state and no
    time: "Waiting on 3: your answer, Which run should the fix start
    from?, and 2 more".
  - *with none named:* the lead alone, "Waiting on 1" or "Waiting on
    N", so that the line stands from the chat's document on, where the
    TUI drew no row until a delegate's document arrived.
- **A row's state** on the launchpad, Home and the Chats page, for a
  chat whose wait is its delegates: "waiting on a goal" for one whose
  lone delegate's line has answered, "waiting on N" for several, and
  "waiting on 1" until it answers or past the reads' bound; a line with
  no way and no person reads "waiting on a task", a line carrying no
  result contract (`../client/tui/pages/waiting.md`, 3, *On the
  launchpad*). The shared surface's chat state says it, given the root
  for the lone delegate's line, in place of jig's "waiting on N
  delegates"; a chat's other waits keep their words.
- **Moved:** the tag's three forms (`tag_words`), which the TUI's
  conversation says too where a delegate starts and ends (*a line's*
  and *the column's*, `../client/tui/pages/waiting.md`, 3, *Its tag*),
  and the phrases of the lead, of ", and M more" and of a row's state,
  go from the TUI's words to the view's, without the TUI's "◷ ";
  `since` and the line's parts go to the shared surface, its time under
  a minute already the view's phrase ("23 s"). Each moved phrase keeps
  its hole's bound, now the view's (`temper-client-view-words`'
  limits). The TUI keeps its hints ("Ctrl-g shows it"), its fitting to
  a narrow window and its tick (`../client/tui/pages/waiting.md`, 1).
  Its row reads as it does today but where 3.1 says.

### 3.3 On the web

- **What changes is the delegates' wait alone:** where the chat's
  status (`status_words_for`) says jig's "waiting on N delegates", the
  web says the line (3.2); its other waits, a question, a pause, an
  account, and a chat at rest keep their words.
- **The chat's status line,** in the browser's look
  (`../client/pages/chat/README.md`, 1, *Its status line*), says the
  line after its "✦", whole, as the TUI's row says it (the user,
  2026-12-06): "✦ Waiting on a milestone: Agents judge; mechanics wait
  and prove · Running · 2 min". Its look
  (`../client/web/look-chats.md`, *A chat's status line*) cuts the
  title alone with an ellipsis where the line's width runs out, the
  lead, state and time kept, and the line's name keeps its whole words
  for a screen reader. The time ticks as the view's times do
  (`../client/view.md`, 6). It names no key. Each delegate's card stays
  where `../client/view.md`, 5 places it.
- **The running line,** in the browser's terminal look
  (`../client/pages/chat/terminal.md`, 1, *The running line*), which
  draws `shared::running` where the browser's look draws its status
  line, says the same line after its "✦" in place of "waiting on 1
  delegate"; its time is the line's, the running line drawing no clock
  of its own as before. `shared::running` changes for the delegates'
  wait alone, so the TUI's working row, which says nothing of its
  delegates (`../client/tui/pages/working-row.md`, 1), is unchanged.
- **The Chats page's lines and Home's rows**
  (`../client/pages/chats.md`, 1; `../client/pages/home.md`, 1.1) say a
  row's state (3.2), as the TUI's launchpad says it (the user,
  2026-12-06).
- **The lone delegates' reads**
  (`launchpad::configure_lone_delegates`), open today on the TUI's
  launchpad alone and held by its Home page's state, are held by the
  pages for whichever of the launchpad, Home and the Chats page stands,
  and follow the rows it draws: Home's at most five chats, none on To
  begin or where its project has goals; the Chats page's live rows under
  its filter, none under "Closed". They are reconciled as those rows,
  the filter, the project or the page change, and close as now when a
  chat leaves them, its count changes or the page is left. Their bound
  stays the domain's `reads`; a read the client has no room to open
  leaves its row "waiting on 1".
- **Not changed:** jig's "waiting on N delegates" on a goal's header
  and on a task's page (`../client/pages/goal.md`, 2;
  `../client/pages/task.md`), which wait on a goal's pieces.

### 3.4 The design it changes

`../client/pages/chat/README.md`, 1 (*Its status line*, *A chat's
status*); `../client/pages/chat/terminal.md`, 1, *The running line*;
`../client/web/look-chats.md`, *A chat's status line*;
`../client/pages/chats.md`, 1; `../client/pages/home.md`, 1.1;
`../client/tui/pages/waiting.md`, its opening ("the terminal's own"
becomes its row's place, list and keys) and 3 (*Where it is decided*,
*On the launchpad*); and `../client/tui/pages/README.md`, *Its
words*, which lists what a chat waits on among the shared surface's
words.

## 4. One protocol for a chat's files

- **Written twice today,** the same day, by two goals: the root's
  (`temper-client-domain-pages`, `pages/chat/files.rs` and its
  `upload.rs` and `download.rs`, `../client/pages/chat/files.md`) and
  `temper ctl`'s (`temper-client-tools`, `chat_files.rs` and its
  `upload.rs` and `download.rs`,
  `../domain/copies/files.md`, 5.2 and 5.3). Both build the same
  `SendFile` and `FilePiece` requests, end a piece at
  `offset + 65,536` or the size, accept an ack by the same test, read a
  handed file in pieces by the same test, and check its SHA-256 whole;
  `temper ctl` decodes an answer by hand where the root calls
  `forge::family::outcome`.
- **One module,** `temper_client_domain_forge::forge::files`, beside
  `forge::family`, below both crates:
  - *its bounds:* a piece's 65,536 bytes; a download's bound its
    caller's (4, *Their behaviours made one*); a file's name checked by
    the engine's rule, 1 to 128 bytes of UTF-8 with no `/`, no control
    character, not starting with `.`
    (`../domain/copies/files.md`, 2, *Names*);
  - *a send's step,* its start or a piece at an offset: the request it
    sends, the bytes it reaches, and an ack's reading: admitted with its
    number, the next piece, or unexpected; an answer's reading: sent,
    refused with the engine's words, unknown, or another outcome;
  - *a download,* given the file's number, its name, size and SHA-256
    where its caller knows them, and the bound: the read from an offset,
    each answer's piece taken, refused where it disagrees, and the whole
    file once its SHA-256 matches, or why not.
- **What stays with each:** when a request goes and when it goes
  again, and what is said or printed: the root, its attachments and
  notices, its keys and request names, one download at a time and its
  busy backoff, `Save` and `Saved`; `temper ctl`, its calls, keys and
  names, its wait, its printed receipts and exit statuses, its read
  that explains a hidden task, and its stdout or file. Each passes the
  module its own decoding limits, as today.
- **Their behaviours made one** where they differ today (the user,
  2026-12-06):
  - *a busy read:* `temper ctl`'s download, which stops at a busy
    answer today, reads the same piece again a second later while its
    call's wait lasts, as its history reads do
    (`temper-client-tools`, `landing/history.rs`), on a timer of the
    same kind; past the wait it prints "busy" as they do. A local limit
    is printed at once, as today. It writes and prints no byte of the
    file until the file is whole and checked. The root waits and reads
    again as now.
  - *a download's bound:* each caller gives its own. The root keeps
    1 MiB, a bound on what it holds in memory
    (`../client/pages/chat/files.md`, 5); `temper ctl` keeps none, so
    that it writes what a deployment hands, a deployment's
    `chat_file_bytes` allowing more than the stock's. What `temper ctl`
    sends is unchanged: each file at most 1,048,576 bytes, read before
    it asks anything (`../domain/copies/files.md`, 5.2).
  - *a name's check:* both check the engine's whole rule before anything
    is sent: `temper ctl` before its first request, in place of its own
    empty-or-past-128-bytes test; the root's composer as it attaches a
    file, the file not attached, with a notice naming it and the
    engine's words for the rule (`../client/pages/chat/files.md`, 2.1,
    *Not attached*).
  - *the files a send takes:* unchanged, `temper ctl` up to 16 and the
    composer 4, the engine's refusal saying where a deployment takes
    fewer.
  - *the engine's `Unknown` answer to a send,* which carries no words,
    the engine keeping no answer to the request: both say it as jig's
    unknown outcome, as `temper ctl` does today ("unknown past
    retention"). The root's notice names the file and says "the engine
    no longer knows this request", for that answer and for jig's
    `Outcome::Unknown` alike; "unexpected file acknowledgement" stays
    for an answer it can't read, and "the engine didn't answer" for a
    request lost, unconfirmed or unsent.

## 5. The other facts

### 5.1 The Needs count

- **Today:** the TUI's Needs tab, its quiet line and its `/project`
  list count with `needs::Session::count`; the browser's rail counts with
  `rail::facts`, which takes a fresher count where the page holds one
  (Home's project read, an inbox filtered to the project) and none where
  a read is too large. So the two can show different numbers at once,
  and the TUI's tab can disagree with its own empty list's sentence,
  which reads Home's count (`launchpad/needs.rs`).
- **Then:** the rail's count as `../client/pages/needs-you-state.md`,
  1, *The rail's count* has it, made a function of its own in
  `temper-client-domain-pages`, is what both views show for a
  project's needs, the TUI's tab, quiet line, `/project` list and empty
  list's sentence alike; `rail::facts` calls it.
- **After change 8571,** in flight, which changes how the rail counts
  (`../client/pages/needs-you.status.md`): this takes the count as that
  change leaves it, rather than today's.

### 5.2 "Behind"

- **Today:** whether a page's watch is reopening (`behind`: `me`'s
  document or the foreground inbox's behind) is worked out in the
  browser's view crate (`temper-client-view`'s frame), which the TUI
  doesn't depend on; the TUI never says it.
- **Then:** `behind` goes to the shared surface, in
  `temper-client-view-parts`, which the TUI depends on already, its
  scope unchanged: `me`'s document or the foreground inbox's. The TUI's
  link state says "● Live · Behind" while it holds and the TUI draws
  "Live", never after "Connecting" (it draws "Connecting" on a live
  link until `me` is read), and "● Live" again once the watch catches up
  (the user, 2026-12-06), so that a person knows what they see may be
  stale; each view draws it in its own way
  (`../client/view-navigation.md`, 1).

### 5.3 The TUI's own words

The TUI's confirmation of closing a chat with delegates in its own copy
says its question, its choices and its delegates' states in English
written in its view (`view/foot/lists.rs`, `copy_close`), the words
`../client/tui/pages/copy.md`, 9 gives; they go to its phrasebook
(`../client/tui/pages/README.md`, *Its words*). Not a sharing, found on
the way.

## 6. Landed with this draft

The browser's files part stands on the whole document from the start,
and the root attached a file dropped or pasted anywhere on a chat in its
own copy, unseen, sending it at the next Send. The shell now gives the
root a pick alone until a page draws the composer's files
(`../client/pages/chat/files.md`, 4.1).

## 7. Unchanged

- The engine, the wires and the store: no record, schema or layout
  changes.
- The browser's delegate cards (`../client/view.md`, 5); the TUI's
  waiting row's place, its list, its keys and its fitting
  (`../client/tui/pages/waiting.md`, 1 and 2); the TUI's working row
  (`../client/tui/pages/working-row.md`).
- What the pages draw of a chat's files, the user's later design
  (`../client/pages/chat/files.md`, 7), and the TUI's `/send` with it.

## 8. Parts, and how to check each

Focused suites while it is built; the browser's stories written and
compiled, run after landing.

- **G1, what a chat waits on** (3):
  - *the root:* `Chat::waited` with one, several and none named; its
    order; a delegate listed but ended by its document, one live but not
    yet listed, one not requested by the chat, and one listed whose
    document hasn't arrived; a question or a hold arriving after the
    chat's document; the count equal to what `waiting_delegates` gave;
    the lone delegates' reads following the rows Home and the Chats
    page draw, through a filter's, a project's and a page's change, as
    on the launchpad, and a read with no room left "waiting on 1".
  - *the shared surface:* the line's parts for one, for the person's
    question, for several with some unnamed, and for none named; a
    row's state for one answered, one not yet, a task with no way and
    no person, and several; a chat's other waits' words unchanged.
  - *the web's view:* the status line's and the terminal look's running
    line's words for each of those, the title cut alone in a narrow
    line; a Chats line and a Home row saying "waiting on a goal". The
    line shell's `chat_delegation_running.txt` golden
    (`temper-client-shell-terminal`) changes with it.
  - *the TUI:* its waiting row's, list's and launchpad's tests and
    goldens (`chat-waiting-one-*`) unchanged but for the row standing,
    with no hint, before a delegate's document arrives, and gaining
    its hint and its list once one does; its delegates' start and end
    lines unchanged. The `launchpad-drawn` journey's walk is compared
    by a print (`AGENTS.md`, 4), its pages left to the journeys'
    writer.
- **G2, one file protocol** (4): the module's own tests, each ack and
  piece accepted or refused, a file of 0 bytes, one past the bound, a
  disagreeing piece and a SHA-256 that doesn't match; the root's and
  `temper ctl`'s file tests passing unchanged but where 4, *Their
  behaviours made one*, changes a behaviour, each such change with its
  test: in `temper ctl`, a busy answer on a later piece read again at
  the same offset, nothing written before the file checks, and "busy"
  once the wait runs out, and a name breaking the engine's rule
  refused before any request; in the root, a name refused as it is
  attached with its notice, and an encoded forge `Unknown` said as the
  unknown outcome, apart from a malformed answer and a lost request.
- **G3, the other facts** (5), after change 8571: the rail, the TUI's
  Needs tab, its quiet line, its `/project` list and its empty list's
  sentence giving the same count and the same "+" as
  `../client/pages/needs-you-state.md`, 1, *The rail's count* says once
  that change lands, a cut watch among the cases; "● Live · Behind"
  said by the TUI (5.2) while `me`'s document and while the foreground
  inbox's is behind, not while the TUI draws "Connecting", and gone
  once the watch catches up; the close confirmation's words from the
  TUI's phrasebook, the TUI shell's test of that close unchanged.

## 9. Later

- **The TUI's modules not yet read** for facts re-derived:
  `view/chat/read.rs`, `view/chat/run_end.rs`, `view/pane/changes/`,
  `view/copy.rs`, `view/welcome.rs`, `view/starting.rs` and
  `view/choices.rs`.
- **What only one view shows** and the other might: the TUI's context
  in use and its working row's time and background commands. Each is
  the user's look for the web.
- **A check holding the rule,** if divergences return.

## 10. Open questions

None.
