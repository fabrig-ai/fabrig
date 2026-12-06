# Chats kept and read ahead

Draft, 2026-12-06, from a session with the user that day. On a slow
link, a chat opened from the TUI's launchpad waits a round trip or more
for its conversation, and again each time it is opened. The user asked
for two things: "at startup, after the launchpad has drawn, we could
immediately start fetching the first page (or couple of pages) of each
listed open chat (or say, the 5 more recent ones), in the background,
so by the time the user open them, the content is there", and "after
visiting a chat and going back to the launchpad, caching up to N pages
of the transcript so when I open again the same chat it's already
there, 0 lag", evicted least recently used, within "10 megabytes of
extra memory". This draft makes both one store, filled two ways. The
user settled each of its questions that day, in the TUI alone for now
(section 9).

## 1. In one page

- **What it is for:** a chat opened from the launchpad draws its
  conversation in the first frame, whenever the TUI already holds
  enough of it.
- **One store, the kept chats** (section 3): the root keeps the
  committed window of chats that are not open, at most 10 MiB by jig's
  weight of a line, the least recently used going first. A kept chat
  holds no watch and no handle; nothing in it is live.
- **Filled on leaving** (section 3): leaving a chat keeps its newest
  lines.
- **Filled ahead** (section 4): while the launchpad stands, one
  background read at a time fills the five newest open chats, never
  while a read the person waits on is out.
- **Opened at once, then caught up** (section 5): opening a kept chat
  draws what is kept, then reads what was committed since, which comes
  in at the conversation's end. Meanwhile the working row says so.
- **What doesn't change** (section 8): the engine, the wire, the
  browser, the watches' room, and what a chat draws and how it reads
  back.

## 2. Today

- **One chat page at a time.** The root's `Pages` holds the open chat
  alone. `Go` to a chat makes its page with a new thread, which watches
  the task's document and reads its activity from the end
  (`temper/crates/temper-client-domain-pages/src/pages/chat.rs`,
  `Chat::conversation`). Leaving drops the page and ends its watches
  (`temper/crates/temper-client-domain-pages/src/pages.rs`,
  `leave_conversations`). Coming back reads everything again.
- **The opening** reads from the end, one page a read, 2 rows and at
  most 131,072 bytes, and draws once the lines fill the body or hold
  the chat's start. It then reads a lead of three screens behind it
  (`../client/tui/pages/chat.md`, 1, *Reading back*). On a slow link,
  each page is a round trip before anything is drawn.
- **The launchpad is kept already.** Its reads stay open by their
  watches while a chat stands, so coming back draws it at once
  (`../client/tui/pages/launchpad.md`, 2, *Read once, then kept by
  watches*). The chat is the slow side of that walk.
- **A window costs what it holds.** skein-lib's `List::with_capacity`
  reserves nothing (`skein/crates/skein-lib/src/list.rs`), so a
  thread's window takes the heap its lines take, not its bound of
  1,048,576 bytes (`../client/view.md`, 4).
- **A thread already catches up a held window.** When the task's
  document says more was committed, `Thread::moved` reads the tail from
  the end and stages it until it meets the held end. It replaces the
  window when the tail fills the staging before meeting it
  (`jig/crates/jig-client/src/thread.rs`).
- **A row does not say a turn was committed.** A task's
  `last_activity` moves on a message, on admission, on grace and on
  closing (`jig/crates/jig-domain-tasks/src/inbox.rs`, among others).
  No write of it on a committed turn was found. So the launchpad cannot
  tell from a row's time that a kept window lacks turns. A row's state
  does move when a run ends ("Working" to "waiting on you").

## 3. The kept chats

- **What is kept:** a thread's committed window, its rows and their
  edges, the position read and the position committed, and the newest
  model and usage, which the context figure reads
  (`../client/tui/pages/chat.md`, 1, *The context figure*). Not its
  live turns, its pending words, its opened calls, its chips' watch or
  any handle: those are the open page's, and its watches end on leaving
  as today.
