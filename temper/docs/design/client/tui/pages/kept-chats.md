# Kept chats

The TUI keeps the conversation of the chats that are not open, and reads
the newest open chats ahead from the launchpad. A chat opened from the
launchpad then draws its conversation in the first frame, whenever the
TUI holds some of it. On a slow link, each page of a chat read from
nothing is a round trip before anything is drawn (`chat.md`, 1, *It
opens at its end*), and it was read again each time the chat was
opened. Written from `../../../draft/kept-chats.md`, the user's request
of 2026-12-06.

## 1. The store

- **One store, the root's:** `Pages` keeps the committed window of chats
  that are not open, under each chat's task number, ordered from most to
  least recently used. A kept window is jig's (jig's
  `client/domain/client/conversations.md`, 1, *A window kept and
  resumed*). It holds the window's lines and their edges, how far it was
  read and how far the task had committed, and the newest model and
  usage, which the context figure reads (`chat.md`, 1, *The context
  figure*). It holds no live turn, pending words, opened call, watch or
  read. Those belong to the open page, and its watches end on leaving
  as before. Beside each window the store keeps its row's state
  (section 2, *Which*), as Chats' row said it when the window was last
  read, or none where the chat is not listed.
- **Filled on leaving:** leaving a chat for any page keeps its window,
  cut to 256 KiB from its earliest end. Its earliest lines go, whole,
  until it fits, and that end is marked dropped, so reading back reads
  them again beside the oldest line held (jig's
  `client/domain/client/conversations.md`, 4, *A kept window cut*). The
  person reopens at the end, so what goes is what they would reach
  last, if at all. A window cut to no line is not kept. Nor is a chat
  the person has just closed (`chat.md`, 1, *Closing*), or a talk
  (`talk.md`), since the request is for chats.
- **Filled ahead** from the launchpad (section 2).
- **Its bound:** at most 10 MiB of the kept windows' weight and at most
  64 windows. The weight is jig's weight of a line (its bytes, and
  `LINE_ROOM`, 64, for it and for each part it holds), thinking
  included. It counts more than the text and is the measure every window
  is bounded by. A window that would take the store past either bound
  lets the least recently used go, whole, until it fits. The open chat's
  window is not counted, since it has its own bound (`../../view.md`,
  4). A window takes only the heap its lines take.
- **Used:** a window kept on leaving, or filled by a read ahead, becomes
  the most recently used.
- **Dropped:** a chat's window goes once the chat has left Chats' live
  list (`launchpad.md`, 4), closed or ended. It goes on a lasting failure
  of its read ahead (section 2). Every window goes when the link is
  signed out or out of date, as the launchpad's kept reads do
  (`launchpad.md`, 2, *Read once, then kept by watches*).
- **Taken, not copied:** opening a chat takes its window out of the store
  (section 3), so an open chat is never kept as well.
- **Its figures** are the root's `Limits`
  (`../../../protocol/configuration/limits-client.md`, 1, *Kept chats'
  figures*). The terminal's are this document's. The browser's are
  zero, so it keeps nothing and reads nothing ahead, as before.

## 2. Read ahead from the launchpad

- **When:** once the launchpad's start reads have answered
  (`launchpad.md`, 2, *Drawn together at the start*;
  `pages::launchpad::answered`), and whenever the launchpad stands after
  that.
- **Which:** among the first five open chats in Chats' order
  (`launchpad.md`, 4), each with no kept window comes first. After them
  comes each whose row's state has changed since its window was read,
  for example a run that ended or a wait that began. A chat that has
  just stopped working is the one the person opens next. The row's
  time, its task's `last_activity`, moves on each committed turn too
  (jig sets it as it admits a turn), so keying on it would read a
  working chat again at each turn, where its state moves once, as the
  run ends. The user chose this on 2026-12-06. The options turned down were refreshing
  nothing after the start, which leaves those chats to catch up on
  opening, and watching each of the five chats' documents, which takes 5
  of the 48 watches.
  - *A row's state* is the kind of its chat status, as jig's facts give
    it for the row (`jig_client::facts::chat_status`), which Chats' row
    words. The kinds of work (starting, writing, using a tool, working)
    count as one, and no time or name within a kind counts. So a working
    chat that moves from one tool to the next reads nothing.
