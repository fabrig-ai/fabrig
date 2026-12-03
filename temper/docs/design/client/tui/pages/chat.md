# A chat

## 1. A chat

Illustrative (the request's 03, with the look request
`tui-chat-title-below`'s rule):

```
❯ What landed overnight?

▸ Listed changes, read 3 changes  6 s

✦ Three changes landed between 22:10 and 06:40:

  1. csv-export: the report's columns, the first of its three tasks.
  2. csv-export: the export button on the report page.
  3. fix-login: a session no longer ends when the forge restarts.

  csv-export's last task waits on you: whether the file separates its
  values with a comma or a▌

✦ Working · 23 s · Esc stops it
────────────────────────────────────────────── Hello / What landed… T2 on box ──
❯ Reply
────────────────────────────────────────────────────────────────────────────────
 ● Live · Hello · Claude Opus 5.5 · high                            1 needs you
```

- **Its chat:** the root's, `Chat { task }`: its task, its thread, the
  call under way, its delegations and its proposals, as the root's chat
  page holds them (`../../pages/README.md`, `Chat { task }`; `pages().chat()`).
- **The rule above the box** carries the chat's title, aligned to its
  end, as Claude Code's is: the box region's level-1 heading, which
  skein draws in its top rule (skein's `ui/screen.md`, 5.2), its parts
  each aligned to the end (`tui-rule-title`), so that they end two
  glyphs across before the rule's end: the project's name (`tui-name`),
  " / " (`tui-faint`), the title (`tui-name`), " T2", the chat's number,
  and " on " (`tui-hint`), then the engine's place (`tui-address`). The
  look request `tui-chat-title-below` (2026-11-08) moved it there from a
  top line, freeing the screen's first row for the conversation; no
  "✦" goes with it.
  - *The title:* the chat's short heading as the browser's bar shows it,
    its name where it has one (`../../pages/chat/README.md`, 1, *A
    chat's heading is short*, *A chat's name*; `shared::heading`), cut to at
    most 20 characters: whole where it has 20 or fewer; else its words
    from the start, as many as fit with "…" after them in 20, its
    trailing spaces dropped, then "…" ("What can you tell…"); where its
    first word alone does not fit, its first 19 characters and "…". A
    character is a Unicode scalar value.
  - *The place,* `temper_client_tui::place(origin: &Origin, boxed: bool)
    -> Box<[u8]>`, the one function that words it, which `temper box`'s
    own header may call too: on a box (`../directory.md`, 1, *On a box*)
    "box" where the origin's port is 8367, `temper-box init`'s default,
    and "box:PORT" at another port; an engine on loopback not on a box,
    `HOST:PORT`, the origin's authority; a deployment by name, NAME,
    `dev.fabrig.ai`, with `:PORT` where the port isn't 443, so "Hello /
    CSV export T2 on dev.fabrig.ai" (`../../../draft/tui-remote.md`, 3).
    An origin by name is never on a box (`../directory.md`, 1).
  - *A narrow terminal:* while the title's parts and six columns are
    wider than the window's columns, the place and its " on " are left
    out first, then the project and its " / "; skein leaves out what
    still does not fit, whole (skein's `ui/screen.md`, 5.2), and the rule
    stands bare.
  - *While a list stands* under the box (the commands, a question), the
    rule above the box keeps the title; on the launchpad the box's rule
    has no title, and its framed header stays as it is.
- **The conversation,** in the body, from the screen's first row: a log (skein's `ui/tree.md`, 1.2) with
  the chat's end request (`Chat::to_end`), holding one list, an item an
  entry, in the thread's order as the browser's terminal reads it (`../../pages/chat/terminal.md`, 1, *The
  conversation*), with a blank row between two entries
  (`tui-spaced`). Each
  entry's glyph and its words' indent are its token's look (`../theme.md`):
  - *the person's words,* the chat's request, heading the conversation
    wherever the window holds the chat's start, as it does whenever the
    chat fits its window (*Reading back*, below), and each words line a
    person sent: "❯", then each paragraph (`tui-said`): on the band
    across the row, the mark dim, where the terminal answered its
    background; else in the dim colour after an accent "❯", as Claude
    Code draws its prompts (`../theme.md`, *The band*);
  - *a delegate's words:* "✦", "TN · " and its words (`tui-agent`);
  - *a run of calls,* the browser's run (`../../pages/chat/conversation.md`, 1, *its
    calls*) read as Claude Code draws one, live with little noise (the
    user's request of 2026-12-01): "▸" and its name (`tui-run`), from
    the view's run line (`shared::Run::line`, `shared::RunLine`).
    Illustrative, at 150 columns, while a run runs and once it has
    ended:

    ```
    ▸ Listing goals, reading 3 tasks…
      └  task 19177 activity · 3 s

    ▸ Listed goals, read 6 tasks  8 s
    ```

    - *While it runs,* the conversation's last run while the chat works
      (`shared::working`), with a call ended or under way: its name in
      the phrases' present forms (`../../pages/chat/conversation.md`, 1, *its calls*), counting every
      call so far, the one under way included, then "…", with no
      description and no time. The calls counted are those of the
      run's committed turns and the one jig's run state names
      (`RunState.call`, a `CurrentCall`: its tool, its input, and
      `began`, when it began to run; named from its start until its
      result is in: `jig/docs/design/domain/engine/views.md`, 6), one more call of the run by the same rules, so
      a task read already adds none. A turn's calls are counted as it
      commits, so a count may jump, and with calls made side by side
      the run state names the latest: counting each call as it starts
      would take jig's run state, the client's wire and the hosts
      reporting more, which is later. A run of one call alone says what
      it touched, in its present form: "Reading task 19177…". Its
      counts are in the line's own paint.
    - *The call under way,* on a line of its own beneath: "└"
      (`tui-faint`), two spaces and its argument as the opened row
      names it (`../../pages/chat/conversation.md`, 1, *opened*: "task 19177 activity", a search's words),
      in the line's dim, so that "└" stands under the name's first
      letter. From 2 s after its `began` on, " · " and its time
      follow, in the run's words for a time ("3 s", "4 min"). A call
      whose input can't be read names no argument and has no such line;
      one with no `began` has no time.
    - *The blink:* while it runs, its "▸" stands for 600 ms,
      `limits::BLINK`, and a space for the next 600 (`tui-run-off`),
      the words unmoved: the mark in each even period of 600 ms of the
      wall clock, the space in each odd one. While a run under way is
      drawn the chat's view ticks at the next period's start, and at no
      other time for it, so the TUI draws again about every 600 ms then,
      the call's time with it.
    - *Once it has ended,* its name in the phrases' past forms, each
      count's digits bold (`tui-name`), then two spaces and its
      description: its time ("8 s"); a failed run's "failed: ", its
      first failed call's first line and, after " · ", its time, in
      `tui-run-failed`, as the browser's terminal says it. A run of one
      call alone has no count: "▸ Read task 19177  2 s".
    - *Its calls,* each with its result, are drawn while every call is
      shown (*Every call shown*, below);
  - *the agent's texts:* "✦", then each text read as Markdown by
    skein-ui's reader, its blocks two columns in (`tui-agent`), inside
    a group under `tui-bullets`, whose mark "•" takes the place of the
    entry's "✦" before every unnumbered item under it, nested ones too
    (skein's `ui/screen.md`, 3): a Markdown bullet is "•", never the
    agent's own mark "✦" (the user's request of 2026-11-08); numbered
    lists are numbered, as skein's reader orders them, and a table's
    columns line up, two columns in with the other blocks, ruled and its
    head bold (skein's `ui/screen.md`, 5.5), so that the chat reads as
    its mockups do (the user's request of 2026-12-01); a heading, of any
    level, is its words alone, bold, without its `#`s (`../theme.md`, 2,
    *Its headings*). The words being written are read inside the same
    group, a heading among them drawn the same while it grows;
    - *Its blocks stand apart* (the user's request of 2026-12-01: "the
      spacing is often a bit tight"): the group carries `tui-spaced`
      too, as the conversation's list does, so that one blank row stands
      between each two of its children, each a paragraph, a heading, a
      list, a table, a block of code or a printed view (*a view*,
      below), and none inside one (skein's `ui/screen.md`, 5.3,
      *Spaced*): a list's items, nested ones too, and a table's rows are
      nodes under their block, and stand together. A paragraph holds
      its lines up to the text's next blank line or block, so a line or
      a heading standing alone is a block of its own. Where the
      text's own blank line splits a list, skein's reader makes two
      lists, with a blank row between them; it reads each `> ` line as a
      quote of its own (skein's `ui/markdown.md`), so a quote's lines
      stand apart too (section 3). The words being written keep their
      end inside their last block, so the gaps stand as they will once
      the turn commits;
  - *the words being written:* the turn being written, whole, read by
    `markdown::read_growing` (skein's `ui/markdown.md`), its end a
    small block after its last word, a reversed space (`tui-end`), in
    the browser's "▍" place. A closed block is read again to the same
    nodes and stays as it was; the committed turn draws the same blocks
    in the same place, and only the block goes;
  - *a card,* a paragraph each, after the conversation's lines in the
    order the page holds them, its title whole (the user's request of
    2026-11-18: "output is truncated, and perhaps we should not print
    "T3 REPORT""). Illustrative, a delegated task's card in a row of 80
    and of 150:

    ```
    ✦ Should README.md hold just "hello world", or keep its "# hello" heading with
      "hello world" below it? · Running

    ✦ Should README.md hold just "hello world", or keep its "# hello" heading with "hello world" below it? · Running
    ```

    - *a delegated task* (`Chat::delegations`, its task as
      `Chat::delegation` reads it): "✦", its title, then " · "
      (`tui-faint`) and its state (`tui-hint`). The title is the task's
      words' first line, whole, as its card's facts hold it
      (`delegation::facts`'s `title`), never `shared::row_title`'s cut
      at 80 (`../../pages/shared-behaviour.md`, 1, *A task's title on a line*);
      its state is the browser's terminal card's words
      (`shared::delegation_line`'s `state`), "Running", "Held",
      "Landed".
    - *a proposal* in the chat's subtree (`Chat::cards`): "✦",
      "Proposal" (`tui-signal`) and its title whole, its batch's first
      proposed task's words' first line, else its reason's first line
      (`shared::proposal_title`, of which `shared::proposal_line` is the
      browser's cut).
    - *No number and no kind:* "T3 · REPORT" are temper's own words
      for its delegations ("REPORT", "CHANGE", "VERDICT"), and a person
      reads a card's title and its state; the state, dim after the
      title, tells the card from the agent's text, so no word stands
      before the title. The number goes nowhere else in the TUI:
      `/chats` lists the person's chats, not the tasks their chats
      delegate (`README.md`, section 2, *A command's list*), and a
      delegated task's page is the web's, reached from the chat's page
      that `/open` opens. The browser's terminal card keeps "TN · KIND"
      and the cut at 80 (`../../pages/chat/terminal.md`, 1).
    - *At the window's edge:* the request asked for the title cut only
      at the window's edge, taking skein to cut a line's end; skein
      wraps a paragraph at its room instead (skein's `ui/screen.md`,
      5.1), so a title wider than the row goes on to the next at the
      card's indent, whole, and its state follows it. The TUI measures
      and cuts nothing.
    - *No act:* a card carries none: a proposal is accepted on the web.
      Placing each at the call that made it is later TUI work
      (`../../README.md`, section 5);
  - *a view,* printed, not drawn (`../../../draft/surfaces.md`, 11.5; the
    user, 2026-11-08): an agent's committed text is split at its `view`
    blocks by the domain's `views::parts`, as the browser's is (`../../pages/chat/conversation.md`, 3),
    its text parts read as Markdown and each view printed in its place,
    inside the entry's group as one block of it (*Its blocks stand
    apart*, above), its own rows as they stand below, so that no blank
    row comes between a path's stops or a card's lines, as lines of the terminal's own text with no
    picture, from the chat page's read of its address
    (`Chat::view`, `../../pages/chat/conversation.md`, 3, *Read when shown*). The words being written are
    read as they are until the turn commits. `view::printed`, the one
    function that prints a view, is what a chat's document calls too
    where the TUI draws one:
    - *a path:* a stop a paragraph, in the derivation's order (the
      wire's `stops`): its mark, then a space and its words as the
      derivation gives them, which the TUI never spells (they change
      with the page How work runs, `../../../draft/surfaces.md`, 13),
      then, where it has them, a space and its small words in brackets,
      as the web's text says them, "you (if protocol core)"
      (`../../../domain/forge/change/branch-path.md`, *Drawn apart*). The mark
      is the web's for its actor: a ring `○` for a person
      (`tui-signal`, the person's colour alone), a four-point star `✦`
      for an agent (no paint, the ink, as `../../../draft/surfaces.md`, 13,
      turns it), a small square `▪` for code (`tui-hint`). Code's stops
      stand four columns in, as they stand below the line on the web,
      their words in `tui-hint`. A branch's bar closes its part, four
      columns in: `┃` (`tui-faint`) and the branch's name, its words.
      Illustrative, a way:

      ```
      You approve
      An agent makes each change; nothing reaches main until you approve it.

      ○ you ask
      ✦ produce
          ▪ check
      ✦ repair
          ▪ check
      ○ you approve
          ▪ update
      ✦ resolve
          ▪ merge
          ┃ main
      ```

    - *a way:* its name (`tui-name`), and " · now" (`tui-hint`) on the
      way the project runs, as the browser says it (`ViewNow`); its line
      (`tui-hint`); a blank row; then its path;
    - *a proposal:* "Before" (`tui-head`) and its first path, a blank
      row, then "After" (`tui-head`) and its second, the view's words
      (`ViewBefore`, `ViewAfter`);
    - *a charter or a rule:* its card: its `name` (`tui-name`), its
      `who` (`tui-hint`), then its `facts` as terms, each its label and
      its value (skein's `Term` and `Description`);
    - *a `not_drawn`:* its words, a paragraph;
    - *asking or failed:* "Drawing ADDRESS…" (`tui-hint`) until the read
      answers, then the view's "Couldn't draw ADDRESS." where it was
      refused or failed, the browser's words (`ViewAsking`,
      `ViewFailed`);
    - *nothing to press:* a printed view carries no act, and a stop's
      card stays the web's (`../../pages/ask-temper.md`, 1, Ask temper's page).
  - *not drawn,* as in the browser's terminal: the speakers' names, the
    turns' times, a turn's opaque blocks, a run's beginning and end;
    and, the TUI's, a document's write, since the pane shows the draft
    and marks what the turn wrote (`design-session.md`, section 1), and "Being
    sent" and "Sent", the conversation showing the words.
  The terminal's notes follow the conversation, each in `tui-note`. On
  a chat in its own copy, a line saying what it is opens the
  conversation, and a line for each offer accepted follows its cards
  (`copy.md`, 3 and 5).
- **Every call shown** (the user's request of 2026-12-01, for a view of
  every call whole): Ctrl-t shows every run's calls, each with its
  result whole, on every conversation the TUI draws, a chat's, a
  design session's and a talk's alike, until it is pressed again. It
  is the TUI's state, `Tui::calls_shown`, for the TUI's run: nothing
  is stored, and it goes when the TUI closes. Ctrl-t works there
  whatever the box holds, whatever list stands and whatever the pane
  shows; elsewhere it does nothing, and the state stands for the next
  conversation. Ctrl-o stays the draft pane's (`design-session.md`,
  section 1). Illustrative, at 150 columns, at a run's end:

  ```
  ▸ see task 28860
    └  task 28860 · waiting to retry
       requested by: task 28859, jig's core children become private to the engine
       executor: a job, kind 6
       delegates: 0 live

  ✦ There are five goals in flight in fabrig. …
   ● Live · fabrig · Claude Opus 5.5                    every call shown · Ctrl-t hides them
  ```

  - *A run opens* into its calls, in order, each an entry of its own in
    the run line's place, its look (`tui-run`): "▸", the tool
    (`tui-name`), a space and its argument as the opened row names it
    (`../../pages/chat/conversation.md`, 1, *opened*), the row's cuts kept: "▸ see task 19176 tree".
  - *Its result,* under it where it has one, whole: "└", two spaces
    and the result's first line, then each further line on a row of its
    own, all in the line's dim; a failed call's first line after
    "failed: ", the whole result in `tui-run-failed`.
    - *Five columns in,* every row of every line, its first line's
      after "└  " and each line's wraps included, as the agent's
      bullets hang under their words (the user's request of
      2026-12-01). The indent is the rows' margin, never spaces in the
      result's text: the result is an item under `tui-result`, whose
      mark is "└" (`tui-faint`'s paint) with a gap of two columns
      (skein's `ui/screen.md`, 3, *a mark*), its first line beside the
      mark and each further line a paragraph hanging after the gap
      (skein's `ui/screen.md`, 5.3, *A mark*). A line wider than its
      room wraps as skein wraps a paragraph, within that margin
      (skein's `ui/screen.md`, 5.1). Illustrative, at 120 columns:

      ```
      ▸ see task 19179
        └  task 19179, A task's record keeps one part per kind of executor · a goal · idle
           report: The design is written and four steps are being built in order: the executor part with a person's and a
           procedure's state, then a hosted run, then an …
      ```
    - *What it holds:* what the run's turn holds, within the receiving
      bounds (`../../view.md`, 4), and no read is made for it: the
      call's result block (`Block::Result`'s `summary` in
      `Turn.messages[].blocks`: a text result as written, a typed one as
      jig's transcript decoder sums it up, `jig-protocol-transcript`'s
      `summary.rs`), else its outcome line (`Call.outcome`), else none.
      Bytes the engine withholds or never kept stay out. A `see`
      result's last line for the agent, "see: " and the addresses it
      offers ("see: task N · task N activity · task N tree"), is not
      drawn, nor are a result's trailing empty lines.
  - *While a run runs,* the call under way stands last, a call with no
    result, its "▸" blinking as the run's line's would (*a run of
    calls*, *The blink*); its time is not drawn.
  - *Not opened:* every other entry stands as it is. A call a card
    stands for stays its card, and a document's write stays undrawn
    (*not drawn*, above). An accepted `finish` is the agent's reply:
    the activity page gives its words as the turn's text (jig's
    `jig-protocol-transcript`, its finish reply), drawn as the agent's
    text, and its result, whose call no run holds, is not drawn.
  - *The quiet line* says so at its right, "every call shown" and
    "Ctrl-t hides them" (`README.md`, section 1, *The quiet line*).
    While the calls are folded and the conversation holds a run of
    calls (*a run of calls*, above), while it runs or once it has
    ended, it says "Ctrl-t shows every call" in their place, before
    " · 1 needs you", so that the key is found where it works (the
    user's request of 2026-12-01: "I saw no hint about it being
    available"); `/help` lists it too. A conversation with no run
    drawn has no hint, since Ctrl-t would open nothing; a call a card
    stands for and a document's write are no run. The hint stands
    wherever the shown words would, whatever the pane shows, and goes
    first in a narrow window, as they do (`README.md`, section 1, *A
    narrow terminal*). Illustrative, at 100 columns:

    ```
     ● Live · fabrig · Claude Opus 5.5 · high                    Ctrl-t shows every call · 1 needs you
    ```
  - *Departs from the browser,* whose opened run keeps an outcome's
    first line and never a result's body
    (`../../pages/chat/conversation.md`, 1, *opened*): the request asked the TUI for every
    call whole, and the browser stays as it is.
- **Reading back:** PgUp and PgDn page the body by its rows while the
  box keeps the focus (skein's `ui/screen.md`, 6.2); the body follows the
  conversation's end as it grows, until the person pages up, and again
  once they page down to it (`../../view.md`, 2 there). The window is the one the
  chat's page reads as it opens: earlier pages are not read as the head
  nears, since skein's screen reports no log edge yet (its section 10),
  and there is no "Latest ↓" (`../../README.md`, section 5).
  - *It opens whole* (draft-11's report of 2026-12-02: a chat reopened
    after its box restarted drew neither its request nor its earlier
    turns): the TUI's chat page asks the domain for its opening whole,
    so its reads go on past a screen and a half to the history's start,
    and stop only at the window's row or byte bound, a lasting read
    failure or a cursor that does not advance
    (`../../pages/chat/conversation.md`, 2, *Opening history*). A chat
    reopened then reads as it did: its request first, then every turn
    and reply in order, the window a TUI holds that followed the chat
    from its start, and no more. A design session, a chat with a draft,
    opens so too, and so does a role's talk (`talk.md`), the same chat
    page: it reads back to its thread's start within the window, and
    draws the lines after its opening alone.
  - *Past its window,* a chat of more than `document_bytes` (1,048,576
    bytes; no box's chat reaches it, `../../view.md`, 4), or one whose
    earlier read lastingly fails, opens at its latest lines without its
    request, as the browser's does until it reads back.
  - *Why not the request alone:* drawing the request above a window
    that lacks the chat's start would set it over replies to later
    words, with the turns between them unseen; a window read whole
    keeps the thread's order, which the browser's terminal draws.
- **The working row** (the user's request of 2026-12-01: "while
  waiting for a response from the LLM, we should render "Working",
  maybe in the bottom part of the screen so it doesn't move, like both
  claude and codex, with an indication of how much time is elapsing",
  and "leave a bit more blank between the last line of the agent and
  the prompt input bar"): the region `tui-working`, two rows just above
  the rule over the box, a blank one and under it the row. It stands on
  every conversation the TUI draws, a chat's, a design session's and a
  talk's, opened or not, whatever the chat's state, whether or not it
  holds words, whatever list stands and whatever the pane shows, so
  that the body keeps its rows and the conversation never moves for it;
  its blank row keeps the conversation's last line off the box. The
  launchpad and a place not yet started (`README.md`, section 2, *Not
  yet started*) have none. It is the running line's place
  (`README.md`, section 1), and says the first of these that holds:
  - *While the agent works,* the chat active as Home's rows word it
    (its status Starting, Writing, Tool or Working, where the browser's
    running line says "Working" or "Using tool X", `shared::running`):
    "✦" (`tui-running`'s mark, in the accent) and "Working" (the view's
    `RunningWork`, `tui-running`), then " · " and its time, then " · Esc
    stops it" (`tui-hint`). Illustrative:

    ```
    ▸ Listing goals, reading 6 tasks…

    ✦ Working · 23 s · Esc stops it
    ──────────────────────────── fabrig / can you print a… T29827 on dev.fabrig.ai ──
    ❯ Reply, or ← to leave.
    ```

    - *Its time,* in the run's words for a time, from "0 s": whole
      seconds under a minute, then whole minutes ("23 s", "2 min", the
      view's `WorkSeconds` and `WorkMinutes`). It runs from the
      person's words that started the run: the latest the thread
      holds, a words line a person sent (`c::Activity::Words` by a
      person, at its line's time) or, before any, the chat's request
      at its task's `made`, where no run end (`c::Activity::RunEnded`)
      follows them in the thread. Else, for a run no words of the
      person's started (a delegate's news woke it) or words the thread
      holds no line for yet, it runs from when this TUI first saw the
      agent working, which the TUI's state keeps for the conversation
      shown until the agent no longer works; nothing is stored.
    - *Its tick:* while the row says "Working", the chat's view ticks
      at the start of each whole second of its time, and at no other
      time for it, so the time moves once a second; the blink keeps its
      own ticks (*a run of calls*, *The blink*), the view ticking at the
      earlier.
    - *Esc stops it* stands where Esc stops the agent's turn (*Leaving
      and stopping*, below): not on a talk, where `/pause` is not
      offered, and not while a list or a reply's choices stand, where
      Esc closes them first.
    - *A narrow window:* where the row is wider than the window's
      columns, " · Esc stops it" is left out first, then the time, so
      that the row never wraps.
  - *While the chat waits,* the agent not working but the browser's
    running line standing (`shared::running`): "✦" and its words,
    "waiting on 1 delegate", "Waiting for an account" (`tui-running`),
    as the running line said them, with no time and no hint.
  - *Once the reply has ended,* the agent not working and the thread
    holding a run end after the person's latest words: "Worked for 1
    min" (`tui-hint`, no mark), the whole time from those words to the
    latest run end after them, in the run's words for a time, until the
    next send: a words line being sent ends it, the row standing empty
    until the agent works. No "✻", which is Claude Code's, and "Worked",
    not its "Cooked" (the user, 2026-12-01).
  - *Otherwise* the row is empty.
  - *Its words* are the view's where the view has them, "✦",
    "Working", a time's, the waiting words, and the TUI's own phrases
    otherwise, "Worked for TIME" and "Esc stops it". This row alone says
    the agent works (the decision of 2026-12-01): the conversation has no
    indicator of its own, not even before the first word or call of a
    turn; the browser keeps its three dots there.
- **The foot:** the working row, the box, "Reply, or ← to leave.", and the quiet line,
  "paused · a message resumes it" on a chat the person paused. On a
  chat that has ended the box takes commands alone, its placeholder
  "/new starts another chat, or ← to leave.", and words that are
  no command note "This chat is closed. /new starts another.", the
  root's note (`../../pages/chat/terminal.md`, 1, *The box*).
- **Leaving and stopping** (the user's word of 2026-11-27): Left at the
  box's start goes to the launchpad as `/new` does, the box's words
  kept with the chat for when the person comes back, and the list's
  focus on the chat's row there, so that Enter comes straight back
  (`launchpad.md`, 7, *Back from a chat*); Esc, with no list
  standing, stops the agent's turn at once, as `/pause` does, where
  `/pause` is offered, and leaves nothing (`README.md`, section 1, *←
  at its start*, *Esc* and *Its words kept*).
- **Closing** (the user's request `tui-18`, 2026-11-15: "when entering
  /close we should go back to the dashboard"): "Close" taken on
  `/close`'s list (`README.md`, section 2, *A command's list*) sends the
  close as before, `Act::Confirm`, and the TUI's state keeps the chat as
  closed by the person, from then until the root's answer to that close.
  On a chat in its own copy, `/close` asks first while it has work, and
  moves that work to the person (`copy.md`, 9).
  - *Answered done,* the host goes to the launchpad, `Went(Home {
    project })`, the chat's project, as leaving a talk does (`talk.md`,
    section 1, *Leaving*), and gives the notice (`README.md`, section 1,
    *The notice*) "Closed TN · TITLE", the chat's number and title as
    `/chats` lists them (`shared::chats`), " · TITLE" left out where the
    chat has none. Where you left off no longer lists it, from that
    frame on (`launchpad.md`, 4).
  - *Answered otherwise,* refused or lost, the chat stays, as it does
    today, and the state keeps it no longer.
  - *Left first:* another screen gone to before the answer, by `/new`,
    Left at the box's start, `/chats` or a list's choice, clears it, and the answer then moves
    nothing and gives no notice.
  - *Not closing:* "Keep it open" stays on the chat. A chat closed
    otherwise, by someone else or from the browser while the TUI shows
    it, keeps its closed foot (*The foot*, above): the person didn't ask
    to leave, and may read how it ended (the request left this to the
    designer).
- **Renaming** (the user's request of 2026-12-02: "`/rename` also works
  inside a chat"): `/rename`, the TUI's own, offered on a chat where its
  bar offers Rename (`../../pages/chat/README.md`, 1, *Renaming a
  chat*), pressed or sent whole, opens the root's rename of the chat, as
  the browser's Rename does: the box holds the chat's name to edit, its
  name where it has one, else its heading's short form, the caret at its
  end, and while the box is empty its placeholder says "New name for TN
  · Enter renames · Esc keeps it", TN the chat's number. The words the
  box held are kept aside and come back after, as leaving a box keeps
  them (`README.md`, 1, *Its words kept*).
  - *While renaming,* the box's words are the name: no command's list
    opens and nothing is sent as a message, words that begin with "/"
    among them. Enter renames, the rename's save: an empty name, or one
    unchanged, sends nothing and ends the rename, keeping the name. Esc
    keeps the name: the rename ends, nothing is sent, and no turn
    stops. Leaving the screen ends it, sending nothing.
  - *Answered renamed,* the rename ends, the box has its words back, and
    the rule above the box draws the new name once the chat's chip
    brings it. *Refused,* the rename stays, the box keeping the words,
    and the notice says why, the refusal in the view's words
    (`chats::outcome_text`).
  - The same rename runs on the launchpad from a chat's row
    (`launchpad.md`, 7, *On a chat's row*).

## 2. The chat's question

Illustrative (the request's 04):

```
❯ Answer it with a comma

────────────────────────────────────────────── Hello / What landed… T2 on box ──
❯
────────────────────────────────────────────────────────────────────────────────
Answer csv-export's question with "Comma"?
❯ 1. Answer Comma
  2. Answer Semicolon
  3. Tell it something else
```

- **Which:** while a chat waits on the person, the root reads its
  subtree's questions (`../../pages/chat/terminal.md`, 1, *A goal's question*), and the TUI draws the
  first the browser's terminal would, one the person may answer
  (`shared::question`), in the region `tui-list`, while the box is
  empty, no other list stands and the person has not set it aside.
- **Its list:** an options menu after the box, its question line as the
  head (`tui-list-head`), then its parsed choices numbered "1. ", "2. ",
  the recommended one first and active and the others in their order,
  then "Tell it something else". With no parsed choice, its question
  line and "Tell it something else" alone.
- **Choosing** answers it as Needs you does (`needs::Act::Choose`, the
  choice's words).
- **"Tell it something else,"** or Esc, or words typed, sets the list
  aside for that question: the box shows "Reply" again, and while the
  question stands, Enter on the box's words that are no command answers
  it in those words, as Needs you's reply does (`needs::Act::OpenReply`,
  `Act::CardWords`, `needs::Act::SendReply`), and clears the box. A
  refusal is drawn under the box in the view's words. Another question
  draws its list again.
- **Departs from the browser's terminal,** which keeps the choices'
  order, marks the recommended one selected where it stands and ends
  with "Later": the TUI puts the recommended choice first and "Tell it
  something else" last, as `../../../draft/tui.md`, section 3 asks, and has no
  Later, since the box is there for an answer in the person's words.

## 3. Open questions

- **A delegate's words** keep "TN · " before them (section 1, *a
  delegate's words*) while its card names no number (section 1, *a
  card*): whether they name their task otherwise, by its title, is
  open; the request of 2026-11-18 asked about the card alone.
- **A quote's lines** stand apart, a blank row between each two (section
  1, *Its blocks stand apart*), since skein's reader makes each `> `
  line a quote of its own (skein's `ui/markdown.md`): whether a quote's
  lines join one block is skein's reader's to decide, and the request of
  2026-12-01 named none.
