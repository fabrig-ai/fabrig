# The Chats page

## 1. The page

`Chats { filter }` is a project page in the frame, with no pane. Its
main carries `CHATS_PAGE`; the browser's document title is "Chats".

- **The head.** "PROJECT · Chats" and "+ New chat" share the top line, as
  on Changes; the link goes to `NewChat`. The compact level-1 headline
  counts the whole live list, independent of the selected filter: "Four
  chats live.",
  "One chat live." or "No chats live." When a live chat waits on the
  person, add "One waits on you." or "N wait on you." in the signal
  colour, with N in words as on Changes. An unanswered or refused live
  read does not assert a count. Below it, muted facts show `OWNER/NAME`
  as Home reads it, and "last active AGE ago", separated by a dot when
  both show. Use the newest live chat's last activity, or the newest
  closed chat's last activity when there are no live rows.
- **The filters.** "All", "Live" and "Closed" are Work's pill buttons,
  pressed according to the address (`../web/addresses.md`, 1); a filter
  chosen is a move. "Live · N" gives the count once known. Closed has no
  count because its rows come a page at a time. With no repository, omit
  that fact and keep the "No repository yet" band below the filters,
  with "A chat in PROJECT starts once a repository is in, in its own
  copy of it." and "Adopt a repository" to `Adopt { project }`
  (`home.md`, 1, *A project with no repository*).
- **The sections.** All shows both lists; Live and Closed show their
  own. An empty section is omitted. Each has a ruled head like Work's:
  the section title at the left, its muted byline at the right. "Live · N",
  "what waits on you first, then latest": the chats waiting on the
  person first, then the others, each group newest by last activity.
  "Closed", "newest first": newest by end time. Ties go by the lower
  task number. "More closed chats" reads the next page while there is
  one, under All or Closed. Where the sections go, say "Reading chats…"
  while waiting for the list, the refusal when refused, or "None." once
  the selected reads answer with nothing to show.
- **A browser row.** One ruled line about 40 px high, with columns for
  kind, title and context, age, and state. A row names no project: the
  page is one project's. Work's outlined tag says "chat"; Ask temper
  uses Work's teal "Ask" tag, with its night colours. The title links to
  `/chats/N`, covering the row with its `::after`; no task number is
  drawn. Context reads "writes" followed by the document's filename in
  mono, or "started goal TITLE", with the goal's title linking to
  `/work/N` above the row's cover. A long line cuts the context first, then the title with
  an ellipsis. Hover underlines the title; keyboard focus outlines the
  row 2 px in ink, 2 px out. Age is Home's short span (`../view.md`, 6,
  *span*), from last activity or the end, in muted mono. State is plain
  text: "working" in good, "waiting on your words" and "needs you" in
  signal, delegate waits and other states in ordinary ink. "Needs you"
  replaces "waiting on an answer from you" in the row and the chat's bar.
  A closed row has a muted title and a faded tag, and says no state.
- **On a phone** (760 px and under), the frame keeps its top bar and
  tabs (`../view-navigation.md`, 1). Sections are spaced 28 px apart
  instead of 32 px. The tag and title sit on the first line; age and
  state sit on the second, under the title, with age left-aligned.
- **In the terminal,** keep the introductory heading and lede and the
  list's own form: a numbered chat link is the row's command, followed by
  its context, state, age and title. Merge the selected rows by last
  activity or end time, newest first, ties by lower number. Spend,
  delegate counts and "Closed. Its transcript is kept." (only for a
  closed chat with Kept retention) stay in the view and are hidden in
  the browser.

**The reads.** The person's facts are watched. The chats query names
`CHAT_PART`, so each row comes with its document's description, and a
note written later comes with its row's next delivery; the page reads
no notes (`../forge/parts.md`, 5). A goal's title comes from its chip by
`Subject::Chips`. Read every live row as in `work.md`, 1, *Complete live
lists*. The ended group is read again only as its mark grows
(`../forge/parts.md`, 6).

**Following its chat.** A chat's line, here, on Home (`home.md`, 1.1) and
on the TUI's launchpad (`../tui/pages/launchpad.md`, 4), says what the
chat's own page says, as the live list's watch delivers it: while a run
works, "working" or the run's other words, then what it waits on. The
delegate wait reflects the delegates still live: "waiting on a goal",
"waiting on 3", or "waiting on a delegate" while a lone delegate is
not yet named, and no delegate wait after the last one ends. The page
holds the lone delegate's read for each live line under its filter, none
under Closed (`../tui/pages/waiting.md`, 3, *A row's state* and *The lone
delegates' reads*). Last activity moves on the person's words, on news,
on each committed turn and on a delegate's end. A whole window is taken
as it is delivered, a cut one once the walk it starts ends (`tasks.md`,
1.1). The row is what the person picks a chat by; a stale wait can send
them to the wrong chat or away from the right one.

## 2. Open questions

- **What a chat did, on its line.** The chat's line could say "landed · 1 h"
  where its delegates landed. The list gives the chat's state, not what
  its delegates landed, so saying it takes one read per row. Default:
  show the closed chat's age without claiming an outcome.
