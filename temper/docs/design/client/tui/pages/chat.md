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

─────────────────────────────────────────────── What landed… · 26% of context ──
❯ Reply
────────────────────────────────────────────────────────────────────────────────
 ● Live · Hello · Claude Opus 5.5 · high                            1 needs you
```

The person's words lie on the band (`../theme.md`, 2, *The band*),
which a frame's text doesn't show.

- **Its chat:** the root's, `Chat { task }`: its task, its thread, the
  call under way, its delegations and its proposals, as the root's chat
  page holds them (`../../pages/README.md`, `Chat { task }`; `pages().chat()`).
- **The rule above the box** carries the chat's title, aligned to its
  end, as Claude Code's is: the box region's level-1 heading, which
  skein draws in its top rule (skein's `ui/screen.md`, 5.2), its parts
  each aligned to the end (`tui-rule-title`), so that they end two
  glyphs across before the rule's end: the title (`tui-name`), then
  " · " (`tui-faint`) and "N% of context" (`tui-hint`) when known. The
  look request `tui-chat-title-below` (2026-11-08) moved the title from a
  top line, freeing the screen's first row for the conversation. No
  "✦", task number, engine place or project; when the task read is
  refused, its number "TN" stands as the title. The quiet line names
  the project, and `/open` reaches the chat on the web with its number.
  - *The title:* the chat's short heading as the browser's bar shows it,
    its name where it has one (`../../pages/chat/README.md`, 1, *A
    chat's heading is short*, *A chat's name*; `shared::heading`), cut to at
    most 20 characters: whole where it has 20 or fewer; else its words
    from the start, as many as fit with "…" after them in 20, its
    trailing spaces dropped, then "…" ("What can you tell…"); where its
    first word alone does not fit, its first 19 characters and "…". A
    character is a Unicode scalar value.
  - *The context figure* uses `Thread::latest_usage` (jig's
    `client/domain/client/conversations.md`, 2). Add the newest
    ordinary turn's input, cache reads, cache writes and output; divide
    100 times that sum by the model's window, rounding down without a
    cap. Use `MeModel.window` from the project's offered models by name:
    the model in the quiet line's picker, or, with no picker, the model
    in `Thread.latest_llm`. With no ordinary turn, all four counts zero,
    or no matching nonzero window, leave the figure out. It updates as
    turns commit, even mid-run, and stays while reading back. If a smaller
    model is chosen, it can read over 100% before the next turn compacts.
    It is not the agent's compaction threshold.
  - *A narrow terminal:* if the title, separator, figure and six spare
    columns don't fit, leave the separator and figure out together.
    If the title still doesn't fit, skein leaves it out, whole
    (skein's `ui/screen.md`, 5.2).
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
    person sent: "❯", then each paragraph (`tui-said`), on the band
    across the row, the conversation's width, in the terminal's own
    text colour after an accent, bold "❯", on every terminal, so that
    they stand out as Claude Code and Codex draw a prompt (the user's
    request of 2026-12-05; `../theme.md`, 2, *The band*): the band on
    their rows alone, none above or below them, the blank rows between
    entries as they are;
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
    *Its headings*). Strong runs are bold and emphasis runs italic;
    inline code is teal, with no backticks; a fenced block stands behind
    a faint bar, coloured by its language where skein's lexer knows it;
    a diff's lines are green and red; a link's label is in the accent
    and underlined, its address faint after it; a quote's bar is faint
    and its words italic; a bullet is faint (`../theme.md`, 2, *Inline
    Markdown*). The words being written are read inside the same group,
    with the same paints while they grow. Illustrative, the user's mock
    of 2026-12-05, each line's paints named at its end:

    ```
    ✦ The key includes RUSTFLAGS, and CI sets -C debuginfo=1     code teal
      only on x86_64. See the cache doc and tools/kache/key.rs:  link accent

      ▎fn key(flags: &str) -> Key {                              bar faint, fn violet
      ▎    // the target's flags are part of the key             comment dim italic
      ▎    Key::of("rustflags", flags)                           string gold
      ▎}

      ▎- RUSTFLAGS: "-C debuginfo=1"                             red
      ▎+ RUSTFLAGS: ""                                           green

      ▎ Both runners then share one key.                         bar faint, italic
    ```

    The mock shows a link's label alone; its address stays after it,
    faint (the user's word of 2026-12-05), since the terminal makes no
    link a person can open, and the address is otherwise lost to them;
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
    in the same place, and only the block goes. While they are the
    conversation's last line, the working row steps aside for them
    (*The working row*, *It steps aside*, below);
  - *a delegate's start and end* (the user's request of 2026-12-05: the
    conversation keeps its history, once, in time order): a delegate
    shows in the conversation where something happened to it, never at
    its end, a line each, "✦" (`tui-agent`), then words in `tui-hint`
    and its title whole, the task's words' first line as its card's
    facts hold it (`delegation::facts`'s `title`), wrapping at the
    entry's indent as skein wraps a paragraph (skein's `ui/screen.md`,
    5.1), never `shared::row_title`'s cut at 80
    (`../../pages/shared-behaviour.md`, 1, *A task's title on a line*):
    - *its start,* at the call that made it, a call that did not fail
      whose tasks `delegation::delegated` or, for a way's `start`,
      `delegation::started` reads, in the call's place among its turn's
      blocks, ending the run before it as a card's call did: "Started "
      and its tag in a line's form (`waiting.md`, 3, *Its tag*), ": ",
      then its title: "✦ Started a goal: Get the after-landing test
      suite green". A call that made several draws one each, in its
      order.
    - *its end,* at the first of the window's lines that carries its
      result: a result block whose summary has its "Result from task
      N:" (`delegation::results`) or the chat's heard result from it
      (`delegation::heard`), in that line's place: "The ", its tag bare,
      " ended: ", its title, then " · " (`tui-faint`) and its state as
      a card says one that ended (`shared::delegation_line`'s `state`,
      `tui-hint`), "Landed", "Completed", "Failed", "Cancelled", "Ended":
      "✦ The goal ended: Get the after-landing test suite green ·
      Landed". Drawn once its own document says it has ended, and never
      while it lives.
    - *Once, in time order:* each is drawn once, at its anchor among the
      conversation's lines, and scrolls up with them; nothing of a
      delegate is drawn after the conversation's last line, nor drawn
      again under a newer turn, nor changed once drawn. Its facts are
      the delegate's document as `Chat::delegation` reads it: until it
      arrives, the call stays a call of its run and the result line is
      what it was. A delegate whose anchors the window does not hold, or
      a talk does not draw, before its opening (`talk.md`, 1, *The
      conversation*), shows nowhere in the conversation: the chat's list
      has it (`waiting.md`, 2). While it lives, the waiting row says it
      (`waiting.md`, 1).
    - *No number and no kind:* "T3 · REPORT" are temper's own words for
      its delegations, and a person reads what it is and its title. The
      number goes nowhere in the TUI: the launchpad's Chats lists the
      person's chats, not the tasks their chats delegate
      (`launchpad.md`, 4), and a delegate's page is the web's, which the
      chat's list opens (`waiting.md`, 2). The browser's terminal card
      keeps "TN · KIND" and the cut at 80
      (`../../pages/chat/terminal.md`, 1).
  - *a card,* a proposal in the chat's subtree (`Chat::cards`), a
    paragraph each, after the conversation's lines in the order the page
    holds them: "✦", "Proposal" (`tui-signal`) and its title whole, its
    batch's first proposed task's words' first line, else its reason's
    first line (`shared::proposal_title`, of which
    `shared::proposal_line` is the browser's cut), wrapping as a
    delegate's line does. It carries no act: a proposal is accepted on
    the web, or in a talk in place (`talk.md`, 1, *A proposal in
    place*). Placing it at the call that proposed it is later TUI work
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
      land · as it runs now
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

    - *a way:* its name (`tui-name`), then in `tui-hint` the browser's
      words after it, " · as it runs now" where `current` holds and
      " · not landed yet" otherwise (`../../pages/chat/conversation.md`,
      3, *Drawn*); its line (`tui-hint`); a blank row; then its path,
      as a path prints. The TUI has no How work runs page
      (`README.md`), so this print is its drawing of a way, a chat's
      copy's and the one the project runs alike;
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
  - *a turn's time* (the user's request of 2026-12-04, as Codex 0.169.0
    leaves "Worked for 18s • 10:02 PM" and Claude Code 2.1.337 "✻
    Churned for 24s · done 10:18 PM"): at each run end the conversation
    holds (`c::Activity::RunEnded`), in its place in the thread's order,
    so under the run's last words, a line "Worked for TIME · HH:MM" in
    `tui-hint`, with no mark: the TUI's "Worked for TIME"
    (`Word::WorkedFor`), " · " and the clock. One stands for each run
    end, on a chat's conversation and a talk's alike, as long as the
    thread holds it, so a chat reopened or read back keeps every one.
    A run that changed a copy's files has its row before it (`copy.md`,
    10). Illustrative:

    ```
    ✦ Three changes landed between 22:10 and 06:40.

    Worked for 18 s · 22:18

    ❯ Which one waits on me?
    ```

    - *TIME,* the run's length, from its start to its end's time, in
      the run's words for a time ("18 s", "2 min"; *The working row*,
      *Its time*). Its start is that of the working row's time, read
      among the lines after the run end before it (or from the
      window's start): the latest words line a person sent there, at
      its line's time; else, before any, the chat's request at its
      task's `made`, where the window holds the chat's start and no run
      end comes before (not on a talk); else the run's beginning
      (`c::Activity::RunBegan`) there, for a run that no words of the
      person's started. A run end whose start the window doesn't hold
      has no line.
    - *HH:MM,* the run end's time on the view's clock, in the view's
      zone (`TimeForm::Clock`), as a talk's head says its Now's time
      (`talk.md`, section 1, *its Now*).
    - *Why a line:* the working row no longer says "Worked for" once
      the agent stops (*The working row*): the line says it where the
      turn ended, and stays.
  - *a run's end without a reply,* stopped, refused, at its limit,
    failed or lost: a line in its "Worked for" line's place, in
    `tui-hint` (`run-end.md`);
  - *a turn's thinking:* "∴" and its summary, before the turn's words
    and calls, while Config shows it or Ctrl-t (`thinking.md`);
  - *not drawn,* as in the browser's terminal: the speakers' names, the
    turns' times, a turn's opaque blocks, a run's beginning, and its
    end but as its time or its line (above);
    and, the TUI's, a document's write, since the pane shows the draft
    and marks what the turn wrote (`design-session.md`, section 1), and "Being
    sent" and "Sent", the conversation showing the words.
  The terminal's notes follow the conversation, each in `tui-note`. On
  a chat in its own copy, a line saying what it is opens the
  conversation, and a line for each offer accepted follows its cards
  (`copy.md`, 3 and 5).
- **Every call shown** (the user's request of 2026-12-01, for a view of
  every call whole): Ctrl-t shows every run's calls, each with its
  result whole, on every conversation the TUI draws, a chat's and a talk's alike, until it is pressed again. It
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
  - *Not opened:* every other entry stands as it is. A call a
    delegate's start line or a card stands for stays that line, and a document's write stays undrawn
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
    drawn has no hint, since Ctrl-t would open nothing; a call a start
    line or a card stands for and a document's write are no run. The hint stands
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
  box keeps the focus (skein's `ui/keys.md`, 2); the body follows the
  conversation's end as it grows, until the person pages up, and again
  once they page down to it (`../../view.md`, 2 there). There is no
  "Latest ↓" (`../../README.md`, section 5).
  - *It opens at its end* (the user's request of 2026-12-05, on a slow
    link: "load the end of the conversation and draw it immediately, in
    the background keep downloading some more, say a few pages"): the
    page reads its history from the end, one page a read, the engine's
    page, `documents.rows` activity rows within `core.load_bytes`, 2
    rows and at most 131,072 bytes where temper sets the engine up
    (`../../../protocol/setup/init.md`, 4), a turn of a few kilobytes a
    row as a rule; the TUI asks no size. Its lines are drawn at their
    end in one frame once they fill the body or hold the chat's start,
    so that no page lands under a short first one; the head and the box
    stand meanwhile. Nothing else is waited on or asked first: not the
    copy's reads, Needs you or the launchpad's documents.
  - *The lead,* read behind it: earlier pages, one at a time, while
    fewer than three screens of rows lie above the body's top row, the
    host's `Focus::scroll` against three times its `Focus::rows`
    (skein's screen reports no log edge yet, its `ui/screen.md`, 10),
    each asked only while no other read of the page is out, so that the
    lines in view have their views and cards first. A PgUp, a scroll or
    a resize that eats into the lead reads on until it is whole again.
    Reading stops at the chat's start, the window's bound (1,048,576
    bytes, `../../view.md`, 4), a lasting failure or a cursor that does
    not advance (`../../pages/chat/conversation.md`, 2, *Opening
    history*). Three screens, as a page costs a read's round trip and
    a few kilobytes, and PgUp moves a screen less a row: a person
    paging back meets lines already read.
  - *Loading earlier turns…:* while an earlier page remains, the
    conversation's first row says so (`tui-hint`), seen only once the
    person pages past what has come; "Couldn't load earlier turns."
    after a lasting failure. With the chat's start held, its request
    heads it.
  - *Its place kept* (the user's report of 2026-12-05: "when returning
    to a chat, the transcript jumps a bit around"): nothing drawn moves
    unless the person pages or new lines arrive at the end. Each entry
    is a keyed item (skein's `ui/tree.md`, 1.4), keyed by its first
    line's position in the thread, and while the person reads back
    skein's screen keeps the entry at the body's top row on that row as
    rows above it are added, grow or shrink (skein's `ui/screen.md`,
    5.2, *A place read back*): a page landing above, the head's status
    read again, a resize by a row, as Emacs's echo area makes one;
    following the end, the last rows stand. A page landing under the
    person's eyes lies above what they read, the loading row going. A
    document that arrives again unchanged draws the same frame.
  - *Past its window,* a chat of more than its window, or one whose
    earlier read lastingly fails, shows its latest lines without its
    request, as the browser's does: a request drawn above a window
    lacking the chat's start would set it over replies to later words.
  - *The prompt pinned* (the user's request of 2026-12-05, as Codex
    0.169 keeps a prompt that scrolled off on the top row): once the
    person's words an answer replies to have scrolled above the
    conversation's top row, the top row shows them instead: "❯ " and
    their first line, on the band, cut to one row with "…" where longer.
    Which words: those of the turn at the conversation's top row, the
    last person's words, the chat's request among them, whose first row
    lies at or above the row the conversation would show first, so that
    paging up pins the prompt of the turn being read; none where that
    first row is the top row itself, the words in view, nor above the
    chat's first words. It is a row of the conversation's own, taken
    from it, never covering one: the conversation shows one row fewer
    under it, the same rows from the top while the person reads back
    and its newest rows while it follows its end. It is on the
    conversation alone, a chat's or a talk's (`talk.md`), never on the
    draft at all, and at half on the conversation's half, the pane
    keeping its rows. `tui-said` pins (`../theme.md`, 2, *Its tokens*),
    skein's screen lays it (skein's `ui/screen.md`, 3 and 5.2), and the
    TUI keeps no state for it. Illustrative, reading a long answer:

    ```
    ❯ hello, the autonomy dial milestone has recently landed, I'd like to tweak the defaults for fabri…

      Still reaches you whatever you set:

      • product choices and budgets;
    ```
- **The working row** (the user's request of 2026-12-01: "while
  waiting for a response from the LLM, we should render "Working",
  maybe in the bottom part of the screen so it doesn't move, like both
  claude and codex, with an indication of how much time is elapsing",
  and "leave a bit more blank between the last line of the agent and
  the prompt input bar"; and of 2026-12-04, from Claude Code 2.1.337
  and Codex 0.169.0 driven side by side): a blank row, then the row,
  on every conversation the TUI draws, a chat's and a talk's, opened or
  not. The launchpad and a place not yet started (`README.md`, section
  2, *Not yet started*) have none. It is the running line's place
  (`README.md`, section 1), and says the first of these that holds:
  - *Where it stands* (the user's word of 2026-12-04, in place of the
    rule of 2026-12-01 that it stood on every conversation so that the
    conversation never moved for it): it follows the conversation, as
    Codex draws it in a terminal's normal screen. Its blank row and the
    row are the body's last lines, unplaced, after the conversation,
    its proposals' cards and its notes, so that while the conversation is shorter
    than the body the row sits one blank row under its last line and
    moves down as lines arrive, and once it fills the body, the body
    following its end (*Reading back*, above), the row stands just
    above the rule over the box, the blank row above it, where it stood
    before. Where the row says nothing its blank row stands alone, so
    that the conversation's last line never meets the box.
    Illustrative, a short conversation:

    ```
    ❯ What landed overnight?

    ▸ Listing changes, reading 3 changes…

    ✦ Working · 6 s · Esc stops it




    ───────────────────────────────────────────────── What landed… · 26% of context ──
    ❯ Reply
    ```

    - *Reading back,* the row is the conversation's end: paging up
      leaves it under the window until the person pages down to it, as
      a terminal's own scrollback does under Codex and Claude Code. Esc
      does what it does all the same (*Leaving and stopping*, below).
    - *Where the conversation isn't drawn,* an Ask temper chat's draft
      at all (`design-session.md`, section 1, *The pane's states*), the
      same blank row and row stand above the rule over the box, in the
      region `tui-working` (`../theme.md`), as they stood before.
  - *While it waits on its own command* (the user's request of
    2026-12-05: "I didn't see that the agent was waiting"): while the
    run's state names a background command it started still running
    (`RunState.background`, `jig/docs/design/domain/engine/views.md`,
    6), the row says so in place of "Working", as below but for its
    words and time: "Waiting on: " and the command's description, where
    one runs and its call gave one, "Waiting on a command it started"
    where it gave none, "Waiting on 2 commands it started" for more;
    its time from the oldest's `began`; cut at a word to the row
    (`thinking.md`, 2, *Cut at a word to the row*).
  - *While the agent works,* the chat active as Home's rows word it
    (its status Starting, Writing, Tool or Working, where the browser's
    running line says "Working" or "Using tool X", `shared::running`):
    its mark (*Its mark moves*, below), a space and "Working" (the view's
    `RunningWork`, `tui-running`), or the newest thinking's heading
    where it shows (`thinking.md`, 2), then " · " and its time, then what
    Esc does (*What Esc does*, below), " · Esc stops it" or " · Esc
    folds the pane" (`tui-hint`). Illustrative:

    ```
    ▸ Listing goals, reading 6 tasks…

    ✶ Working · 23 s · Esc stops it
    ───────────────────────────────────────────────────────────── can you print a… ──
    ❯ Reply, or ← to leave.
    ```

    - *Its mark moves* (the user's request of 2026-12-04, as Claude
      Code's spinner cycles "· ✢ * ✶ ✻ ✽"): it cycles through the
      frames "✦ ✶ ✷ ✸ ✹ ✸ ✷ ✶", a star growing its points and shedding
      them, a frame each 150 ms (`limits::TWINKLE`), 1.2 s a cycle, so
      that the row looks alive between the seconds of its time. The
      frame is the wall clock's: the frame numbered by whole periods of
      150 ms since the epoch, modulo 8, as the blink's phase is the
      wall clock's (*a run of calls*, *The blink*). Each glyph is one
      column wide (`skein_ui_screen::width`), in the accent
      (`tui-signal`), the row's first cell, its words after a space,
      so they never move. The waiting row's "✦" stands still.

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
    - *Its tick:* while the row is drawn saying "Working", the chat's
      view ticks at the earlier of the next frame's start and the start
      of the next whole second of its time, and at no other time for
      it, so the mark moves each 150 ms and the time once a second;
      while it steps aside, or says anything else, the view ticks for
      none of it. The blink keeps its own ticks, 600 ms apart, unchanged
      (*a run of calls*, *The blink*), the view ticking at the earliest.
    - *It steps aside while the agent's words are being written* (the
      user's request of 2026-12-04): while the conversation's last line
      is the words being written (*the words being written*, above),
      their end block drawn and no run's line after them, the row is
      not drawn: its blank row stands, and the growing text, which is
      itself the sign of life there, as in Claude Code and Codex, takes
      the row's place. It comes back as soon as the text ends and the
      agent goes on: a run's line drawn after the text, for a call under
      way (*a run of calls*, *While it runs*), the text committed, or
      the agent no longer working. Where the conversation isn't drawn
      the row never steps aside. Esc does meanwhile what it always
      does (*Leaving and stopping*, below); its hint goes with
      the row and stands nowhere else then: the row stood with it before
      the first words and comes back at the next call, and the quiet
      line keeps its right for Ctrl-t's hint (*Every call shown*,
      above). The request left that place to the builder.
    - *What Esc does* (the user's request of 2026-12-05): " · Esc folds
      the pane" while the chat's pane is open, at half or at all
      (`design-session.md`, 1, *Esc*), where Esc folds it first; " · Esc
      stops it" once it is folded, or on a chat with no pane to show,
      where Esc stops the agent's turn (*Leaving and stopping*, below).
      Neither on a talk, where `/pause` is not offered and no pane
      shows, nor while a list or a reply's choices stand, where Esc
      closes them first.
    - *A narrow window:* where the row is wider than the window's
      columns, the Esc words are left out first, then the time, so
      that the row never wraps.
  - *While the chat waits,* the agent not working but the browser's
    running line standing (`shared::running`): "✦" and its words,
    as the running line said them (`tui-running`), with no time and no
    hint. The worker tool startup wait has its own words in the running
    line (`../../pages/chat/terminal.md`, 1, *The running line*); it does
    not say "Waiting for an account". The working row says nothing for
    a wait on the chat's delegates, "waiting on 1 delegate"; the waiting
    row above the box shows that wait instead (`waiting.md`, 1).
  - *Otherwise* the row says nothing, its blank row standing alone.
    Once the agent stops, the row no longer says how long it worked: a
    line of the conversation says it where the turn ended, and stays
    (*a turn's time*, above). No "✻", which is Claude Code's, and
    "Worked", not its "Cooked" or "Churned" (the user, 2026-12-01).
  - *Its words* are the view's where the view has them, "✦",
    "Working", a time's, the waiting words, and the TUI's own phrase
    otherwise, "Esc stops it" and "Esc folds the pane". This row says the agent works (the
    decision of 2026-12-01), and the words being written say it while
    they grow: the conversation has no indicator of its own, not even
    before the first word or call of a turn; the browser keeps its three
    dots there.
- **The foot:** the box, "Reply, or ← to leave." ("Send anything to
  carry on, or ← to leave." after a run's end that asks it, `run-end.md`,
  2), and the quiet line,
  "paused · a message resumes it" on a chat the person paused. On a
  chat that has ended the box takes commands alone, its placeholder
  "/new starts another chat, or ← to leave.", and words that are
  no command note "This chat is closed. /new starts another.", the
  root's note (`../../pages/chat/terminal.md`, 1, *The box*).
- **Its commands** (`README.md`, section 2, *Offered*), each where
  offered: `/model`, `/effort`, `/speed`, `/pause`, `/close` and
  `/start-over`, then `/new`, "Start a new chat", `/waiting`, `/open`,
  `/rename`, `/web` in front of a box, `/theme`, `/help` and `/quit`;
  no `/chats` and no `/tell` (the user's request of 2026-12-05).
- **Leaving and stopping** (the user's word of 2026-11-27): Left at the
  box's start goes to the launchpad as `/new` does, the box's words
  kept with the chat for when the person comes back, and the list's
  focus on the chat's row there, so that Enter comes straight back
  (`launchpad.md`, 7, *Back from a chat*). Esc does the first of these
  that holds (the user's request of 2026-12-05): a standing list or a
  reply's choices it closes or sets aside, as before; an open pane, at
  half or at all, it folds (`design-session.md`, 1, *Esc*); else it
  stops the agent's turn at once, as `/pause` does, where `/pause` is
  offered, and leaves nothing (`README.md`, section 1, *← at its
  start*, *Esc* and *Its words kept*). So with the pane open while the
  agent works, as it opens by itself at a copy's first change
  (`copy.md`, 10), Esc folds it and a second Esc stops the turn.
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
    `shared::chats` gives them, " · TITLE" left out where the
    chat has none. Chats no longer lists it among its open chats, from
    that frame on (`launchpad.md`, 4).
  - *Answered otherwise,* refused or lost, the chat stays, as it does
    today, and the state keeps it no longer.
  - *Left first:* another screen gone to before the answer, by `/new`,
    Left at the box's start or a list's choice, clears it, and the answer then moves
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
  - The same rename runs on the launchpad on a chat's row, the row's
    title its field (`keys.md`, 4).

## 2. The chat's question

Illustrative (the request's 04):

```
❯ Answer it with a comma

─────────────────────────────────────────────── What landed… · 26% of context ──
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
  delegate's words*) while its start and end lines name no number
  (section 1, *a delegate's start and end*): whether they name their
  task otherwise, by its title, is open; the request of 2026-11-18
  asked about the card alone.
- **A quote's lines** stand apart, a blank row between each two (section
  1, *Its blocks stand apart*), since skein's reader makes each `> `
  line a quote of its own (skein's `ui/markdown.md`): whether a quote's
  lines join one block is skein's reader's to decide, and the request of
  2026-12-01 named none.
