# What a chat waits on

A chat's delegated work is the chat's state, not its conversation (the
user's requests of 2026-12-05, from talking with the triager in the
terminal and from a security chat). In the TUI one row above the box
says what a chat or a talk waits on, a list says all of it, opened by
Ctrl-g or `/waiting`, and the conversation keeps only where each
delegate started and where it ended (`chat.md`, 1, *a delegate's start
and end*); nothing of a delegate is drawn after the conversation's last
line. This is the terminal's own: the browser's cards stay as
`../../view.md`, section 5 places them.

Illustrative, at 100 columns, one delegate, then three, then the list:

```
✦ Started a goal: Get the after-landing test suite green

✦ Started stabilization goal #35123. It will verify whether run 3253 tested current main and run
  a fresh baseline if needed.

Worked for 45 s · 14:19

◷ Waiting on a goal: Get the after-landing test suite green · Running · 2 min    Ctrl-g shows it
──────────────────────────────────────────────────────────────────────────── talking with triager ──
```

```
◷ Waiting on 3: your answer, Which run should the fix start from?, and 2 more  Ctrl-g lists them
```

```
Waiting on                                                         Enter opens on the web · Esc
❯ question   Which run should the fix start from?           waiting on you     2 min
  goal       Get the after-landing test suite green          Running            4 min
  milestone  Fuzz discovery mode                             Held               1 h
Ended
  question   Does this test question look right on the…      Completed · Looks right   14:05
  milestone  Fuzz targets for skein's HTTP machines and…     Completed                 12:41
──────────────────────────────────────────────────────────────────────────── talking with triager ──
❯
────────────────────────────────────────────────────────────────────────────────────────────────────
 ● Live · fabrig · triager                                              ↑↓ moves · Esc closes
```

## 1. The waiting row

- **Where it stands:** the region `tui-waits-on` (`../theme.md`, *Its
  regions*), a bottom band just above the box's rule, under the
  conversation and its working row, never scrolled: it takes its row
  from the body, as the pinned prompt takes the body's top row
  (`chat.md`, 1, *The prompt pinned*), so the conversation ends one row
  higher while it stands. On a chat and a talk, opened or not; never on
  the launchpad or a place not yet started. While the list stands (2)
  the list is drawn in its place.
- **When:** while the chat waits on a delegate (3, *Live*). With none,
  no row and no blank row: the conversation meets the rule as before. A
  chat that waits on nothing but the person's words draws none either:
  the box's own words say so.
- **One delegate:** "◷ " (`tui-hint`), "Waiting on " and its tag in the
  row's form (3, *Its tag*), ": " (`tui-hint`), then its title, the
  chip's (`delegation::facts`'s `title`), in the terminal's own text;
  then " · " (`tui-faint`) and its state (3, *Its state*), then " · "
  and its time (3, *Its time*, `tui-hint`); at the row's end, aligned
  to it and at least two columns after the words, "Ctrl-g or ↑ shows
  it" (`tui-hint`), naming Up's alias (2, *Opening*). So "◷ Waiting on a goal: Get the after-landing test
  suite green · Running · 2 min", and for a person's question "◷ Waiting
  on your answer: Which run should the fix start from? · waiting on
  you · 2 min".
- **Several:** "◷ Waiting on N: ", the first's tag in the row's form,
  ", ", its title, ", and M more" (M is N less one), with no state and no
  time, and at the row's end "Ctrl-g or ↑ lists them". The first is the one
  that most needs the person (3, *Their order*).
- **A narrow window:** the row never wraps. Whole where it fits; else
  the hint is the short one, "Ctrl-g shows it" or "Ctrl-g lists them",
  and the row whole where it fits with that; else the title is cut at a word with "…" to the room the rest leaves, as a
  chat's title is cut (`chat.md`, 1, *The title*), while 20 of its
  characters stand; else, in order, the time goes, then the state, each
  with its " · ", the title cut again to the room left while 20 of its
  characters stand; then the title goes, with its ": " and, for
  several, the first's tag and ", and M more" with it ("◷ Waiting on a
  goal", "◷ Waiting on 3"); then the hint, and what still does not fit is
  cut at the window's edge. A character is a Unicode scalar value, a
  column `skein_ui_screen::width`'s.
- **Its tick:** while it draws a time, the chat's view ticks at the
  time's next change (3, *Its time*), and at no other time for it.
