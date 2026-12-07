# The launchpad's keys

The launchpad's box and its list as the focus's two places: the keys
that move the focus between them, the single keys that act in the list
and on its rows, renaming a chat on its row, the quiet line's keys and
the keys screen. The user's request of 2026-12-04, its every detail and
mocks agreed on 2026-12-05: the launchpad lean and fast, its list
driven by single keys as Codex's agent list and Claude Code's agents
panel are. It is the terminal's own: no wire, engine or browser change.
What the list holds and how its rows are drawn are `launchpad.md`'s (1,
*The window* and *Their rows*; 7, *The list*); the box, its words and
the commands are `README.md`'s (1, *The box*; 2). Its frames are the
user's mocks, 80 by 24 in the dark theme, the header left out; their
words and figures are examples, their layout, keys and paints the
request.

## 1. The focus's two places

The list holding the focus, after Esc, Ctrl-g or Down from a box
holding words:

```
 Chats 12   Needs you 3   Team 4   Status                          Tab switches
 ────────
 ❯ Away mode                              waiting on you            today 08:12
   csv-export questions                   ✶ Working                 today 07:42
   Why does kache miss on CI?             waiting on you            today 07:10
   Rename the billing tables                                          yesterday
   Ask temper                                                         yesterday
   Draft: monthly totals page                                         Thu 18:40
   Porter's budget                                                    Thu 11:02
   Spike: SQLite for the queue                                        Wed 09:15
   Docs for the CLI flags                                             Tue 16:20
   Release notes, week 48                                             Mon 10:05
   ↓ 4 more  ·  c shows closed

────────────────────────────────────────────────────────────────────────────────
❯ fix the flaky
────────────────────────────────────────────────────────────────────────────────
 ● Live · Hello · Opus 5.5 · high      Enter opens · r rename · d close · ? keys
```

- **The box or the list:** on the launchpad with its tabs drawn
  (`launchpad.md`, 1), the focus is in the box or on a row of the open
  tab's list, never both. While the list holds it, the box keeps its
  words, never cleared, drawn without the focus: no caret, its words
  dim (`tui-hint`); the row in focus is drawn picked (`launchpad.md`,
  7, *The list*). Before the tabs are drawn, with no project among
  them, there is no list and every key is the box's.
- **Into the list,** from the box while no list stands under it (a
  command's, `/project`'s, the theme's, a confirmation and the walk
  keep their own keys, `README.md`, 1, *Esc*) and while the open tab
  has a row, the box's words untouched:
  - *Down or Ctrl-n* puts the focus on the tab's first row, *Up or
    Ctrl-p* on its last (the user's nit in the request: both went to
    the first), the window following (`launchpad.md`, 1, *The
    window*), so that Down then Enter reopens the newest chat. Up holds
    with the box's caret on its first line, Down on its last (the
    user's word of 2026-12-02); skein moves no caret between a text
    area's rows (skein's `ui/screen.md`, 10, *A text area's rows*), so
    until it does, the caret anywhere in the box is on both.
  - *Esc* puts it on the tab's first row, or on the row words beginning
    with "/" keep picked (*The object in focus*, below).
  - *Ctrl-g* does the same, the box empty or not: no editing key of
    Emacs or of a shell's line takes it, nor did temper. On a chat and a
    talk it means the same, into the chat's list of what it waits on,
    and out of it again (`waiting.md`, 2).
  - *Up on a chat's empty box* (or Ctrl-p), while its waiting row
    stands (`waiting.md`, 1, *When*), is Ctrl-g's alias there, into the
    list of what it waits on, its first row in focus (the user's request
    of 2026-12-05): a terminal that keeps Ctrl-g, as Emacs vterm does
    unless it is sent as C-c C-g, still reaches the list. With words in
    the box, with no waiting row, or with a list standing, Up does what
    it did before.
  - *Left on an empty box* does the same, as Claude Code and Codex
    open their agent lists; with words in the box Left is the caret's,
    at their start too.
  - *With no row,* none of them moves the focus: Up and Down are as
    they were, Esc and Ctrl-g do nothing, Left is the caret's.