- **jig's part:** a window taken from a thread and a thread resumed
  from one, a generic mechanism of jig's thread
  (jig's `client/domain/client/conversations.md`, 1 and 4), so temper
  keeps no copy of the thread's state.
- **Leaving a chat** for any page keeps its window under the task's
  number, most recently used first. A window weighing more than
  256 KiB lets its earliest lines go until it fits, with the earliest
  edge marked as dropped, which reading back reads again beside the
  oldest line held (jig's `client/domain/client/conversations.md`, 4,
  *The newest are never lost*). The person reopens at the end, so what
  goes is what they see last, if at all.
- **The store's bound:** at most 10 MiB of jig's weight of a line
  (its bytes of words and 64, `LINE_ROOM`, for each line and part),
  across all kept windows, and at most 64 windows. The weight counts
  more than the text and is the measure every window is bounded by. A
  window that would take the store past either bound lets the least
  recently used go, whole, until it fits. The open chat's own window is
  not counted, as it has its own bound.
- **What drops a window:** the chat closed or ended (it leaves Chats,
  `../client/tui/pages/launchpad.md`, 4); a lasting failure of its
  reads; the link signed out or out of date, which drops them all, as
  it drops the launchpad's kept reads
  (`temper/crates/temper-client-domain-pages/src/pages.rs`,
  `link_changed`).

## 4. Read ahead from the launchpad

- **When:** once the launchpad has drawn the start's reads
  (`../client/tui/pages/launchpad.md`, 2, *Drawn together at the
  start*), and whenever it stands after that.
- **Which:** among the first five open chats in Chats' order, newest
  activity first (`../client/tui/pages/launchpad.md`, 4):
  - first, each one with no kept window;
  - then, each one whose row's state has changed since its window was
    read, a run ended or a wait begun, since a chat that has just
    stopped working is the one the person opens next (section 2, *A row
    does not say*). The state is the row's words
    (`../client/tui/pages/launchpad.md`, 4, *Each row*), kept with the
    window as its row said them when the window was last read. The
    user's choice of 2026-12-06. It was chosen over refreshing nothing
    after the start, which leaves those chats to catch up on opening,
    and over a watch on each of the five chats' documents, which takes 5
    of the 48 watches.
- **How:** one read at a time, from the root's own handle. Each is asked
  only while no read of the launchpad's or of the page standing is out,
  so it never delays what the person waits on. Each is the read a chat's
  page makes, from the end, with thinking as the page reads it. A chat
  is read until its window weighs 32 KiB or holds the chat's start, at
  most four pages. For a window already kept, the read is the thread's
  catch-up (section 5), from the end until it meets the kept end.
- **The person opens a chat** while a read for it is out: the read's
  answer is let go, and the page reads from what is kept, as section 5
  says. A read for another chat goes on, behind the page's reads.
- **A read that fails** leaves that chat as it was and is not asked
  again until the launchpad is shown again. Nothing is drawn for it.
- **Its cost:** at the start, at most 20 small reads, one at a time.
  After that, a read or two each time one of the five ends a run.

## 5. Opening a kept chat

- **Taken, not copied:** the page takes the chat's window out of the
  store and resumes its thread from it. While open, the chat is not
  kept. The page watches the task's document and its run as today.
- **Drawn at once** (the user's choice of 2026-12-06, "yes, maybe with
  a loading indicator", over waiting a round trip for the task's
  document): where the window fills the body or holds the chat's start,
  the conversation is drawn in the first frame, following its end,
  before the TUI knows whether turns were committed since. Otherwise the
  opening reads earlier pages from the window's oldest line, as
  `../client/tui/pages/chat.md`, 1, *It opens at its end*, has it from
  nothing.
- **Caught up at its end:** the document's first delivery says how far
  the chat has committed. Where that is past the window's end, the
  thread reads the tail from the end. The new lines come in at the
  conversation's end, as they do while a chat is open, and nothing
  above them moves (`../client/tui/pages/chat.md`, 1, *Its place
  kept*).
- **Far behind:** where the tail's first two pages don't meet the kept
  end, the tail replaces the window, as an opening from nothing draws
  it, and the lead reads earlier from there. So a chat that moved far
  while it was kept shows its kept end for at most three round trips:
  the document's, then two pages. jig's thread holds this bound, which
  its catch-up lacks today (section 2).
- **Said while it catches up:** the working row, at the conversation's
  end where the new lines come in (`../client/tui/pages/chat.md`, 1,
  *The working row*), takes one more case, after the agent's work and
  the chat's wait and before *Otherwise*, so that "Working" still says
  first that lines are coming. Its words are in `tui-hint`, with no mark
  and no time, like "Loading earlier turns…" at the conversation's top:
  - "Checking for newer turns…" from the first frame until the task's
    document first comes. That takes a round trip, whether or not
    anything is newer.
  - "Loading newer turns…" while the tail is read, until it meets the
    kept end or replaces the window.
  - "Couldn't load newer turns." after a lasting failure of that read,
    until a later read of the end succeeds.
  - Nothing once the chat is caught up. Its blank row stands alone, as
    in *Otherwise*, so the conversation does not move when the words go.
  A chat opened from nothing, or a kept one whose document has come,
  shows none of them.

## 6. Its figures

The user's, 2026-12-06: 10 MiB and five chats from the request, the rest
as this section first proposed them. They were chosen over reading 64
KiB or 8 pages a chat ahead, which can make 40 reads at the start, and
over keeping a chat's whole window on leaving, up to 1 MiB, which keeps
about 10 chats.

| Figure | Value | Where |
|---|---|---|
| The store's weight | 10 MiB | section 3 |
| Windows kept | 64 | section 3 |
| One window kept on leaving | 256 KiB | section 3 |
| Chats read ahead | 5 | section 4 |
| Read ahead, a chat | 32 KiB or 4 pages | section 4 |
| Catch-up before replacing | 2 pages | section 5 |

They are the root's `Limits`
(`temper/crates/temper-client-domain-pages/src/lib.rs`). The
terminal's `limits::native()` sets them; the browser's are zero,
which keeps nothing and reads nothing ahead
(`../protocol/configuration/limits-client.md`, 1). The read ahead takes
one handle and no watch. Its place within the terminal's 50 handles is
the plan's to check against that section.

## 7. Its parts and how each is checked

1. **jig's thread:** a window taken, a thread resumed from one, a window
   cut to a weight from its earliest end, and the catch-up's page
   bound. Checked by jig-client's thread tests: a resumed thread holds
   the same lines; a catch-up meets the kept end; one past its bound
   replaces the window; a cut marks its edge dropped, and reading back
   reads the dropped lines again.
2. **The store** in temper-client-domain-pages: keeping on leaving,
   taking on opening, the least recently used going first, and the
   drops of section 3. Checked by the crate's tests: reopening a chat
   caught up asks no activity read; a store past its weight lets the
   oldest used go; a closed chat's window goes; signing out empties it.
3. **The read ahead:** its order, one read at a time, never while
   another read is out, and its stops. Checked by the crate's tests
   with a scripted client: after the start's reads, the five newest
   are read in turn, the sixth never; no read is asked while the page's
   is out; a state change reads that chat's tail.
4. **The TUI:** a kept chat draws its conversation in the first frame,
   and its working row says how far the catch-up has got. Checked by
   temper-client-shell-tui tests: open a chat, go back, open it again,
   and the first frame holds its lines, no activity read out and
   "Checking for newer turns…" in the working row. Then the document
   comes with nothing newer, and the row says nothing. Then the
   document comes with newer turns, the row says "Loading newer turns…",
   and the tail's lines come in at the end. A "Working" chat's row says
   "Working" throughout.
5. **The design:** `../client/tui/pages/chat.md`, 1, *Reading back* and
   *The working row*, `../client/tui/pages/launchpad.md`, 2,
   jig's `client/domain/client/conversations.md`, 1 and 4, and
   `../protocol/configuration/limits-client.md`, 1, written from this
   draft.

## 8. What doesn't change

- The engine, the wire and every schema: the reads are those a chat's
  page makes today.
- The watches' room: a kept chat holds none, and the launchpad's 17
  stay as they are.
- What a chat draws, its lead and its reading back.
- The browser, whose figures are zero.

## 9. Later

- **The browser** (the user's choice of 2026-12-06: the TUI alone for
  now, its figures zero in the browser). It was chosen over keeping
  chats on leaving in the browser too, and over both parts there. The
  store is the root's, so keeping on leaving is a figure there. Reading
  ahead would run while Home stands, from its Chats region
  (`../client/pages/home.md`, 1), within the browser's 33 handles, and
  the browser tier would need stories of its own.