- **A delegate ending while the person watches** leaves the row as its
  own document says it has ended, the row then saying the rest, or
  going; its end line is drawn in the conversation where the chat heard
  it (`chat.md`, 1, *a delegate's start and end*).
- **The working row** no longer says the chat waits on its delegates:
  this row does. It says the running line's other waits as before
  ("Waiting for an account"), and nothing while the chat waits on its
  delegates alone (`working-row.md`, 1, *While the chat waits*).

## 2. The list

- **Opening:** Ctrl-g on a chat or a talk, the box's words kept,
  whatever they are, as Ctrl-g opens the launchpad's list (`keys.md`,
  1): no editing key of Emacs or of a shell's line takes it; `/waiting`,
  pressed or sent alone, the box then empty as after any command. Both
  open it on a chat or a talk with any delegate, live or ended (3,
  *Ended*); with none, Ctrl-g does nothing and `/waiting` is not
  offered. Up, or Ctrl-p, on an empty box opens it as Ctrl-g does, its
  first row in focus, while the waiting row stands (1, *When*), for
  terminals that keep Ctrl-g (`keys.md`, 1, *Up on a chat's empty
  box*); so Up again, at the first row, closes it. Its words, the TUI's own: "What this chat waits on"
  (`README.md`, 2, *The TUI's own commands*).
- **Where it stands:** in the waiting row's place (1), the region
  `tui-waits-on`, its last row just above the box's rule, taking its
  rows from the body's end, the box and the quiet line where they are.
  It departs from where a command's list stands, under the box
  (`README.md`, 2, *A command's list*), as the request's mock draws it:
  it is the waiting row grown into its whole, read beside the box it
  stood over. It is a command's list in its look and its keys.
- **Its head:** "Waiting on" (`tui-list-head`), and on its row, aligned
  to the end, "Enter opens on the web · Esc" (`tui-hint`).
- **Its live rows,** in the row's order (3, *Their order*), the first
  in focus as it opens: its tag in the column's form (3, *Its tag*), in
  a column as wide as the widest tag the list draws, live and ended,
  painted by its way's place in the project's offer, `tui-way-1` to
  `tui-way-6` (`../theme.md`, 1, *The ways' colours*), as the Status tab paints a
  piece's (`launchpad.md`, 3, *Your work in flight*), and `tui-hint`
  past six, no longer offered, with no way, or before the offer is read
  (3, *The project's ways*); its title, cut at a word with "…" so that
  its other columns fit; its state (3, *Its state*); and its time (3,
  *Its time*, `tui-hint`), each a column aligned down the rows. With
  none live, the line "Nothing now" (`tui-hint`) under the head.
- **Ended:** under them the head "Ended" (`tui-list-head`), then the
  chat's ended delegates (3, *Ended*), newest ended first: its tag, its
  title, its result and its end's time in the view's *clock* form
  (`../../view.md`, 6), "14:05". Its result is its state as the card
  says one that ended (`shared::delegation_line`'s `state`): "Landed",
  "Completed", "Failed", "Cancelled" or "Ended" (`tui-hint`), then, for
  one done or failed with words, " · " (`tui-faint`) and their first
  line ("Completed · Looks right"), cut at a word with "…" to its
  column. Left out, with its head, while none has ended.
- **Its window:** at most the body's rows less four, so that the
  conversation keeps four; its rows follow the row in focus as the
  launchpad's list's window does (`launchpad.md`, 1, *The window*), the
  live rows first, then the ended ones as many as the read holds (3,
  *Ended*).
- **Its keys,** the launchpad's list's (`keys.md`, 1 and 2): while it
  stands it holds the focus, the box keeping its words, drawn without
  the focus as on the launchpad. Up and Down, and Ctrl-p and Ctrl-n,
  move over live and ended rows alike; Up at the first row and Down past
  the last close it, as the launchpad's list goes round through the
  box. Enter or `o` opens the row's task on the web, its page
  (`/tasks/T`) as `/open` opens a page (`README.md`, 2, *`/open`*), the
  list standing. Esc, or Ctrl-g again, closes it. Closed, the focus is
  the box's, its words untouched and the caret where it was. Other keys
  do nothing while it stands.
- **The quiet line** keeps its left; its right says "↑↓ moves · Esc
  closes" (`tui-hint`) in place of its parts while the list stands.
- **While it stands,** its rows follow the facts: a delegate that ends
  moves from the live rows to Ended, the focus staying on its task, or
  on the row now in its place where its task is no longer listed. It
  closes when the chat is left, and when another list opens.
- **`/help`** says, on a chat and a talk, "Ctrl-g shows what it waits
  on" (`README.md`, 2, *`/help`'s note*).

## 3. Its facts

- **Live:** the chat's live delegates are its task document's
  `delegates`, which jig keeps live and direct alone, each one whose
  document the chat page holds (`Chat::delegation`) and that has not
  ended by it (`delegation::facts`'s `state` neither ended state). One
  the chat's document lists but whose own document says it ended, as the
  two watches answer apart, is no longer waited on, and one whose
  document has not arrived is not shown until it does.
- **Its tag,** what a delegate is, as a person reads it: the domain's
  `delegation::tag` of its document and `delegation::line_tag` of its
  task line, in that order of choice:
  - *its way,* where it roots a work started by a way: its
    `recipes.name`, "goal", "milestone", "change", "land" (jig's
    `domain/tasks/recipes.md`, 8);
  - *a question,* a person's task (its chip's executor a party);
  - else *its result contract's* kind, the document's
    (`delegation::Kind`): "report", "verdict", "approval", "change",
    "job";
  - else, for a task line, which carries no result contract, "task".

  Its forms: the row's, after "Waiting on " and in the launchpad's row,
  "a goal", "an approval" ("an" before a vowel), and for a question
  "your answer" when it is the person's to answer, else "an answer"; a
  line's, after "Started " (`chat.md`, 1), the same but "a question";
  and the column's, bare, "goal", "question", "report", "task", which
  "The goal ended" says too. A way's name is its bytes, a non-UTF-8 one
  with its invalid bytes replaced, as the Status tab draws one.
- **Its state:** "waiting on you" where it is a question the person
  signed in is to answer (its executor that party, its phase a person's,
  `ChipPhase::Person`), which the foot's count of what needs the person
  counts too, painted `tui-chat-waiting` as the launchpad paints those
  words; else the card's state (`shared::delegation_line`'s `state`),
  "Running", "Held", in `tui-hint`.
- **Its time,** since it started, its document's `made`, in the
  working row's words under a minute, whole seconds ("23 s"), then the
  view's *short span* ("2 min", "1 h", "3 d", `../../view.md`, 6), each
  ticking as that section says.
- **Their order,** the one that most needs the person first: waiting on
  you; held; failed, its last run failed and its next attempt waiting
  (its chip's `retry`); then the rest. Within each, the newest started
  first, by `made`, then the lower task number.
- **Ended:** the chat's ended delegates are a read the TUI's chat page
  holds: one watch of a task query (`tasks{query}`, jig's
  `client/domain/contract/reads.md`), the chat's direct delegates, its
  `requester` the chat's task, the ended group alone, newest ended
  first, one page of the domain's `rows`. It opens with the chat page
  where the TUI's reads are on (`Pages::enable_launchpad`), as the
  page's copy watch opens there (`Chat::watch_copy`), and closes with
  the page; the browser opens none. A row's tag is its line's, its title
  its chip's, its result its chip's `ending`, its time its `ended_at`.
- **The project's ways:** the TUI's chat page reads its project's ways
  (`Pages::project_ways`), as the project's settings page does, so that
  a tag takes its way's colour by its place in the offer.
- **Where it is decided:** the domain gives each delegate's facts as
  pure functions of its document or line (`delegation::facts`,
  `delegation::tag`, `delegation::line_tag`) and holds the reads; the TUI
  orders, words and lays them out.
- **On the launchpad,** a Chats row's state for a chat whose wait is
  its delegates (`launchpad.md`, 4, *Each row*) says the row's in brief:
  "waiting on 3" for several, by its chip's `live_delegates`; for one,
  "waiting on" and that delegate's tag in the row's form, "waiting on a
  goal", "waiting on your answer", read from one watch of a task query
  of the chat's live direct delegates, the first row's `line_tag`, for
  each chat the launchpad's Chats read holds (`Chats::live`) whose chip
  counts exactly one live delegate, while the launchpad's reads are open
  in the TUI (`Pages::enable_launchpad`), up to the domain's `reads`,
  the newest activity first; closed as the chat leaves that read, its
  count changes or the launchpad is left; "waiting on 1" until it
  answers, and past the bound. A line has no result contract, so a delegate
  with no way and no person reads "waiting on a task" there.

## 4. Why

- **The trailing cards** (the request's part 1, the triager's talk and
  a security chat): the TUI's chat reader drew a card, after the
  conversation's last line, for every delegation the chat page watches,
  whatever its state, as `chat.md` then said ("after the conversation's
  lines in the order the page holds them"). The page watches the tasks
  its window's calls, results and heard results name, ended ones among
  them, and then its live delegates (`../../view.md`, 5, *What it
  reads*), so an ended delegate named anywhere in the window, a talk's
  lines before its opening included, which a talk does not draw, stood
  under each newer turn. Jig's list of live delegates was right, no
  watch was stale and no anchor came again: the reader never asked
  whether the task lived or whether its anchor was drawn. The browser
  places a card at its first anchor in the window, and after the
  window's last line only while the chat's document lists it, so it
  never drew one so, and it is unmoved. The TUI now draws nothing of a
  delegate after the last line.
- **Above the box, in one row:** what a chat waits on is its state, as
  the working row's running is, so it stands by the box where the
  person reads it before answering, and never scrolls; one row, as the
  user asked, the list holding the rest.
- **Turned down:** a card per live delegate above the box, which grows
  with the work; the browser's cards at their anchors, which keep a
  delegate's state in the conversation; and a column of the list for
  the delegate's number, which the TUI says nowhere (`chat.md`, 1, *No
  number and no kind*).

## 5. Open questions

- Whether the browser's terminal (`../../pages/chat/terminal.md`, 1)
  takes the waiting row and the list in place of its cards.
- Whether a task line should carry its result contract, so that the
  launchpad's row says "a report" where it says "a task".
