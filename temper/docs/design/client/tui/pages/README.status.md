# pages: status

2026-12-01. Where the tree's code lags or departs from [README.md](README.md).


- **Not yet:** 1, *The notice*: no group started's notice [in flight:
  change 3434].
- **Not yet:** 2, *`/quit`*: the commands reference's notes for bare
  `temper` (`temper-shell`'s `rows.rs`, printed into
  `../../../../../crates/temper-docs/help/reference/commands.md` and held by `temper-box-shell`'s
  `tests/help.rs`) say "`/exit` or Ctrl+C closes it", where
  `temper help tui` and the TUI's list name `/quit`.
- **Not yet:** 2, *`/tell`*: its `about`, the screen, so that a word told
  in a standing role's talk goes to the area the role holds [in flight:
  change 2180].
- **Not yet:** 1, *The notice*: no chat closed's notice [in flight:
  change 3609].
- **Not yet:** 1, *The box*, and 2, *Offered*, *The TUI's own
  commands* and *`/ask`*: the launchpad's box is named "Ask temper"
  with the old placeholder, and `/change` is offered [in flight: change
  30236].
- **Not yet:** 1, *The quiet line*: no chat's own change on a chat in a
  copy [in flight: change 30240], and no offers' hint [in flight: change
  30239].
- **Not yet:** 2, *Offered*: `/close` is not offered on a chat in a copy
  with a delegate [in flight: change 30240].
- **Not yet:** 2, *Not yet started*, *`/draft`*, *`/ask`* and
  *`/tell`*: pressed or sent alone, each leaves its name and
  a space in the box, the caret after it, where it goes to its place
  not yet started; no such place is drawn or kept [in flight: change
  4200].

The document's shared words and lists, Home's template-5 composer,
launchpad and chat, question choices and command handling have no known
implementation gap, including `../../pages/chat/conversation.md`, section 2's initial history for short
completed chats. `../../testing.md`'s joined stories cover the running line before
and during provisional text, commitment, immediate replies across repeated
new chats, reopening, PageUp, resizing, navigation and closing.
The focused view test holds a Writing observation before the first answer,
through provisional words and commitment: the shared running line and the
browser terminal say "Working", the chat bar says "Writing", and completion
removes the running line.
The generated journeys cover the no-project launchpad, Hello through
a committed fake answer, and the launchpad as drawn with its walk
(`../journeys.md`, section 9). Opened call rows, earlier-page loading,
Latest, cards at their calls and the remaining TUI controls stay in
`../../README.md`, section 5, owned by temper/tui.
The read-once gap remains `../../../draft/chat-reading.status.md`, 3; parsed-block work is `../../README.md`, section 5's. Request differences remain explicit
in `../../../draft/tui.status.md`; no rendered-equality result is supplied.