- **How:** one read at a time, from the root's own handle. Each read is
  asked only while the client has no other read out (jig's
  `client/domain/client/README.md`, 6, *Reads out, counted*), so it
  never delays a read the person waits on, the launchpad's or the
  page's.
  - *A chat with no kept window* is read as a chat's page reads its
    opening (`chat.md`, 1, *It opens at its end*): from the end, a page a
    read, with thinking as the page reads it. Reading stops once the
    window weighs 32 KiB, holds the chat's start, or has taken four
    pages.
  - *A kept window* is caught up: its tail is read from the end until it
    meets the kept end. After the catch-up's two pages, the tail
    replaces it instead (section 3, *Far behind*).
  - *Its window, meanwhile,* is the read's: it is taken out of the store
    as a page would take it, and kept again, with its row's state, once
    the chat's reading is done.
- **The person opens a chat** while it is being read ahead: the page
  takes its window from the read, as from the store (section 3), and
  the read is let go with what it had staged. A read out for another
  chat goes on.
- **A read that fails** transiently leaves that chat as it was, and the
  chat is not read again until the launchpad is shown again. A lasting
  failure (the task unknown, gone or refused) drops its window. Nothing
  is drawn for either.
- **Its room:** one read and no watch. The 48 watches, the launchpad's
  17 among them, stay as they are (`launchpad.md`, 2, *Their room*).
  Its read is one of the client's reads, and is asked only while no
  other read is out.
- **Its cost:** at the start, at most 20 small reads, one at a time.
  After that, a read or two each time one of the five changes state.

## 3. Opening a kept chat

- **Resumed:** `Go` to a chat with a kept window takes the window and
  resumes the page's thread from it (jig's
  `client/domain/client/conversations.md`, 1, *A window kept and
  resumed*). The page watches the task's document and its run, as it
  does when opened from nothing.
- **Drawn at once:** the conversation is drawn in the first frame,
  following its end, before the TUI knows whether turns were committed
  since, whether or not the window fills the body. The user's choice of
  2026-12-06, "yes, maybe with a loading indicator", over waiting a
  round trip for the task's document.
  - *A short window* (the user's finding of 2026-12-06, after a chat
    whose calls fold away, opened from its first three pages kept, read
    ten more over 12 s before anything was drawn): where the window
    lacks the chat's start and draws fewer rows than the body holds, its
    lines sit at the body's bottom with "Loading earlier turns…" above
    them, and the lead reads earlier pages from the window's oldest
    line, each landing above, as `chat.md`, 1, *At the body's bottom*
    has it. So a chat read ahead shows its end at once, however few
    rows its window draws; where it holds the chat's start, it is laid
    from the body's top, its request heading it once the document
    comes (below).
  - *Its pages, as before:* the read ahead keeps four pages or 32 KiB
    (section 2); reading lighter pages is separate work.
- **What waits for the document:** the window keeps the conversation's
  lines alone. What the task's document says comes with its first
  delivery, as for a chat opened from nothing: the request at the
  chat's start (`../../view.md`, 4), which then stands above the kept
  lines, and whether the agent works, so "Working" takes the working
  row from "Checking for newer turns…" once the document says so. A row
  state kept beside the window is never drawn in their place: it was
  read when the window was, and may have changed since.
- **Caught up at its end:** the document's first delivery says how far
  the chat has committed. Where that is past the window's end, the
  thread reads the tail from the end. The new lines come in at the
  conversation's end, as they do while a chat is open, and nothing above
  them moves (`chat.md`, 1, *Its place kept*).
- **Far behind:** where the tail's first two pages don't meet the kept
  end, the tail replaces the window, as an opening from nothing draws
  it, and the lead reads earlier from there (jig's
  `client/domain/client/conversations.md`, 4, *A catch-up bounded by
  pages*). So a chat that moved far while it was kept shows its kept end
  for at most three round trips: the document's, then two pages.
- **Said meanwhile:** the working row says how far the catch-up has got
  (`working-row.md`, 1, *While a kept chat catches up*), until the chat
  has caught up once. A chat opened from nothing never shows those
  words.

## 4. Later

- **The browser** (the user's choice of 2026-12-06: the TUI alone for
  now, its figures zero in the browser). It was chosen over keeping
  chats on leaving in the browser too, and over both parts there. The
  store is the root's, so keeping on leaving is only a figure there.
  Reading ahead would run while Home stands, from its Chats region
  (`../../pages/home.md`, 1), within the browser's 33 handles, and the
  browser tier would need stories of its own.
