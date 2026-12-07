# The working row

The row at the end of a conversation the TUI draws, a chat's
(`chat.md`) or a talk's (`talk.md`): that the agent works and for how
long, or why the chat waits.

## 1. The working row

The working row (the user's request of 2026-12-01: "while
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
  following its end (`chat.md`, 1, *Reading back*), the row stands just
  above the rule over the box, the blank row above it, where it stood
  before; so it stands too under lines that sit at the body's bottom
  while earlier ones are read (`chat.md`, 1, *At the body's bottom*).
  Where the row says nothing its blank row stands alone, so
  that the conversation's last line never meets the box.
  Illustrative, a short conversation with usage from a recorded turn:

  ```
  ❯ What landed overnight?

  ▸ Listing changes, reading 3 changes…

  ✦ Working · 6 s · Esc stops it




  ─────────────────────────────────── What landed… · 76,809 tokens (window unknown) ──
  ❯ Reply
  ```

  - *Reading back,* the row is the conversation's end: paging up
    leaves it under the window until the person pages down to it, as
    a terminal's own scrollback does under Codex and Claude Code. Esc
    does what it does all the same (`chat.md`, 1, *Leaving and stopping*).
  - *Where the conversation isn't drawn,* an Ask temper chat's draft
    at all (`design-session.md`, section 1, *The pane's states*), the
    same blank row and row stand above the rule over the box, in the
    region `tui-working` (`../theme.md`), as they stood before.
  - *Before the conversation's first lines* (the user's finding of
    2026-12-06), the row stands under "Loading the conversation…", the
    conversation's one row then, at the body's bottom (`chat.md`, 1,
    *Before its first lines*), and says what it says below, "Working"
    among it; the catch-up words stay a kept chat's alone, which has
    its lines from the first frame.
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
    wall clock's (`chat.md`, 1, *a run of calls*, *The blink*). Each glyph is one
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
    (`chat.md`, 1, *a run of calls*, *The blink*), the view ticking at the earliest.
  - *It steps aside while the agent's words are being written* (the
    user's request of 2026-12-04): while the conversation's last line
    is the words being written (`chat.md`, 1, *the words being written*),
    their end block drawn and no run's line after them, the row is
    not drawn: its blank row stands, and the growing text, which is
    itself the sign of life there, as in Claude Code and Codex, takes
    the row's place. It comes back as soon as the text ends and the
    agent goes on: a run's line drawn after the text, for a call under
    way (`chat.md`, 1, *a run of calls*, *While it runs*), the text committed, or
    the agent no longer working. Where the conversation isn't drawn
    the row never steps aside. Esc does meanwhile what it always
    does (`chat.md`, 1, *Leaving and stopping*); its hint goes with
    the row and stands nowhere else then: the row stood with it before
    the first words and comes back at the next call, and the quiet
    line keeps its right for Ctrl-t's hint (`every-call.md`,
    1). The request left that place to the builder.
  - *What Esc does* (the user's request of 2026-12-05): " · Esc folds
    the pane" while the chat's pane is open, at half or at all
    (`design-session.md`, 1, *Esc*), where Esc folds it first; " · Esc
    stops it" once it is folded, or on a chat with no pane to show,
    where Esc stops the agent's turn (`chat.md`, 1, *Leaving and stopping*).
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
- *While a kept chat catches up* (`kept-chats.md`, 3, the user's
  request of 2026-12-06), until the chat opened from its kept window has
  caught up once. Its words are in `tui-hint`, with no mark and no time,
  like "Loading earlier turns…" at the conversation's top (`chat.md`, 1,
  *Reading back*). This case comes after the agent's work and the
  chat's wait, so that "Working" still says first that lines are
  coming:
  - "Checking for newer turns…" from the first frame until the task's
    document first comes, a round trip whether or not anything is newer;
  - "Loading newer turns…" while the tail is read, until it meets the
    kept end or replaces the window;
  - "Couldn't load newer turns." after a lasting failure of that read,
    until a later read of the end succeeds.

  Once the chat has caught up the row says nothing, and the
  conversation does not move when the words go. Where the conversation
  is shorter than the body and laid from its top, its blank row stands
  alone at once, as in *Otherwise*. Where it fills the body, or sits at
  the body's bottom (`chat.md`, 1, *At the body's bottom*; the user's
  finding of 2026-12-06), the row's place stays, empty,
  under its blank row, until the conversation next gains a line or the
  body is laid out anew (a page up or down, a resize, the chat opened
  again): dropping the row there would bring one more line in at the
  top, or one more blank row, and move every row down by one. From then
  on, *Otherwise*.
- *Otherwise* the row says nothing, its blank row standing alone.
  Once the agent stops, the row no longer says how long it worked: a
  line of the conversation says it where the turn ended, and stays
  (`chat.md`, 1, *a turn's time*). No "✻", which is Claude Code's, and
  "Worked", not its "Cooked" or "Churned" (the user, 2026-12-01).
- *Its words* are the view's where the view has them, "✦",
  "Working", a time's, the waiting words, and the TUI's own phrase
  otherwise, "Esc stops it", "Esc folds the pane" and a kept chat's
  three. This row says the agent works (the
  decision of 2026-12-01), and the words being written say it while
  they grow: the conversation has no indicator of its own, not even
  before the first word or call of a turn; the browser keeps its three
  dots there.

## 2. Later

- Nothing is deferred here; a chat's open questions are `chat.md`'s
  (`chat.md`, 3).