- **Back to the box,** its words, and the caret at their end:
  - *Esc* in the list; *Up* (or Ctrl-p) at the first row and *Down*
    (or Ctrl-n) past the last, so that the list goes round through
    the box (the user's word of 2026-12-02);
  - *`/`*, typed into the box as the box would type it, after its
    words: on an empty box, as the list leaves it most often, the
    commands' list opens (`README.md`, 2, *The list*), and the row
    stays picked as the object in focus;
  - *`n`* on a chat's row, and *Enter* on a need's, which starts the
    walk under the box (3);
  - *a paste,* put in the box after its words, as a paste is no key
    (`README.md`, 1, *A paste*);
  - *a row no longer drawn,* a chat ended or closed elsewhere or a
    need answered.
- **The object in focus:** words that begin with "/", typed so, keep
  the row picked, `tui-picked` still drawn, so that `/web` opens its
  page (3, *Its page on the web*), and `/rename` and `/close` act on an
  open chat's (3, *`/rename` and `/close`*); other words, and Esc on a
  command's list, clear it; leaving the launchpad keeps it for the
  return (`launchpad.md`, 7, *Coming back*).
- **The box keeps its keys:** in the box every key acts as before
  (`README.md`, 1, *The box*): Emacs's and a shell's editing keys,
  Enter, Tab and Shift-Tab, and `q`, `n`, `c` and the digits, which
  type. The list takes from it only Esc while no list stands, Ctrl-g,
  and Left and `?` on an empty box (6), besides Up, Down, Ctrl-p and
  Ctrl-n into the list, as before.
- **Undo in the prompt:** Ctrl+Shift+- (Ctrl+_, when the terminal sends
  it) restores the words and caret before the last edit. Press it again
  to undo earlier edits. A paste is one edit; undo also restores the
  pasted text behind a deleted placeholder (`paste.md`, 1). A send or a
  switch to another draft ends the history, not just moving the caret
  or taking the focus to a list. Undo does nothing outside the prompt,
  including in the sign-in or rename field. Ctrl-y still yanks the last
  shell deletion. The host keeps the history (`../host.md`, 1, *A key*).
- **Ctrl-b on a chat's empty box,** or a talk's, goes back as Left does
  there (`README.md`, 1, *← at its start*): to the launchpad, the box's
  words kept, `Back` on a chat and `Leave` on a talk, with the same
  lists standing or not (the user's word of 2026-12-05). With words in
  the box Ctrl-b is the caret's, a character back, at their start too,
  so holding it while editing never leaves the chat. In a place not yet
  started, on the launchpad's box and in its list Ctrl-b stays as it is
  (2, *Any other key*).

## 2. The list's keys

While the list holds the focus, every key acts on the list or on the
row in focus, and none types: the box's words never change from there.

- **Moving:** Up and Down, Ctrl-p and Ctrl-n, a row at a time within
  the open tab, the window following; Up at the first row and Down
  past the last go back to the box (1). Home and End pick the tab's
  first row and its last. PgUp and PgDn scroll, and so do Alt-v and
  Ctrl-v, as in Emacs, the same keys under other names (skein's
  `ui/keys.md`, 2): the pick moves by as many rows as the window shows,
  at most to the first row or the last, never out of the list.
- **Tabs:** Tab opens the next tab, Config's next being Chats, and
  Shift-Tab the one before, Chats' being Config; `1`, `2`, `3`, `4`
  and `5` open Chats, Needs you, Team, Status and Config (`config.md`),
  and, while Team isn't drawn (`launchpad.md`, 7, *Team*), `1` to `4`
  open Chats, Needs you, Status and Config, `5` typing nothing.
  The focus goes to the opened
  tab's first row, or to the box where it has none; the open tab's own
  number leaves the pick where it is. In the box, while no list stands
  under it, Tab and Shift-Tab open the next and the one before the same
  way, the focus staying in the box (`launchpad.md`, 1, *The open
  tab*), and the digits type.
- **Enter or Right** acts on the row (3).
- **Esc** goes back to the box with its words; **`/`** goes back to it
  with "/" typed (1).
- **`?`** shows the keys (6).
- **A row's keys,** `r`, `d`, `o`, `n` and `c`, Delete and Backspace,
  each where the row's kind takes it (3).
- **Any other character,** a letter, a digit, a mark or a space naming
  no act on the row in focus, `r` on a need's row among them, does
  nothing, and the notice says "? for keys" (`README.md`, 1, *The
  notice*, its six seconds). No plain key quits, `q` among them; Ctrl+C
  closes the TUI, as from anywhere (`../README.md`, 4).
- **Any other key** does nothing, and gives no notice: Left and Ctrl-g;
  the caret's and a shell's editing keys, Ctrl-b, Ctrl-f, Alt-b,
  Alt-f, Ctrl-← and →, Alt-← and →, Alt-Backspace, Alt-d, Ctrl-w,
  Ctrl-k, Ctrl-u, Ctrl-d and Ctrl-y; Ctrl+_ does not undo in the list
  either. Delete and Backspace do nothing on a row they don't close (3).

## 3. A row's keys

Each row takes Enter or Right, `o`, and the keys of its kind:

- **An open chat's row** (Chats, `launchpad.md`, 4): Enter or Right
  opens it (`launchpad.md`, 4, *Opening one*); `r` renames it on its
  row (4); `d`, Delete and Backspace close it, its confirmation first
  (*Closing from its row*, below), Backspace since a Mac's delete key
  sends it; `o` opens its page on the web; `n` starts a new chat: the
  focus goes to the box, nothing picked, the box as it stands, so
  empty unless the person left words in it, which no key throws away
  (`README.md`, 1, *Its words kept*), the launchpad's box starting a
  new chat with the words it sends (`README.md`, 1, *Enter*); `c` shows
  the closed chats, or hides them (`launchpad.md`, 4, *The closed
  chats*): the row picked stays picked, but a closed one hidden, whose
  pick goes to the last open row, or to the box with none.
- **A closed chat's row:** Enter or Right opens it, drawn closed
  (`launchpad.md`, 4, *Opening one*); `o`, `n` and `c` as on an open
  chat's. Nothing renames or closes it.
- **A need's row** (Needs you, `launchpad.md`, 5): Enter or Right
  starts the walk from it (`launchpad.md`, 6); `o` opens it on the
  web.
- **A role's row** (Team, `launchpad.md`, 7, *Team*): Enter or Right
  talks with it, `Act::Go` to its `Talk { project, task }`, as
  `/talk`'s choice does (`README.md`, 2, *`/talk`*); `o` opens it on
  the web. The person's own row, "You", is none of the list.
- **A piece's row** (Status, `status.md`, 1): for live and full
  ended pieces, Enter, Right and `o` open its page on the web. A
  summary-only piece has no opener. On Status's "Show more" row,
  Enter or Right reads the next ended page, and the quiet line says
  "Enter shows more · ? keys". These acts leave the box's words alone.
- **A preference's row** (Config, `config.md`): Enter, Right and Space
  change it to its next value (`config.md`, 2); it has no page, so `o`
  does nothing.
- **Its page on the web,** opened as `/web` opens a page (`README.md`,
  2, *`/web`*), which opens the same page for the row picked: a
  chat's, `/chats/T`; a piece's, `/tasks/T`; a need's, Needs you for
  the project, `/<project>/needs` (`../../web/addresses.md`, 1), whatever
  its kind, the page the walk's "Open it on the web" opens
  (`launchpad.md`, 6); a role's, Team
  with the role open, `Team { project, role: Some(task) }`, as a talk
  with it opens (`README.md`, 2, *`/web`*). Opening a page leaves the
  launchpad as it stands: the row stays picked, the list holding the
  focus, so that `o` on another row opens it in turn.
- **`/rename` and `/close`** (the user's request of 2026-12-02, "basic
  editing in the launchpad, e.g. renaming a chat and deleting it
  (closing)"): an open chat's row of Chats, picked, in the list or kept
  by words that begin with "/", is the object `/rename` and `/close`
  act on, the TUI's own, each offered only then, after `/web`
  (`README.md`, 2, *Offered*), their words "Rename this chat" and the
  chat's own close's, "Close this chat; it stays in Chats"
  (`shared::description`). `/close` is offered, and `d`, Delete and
  Backspace close, while the chat has no delegate, as a chat offers
  it, read from its row's line: no live task below it. One with work
  under it is closed from the chat, whose close asks what that work
  needs (`copy.md`, 9); on its row `d` gives the notice "? for keys",
  naming no act there, and Delete and Backspace do nothing. A closed
  chat's row is offered neither.
- **Closing from its row,** the confirmation first, as `/close` asks:

  ```
   Chats 12   Needs you 3   Team 4   Status                          Tab switches
   ────────
     Away mode                              waiting on you            today 08:12
     csv-export questions                   ✶ Working                 today 07:42
     Why does kache miss on CI?             waiting on you            today 07:10
   ❯ Rename the billing tables                                          yesterday
     Ask temper                                                         yesterday
     Draft: monthly totals page                                         Thu 18:40

  ────────────────────────────────────────────────────────────────────────────────
  ❯
  ────────────────────────────────────────────────────────────────────────────────
   Close this chat? It stays in Chats.
   ❯ 1. Close
     2. Keep it open
  ```

  - *`d`, Delete, Backspace,* or `/close` pressed or sent whole, ask
    the chat's own confirmation: the root prepares the chat's close as
    a chat's `/close` does (`jig_client::shapes::close_chat`, the chat
    alone, no delegate named, the reason "Chat closed"), and its
    confirmation stands under the box as on a chat (`README.md`, 2, *A
    command's list*): "Close this chat? It stays in Chats.", then
    "Close", active, so that Enter confirms, and "Keep it open". The
    row stays picked under it.
  - *"Close"* sends the close, and the TUI keeps the chat as closed by
    the person until the root's answer, as on a chat (`chat.md`, 1,
    *Closing*). Answered done, the notice "Closed TN · TITLE" (TITLE as
    `shared::chats` gives it), Chats leaves it out of its open rows from
    that frame, and the pick moves on: to the row that followed it in
    the list, else the one before it, the list holding the focus, so
    that `d` again closes the next; with no row left, the focus is in
    the box. Answered otherwise, refused or lost, the row stays picked
    and the notice says why, the refusal in the view's words
    (`chats::outcome_text`). Leaving the launchpad before the answer
    clears it, and the answer then gives no notice, as on a chat.
  - *"Keep it open",* or Esc on the confirmation, closes it and sends
    nothing; the row stays picked and the focus where it was.

## 4. Renaming on its row

The row's title the field, its old name cleared with Ctrl-k and a new
one typed:

```
 Chats 12   Needs you 3   Team 4   Status                          Tab switches
 ────────
   Away mode                              waiting on you            today 08:12
   csv-export questions                   ✶ Working                 today 07:42
   Why does kache miss on CI?             waiting on you            today 07:10
 ❯ Ledger tables▏
   Ask temper                                                         yesterday
   Draft: monthly totals page                                         Thu 18:40

────────────────────────────────────────────────────────────────────────────────
❯ What do you want to do in Hello?  / for commands
────────────────────────────────────────────────────────────────────────────────
 ● Live · Hello · Opus 5.5 · high        New name · Enter renames · Esc keeps it
```

- **Its start:** `r` on an open chat's row, or `/rename` pressed or
  sent whole while that row is the object in focus (3), renames the
  chat as a chat's `/rename` does (`chat.md`, 1, *Renaming*): the
  root's rename opens on the chat's name to edit, the short form of its
  title (`../../pages/chat/README.md`, 1, *Renaming a chat*). On the
  launchpad it stands on the row itself: a text field (`tui-field`)
  takes the row's place in the list, its value that short title and
  its caret at its start (*Its caret*, below), holding the focus,
  its own mark `❯`, the focus's, where the row's mark stood, so
  that the row's title reads as the field; no state, no time and no
  picked band are drawn while it stands, a field drawing its own mark
  and none of an item's (skein's `ui/screen.md`, 3). The box is
  untouched: its words kept,
  dim, with no caret, as while the list holds the focus; `/rename`
  typed there is cleared from it, as a command pressed is (`README.md`,
  2, *Pressed*). So the launchpad has one rename, on the row, `/rename`
  among its ways in, where before the box held the name.
- **Its keys:** the field takes the keys a text field takes (skein's
  `ui/keys.md`, 2), Emacs's and a shell's editing keys among them,
  as the box does. Enter renames, as a chat's rename saves: an empty
  name, or one unchanged, sends nothing and ends it. Esc keeps the
  name, ending it and sending nothing. Up, Down, Tab and the list's
  keys do nothing while it stands.
- **Its caret** (the user's request of 2026-12-06): a rename opens with
  its caret before the name's first character, the name drawn whole,
  on the row's field and in a chat's box alike (`chat.md`, 1,
  *Renaming*), however it was opened: `r` on a row, `/rename` sent
  whole or pressed from the list. So Ctrl-k clears the name in one key
  for a fresh one, while the old name is still there to edit: typed
  words go in before it, Ctrl-e or End goes to its end, and Ctrl-u at
  the start does nothing, every key as a field takes it. Only the
  opening places the caret, and only a rename's: the box, the words
  coming back to it, `/` from the list, a completion and every other
  field keep their caret at the end, as a focus request puts it
  (skein's `ui/screen.md`, 5.4). The host places the rename's itself as
  it opens it, honouring the field's focus request with the caret at
  0, and skein's focus request is unchanged.
- **Its end:** answered renamed, it ends, and the row draws the new
  title once the chat's row brings it; refused, it stays, the field
  keeping the words and the caret where the person left it, and the
  notice says why (`chat.md`, 1, *Renaming*). Ended any way, the row
  stays picked and the list holds the focus. A row no longer drawn,
  the chat ended or closed elsewhere, ends it as Esc does, and the
  focus is in the box.
- **Its state** is the root's, as a chat's rename is: on the launchpad
  the rename the root holds is drawn on its chat's row, the TUI
  keeping nothing of its own for it.

## 5. The quiet line's keys

The quiet line's right half (`README.md`, 1, *The quiet line*), in
`tui-hint`, stands in place of the count and "Tab" while the focus
is off the box or the keys stand:

- *the list holding the focus:* the keys of the row in focus, short,
  "? keys" last: on an open chat's, "Enter opens · r rename · d close
  · ? keys", "d close · " left out where it can't be closed (3); on a
  closed chat's, "Enter opens · ? keys"; on a need's, "Enter walks · o
  on the web · ? keys"; on a role's, "Enter talks · o on the web · ?
  keys"; on a goal's, "Enter opens on the web · ? keys";
- *a chat renamed on its row:* "New name · Enter renames · Esc keeps
  it";
- *the keys standing:* "? or Esc closes".

A notice stands in place of them all, as everywhere (`README.md`, 1,
*The notice*), "? for keys" among them. The tab row says "Tab
switches" whichever holds the focus (`launchpad.md`, 1, *The tab
row*).

## 6. The keys screen

`?`, from the list or the launchpad's empty box:

```
 Keys

 Moving                    On a chat                 The box
 ↑ ↓ ^p ^n  move           Enter      open           Esc        to the list
 PgUp PgDn  scroll         r          rename         ^g         to the list
 Alt-v ^v   scroll         d ⌫ Del    close          ←          list, if empty
 Alt-PgUp   pane up        o          on the web     ?          keys, if empty
 Alt-PgDn   pane down      n          new chat       /          commands
 ^Alt-v     pane down      c          closed chats   / a word   its commands
 Home End   first, last
 Esc        the box

 Tabs
 Tab ⇧Tab   next, back
 1 2 3 4 5  Chats … Config
 Enter ␣    change, on Config

────────────────────────────────────────────────────────────────────────────────
❯ What do you want to do in Hello?  / for commands
────────────────────────────────────────────────────────────────────────────────
 ● Live · Hello · Opus 5.5 · high                                ? or Esc closes
```

- **Its start:** `?` while the list holds the focus, or in the
  launchpad's box while it is empty and no list stands under it, as
  Claude Code and Codex show theirs; with words in the box `?` types.
- **Where:** in the body's place, the tab row's and the open tab's,
  under the header, in the region `tui-sections`; the foot stays as it
  was, the box with its words and its focus, and the quiet line says
  "? or Esc closes" (5).
- **Its lines:** "Keys" (`tui-head`), a blank row, then its groups,
  each its head (`tui-head`) and its lines, a key padded with spaces to
  eleven columns, in no paint, then its words (`tui-hint`), as the
  frame has them: *Moving*, *On a chat*, *The box* and *Tabs*. Where the
  window is 79 columns wide or more, Moving, On a chat and The box
  stand side by side, each 26 columns wide from the row's second
  column, and Tabs under them after a blank row; narrower, each group
  under the one before, a blank row between, in the order Moving,
  Tabs, On a chat, The box. Moving's "Alt-v ^v" names the page keys'
  Emacs aliases (skein's `ui/keys.md`, 2) on a row of their own, in
  PgUp's and PgDn's order, as "^p ^n" follows "↑ ↓". This screen alone
  names them: the quiet line's "PgUp PgDn scroll" (`copy.md`, 10) and
  `/help`'s "PgUp and PgDn read back" (`README.md`, 2, *`/help`'s note*)
  keep their words and their width. Its next three rows are the
  pane's keys (`design-session.md`, 1, *The pane's keys*; the user's
  request of 2026-12-06), "Alt-PgUp" up, then "Alt-PgDn" and its Emacs
  alias "^Alt-v" down, a row each, since "Alt-PgUp PgDn" passes the
  eleven-column key; "^Alt-v" is Ctrl-Alt-v as the screen writes
  Ctrl-p "^p". The quiet line at half names them too
  (`design-session.md`, 1, *The quiet line*).
- **Its keys:** `?` or Esc closes it, and the launchpad is drawn again
  as it stood, the focus where it was; PgUp and PgDn, Alt-v and Ctrl-v,
  page it where it passes the body; every other key does nothing while it stands, but
  Ctrl+C, which closes the TUI.
- **`/help`** names it once: on the launchpad with a project its key
  lines say "? shows the keys" (`README.md`, 2, *`/help`'s note*).

## 7. Its state and events

- **The host** reads these keys before skein's key reader (`../host.md`,
  1, *A key*), each as the key skein's `alias` says it stands for, so
  Ctrl-p and Ctrl-n as Up and Down, and Ctrl-v and Alt-v as PgDn and
  PgUp. The view says what each makes, the
  events of `../host.md`, 1: `Picked { row }` into the list, along it
  and out of it, `n` and `/` among the ways out; `Tab { tab }`;
  `ClosedChats { shown }`; `Own { command }`, `Rename` for `r` and
  `Close` for `d`, Delete and Backspace; `Open { address }` for a
  row's page; the page act `MoreEndedWork` for Status's paging row;
  and `Keys { shown }` for the keys screen.
- **`Tui`'s state** keeps whether the keys stand, lowered when the
  launchpad is left; the notice "? for keys" is the notice's
  (`README.md`, 1, *The notice*); the row picked, whether the list
  holds the focus and the rest are `launchpad.md`, 7, *Its state*'s;
  the rename is the root's (4).

## 8. Open questions

- **The other rows' keys on the keys screen** (6): a need's, a role's
  and a goal's keys are said by the quiet line alone (5), the screen
  listing a chat's, as the user's mock does. Default: as the mock.
- **A message that begins with "?"** (6): `?` on the empty box shows
  the keys, so a message can't begin with a "?" typed first. Default:
  as in Claude Code and Codex, the "?" after another character, or
  pasted.
