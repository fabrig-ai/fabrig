# The TUI's pages

Four screens, each a tree of the TUI's view, built from the root and
the TUI's own state: signing in, while the link is signed out; once
signed in, or while the TUI signs in from the engine's link (below), the
launchpad, the root at `Home { project }`; a chat, the root at
`Chat { task }` (`../host.md`, 1, *Its pages*), an Ask temper chat with its
document beside it (`design-session.md`, section 1); and a talk with a standing role,
the root at `Talk { project, task }`, drawn as a chat, its head the
conversation's first block (`talk.md`, section 1). Over the launchpad, a
place of the TUI's own not yet started, for `/ask` pressed alone, is
drawn as a chat before its first message
(`README.md`, section 2, *Not yet started*). Out of front, a build the engine
refuses draws its own screen in place of any of them (`refused.md`).
Signing in has a framed top, the
region `tui-top`, titled "temper", and a bottom row, the region
`tui-bottom`, spread: the link's state, and what closes the TUI. The
launchpad opens with the header, two lines, the mark, the build and the
place (`README.md`, section 3, below). The
launchpad and a chat share their foot: the box, and under it the quiet
line or a list (`README.md`, section 1, below). The launchpad and a chat are drawn
from the user's hand-made frames of the look request `tui-launchpad`
(2026-11-08), at 80 by 24 in the dark theme; their words are the
browser's chat terminal's (`../../pages/chat/terminal.md`, 1), and a chat reads
as `../../../draft/chat-reading.md` says. Every frame below is illustrative:
its words and look are refined on the recording (`../../../draft/tui.md`,
section 5). In front of a box, the starting screen stands until the
TUI has read `me` on a box set up before, the welcome in the no-project
launchpad's place, both under the header, the playground's project says so, Ctrl+C and
`/quit` ask first while work runs, and the box's state and `/log` join
the foot and the commands (`../box.md`).

- **The TUI's state,** `temper-client-tui`'s `Tui`, holds what the root
  does not: the origin (`../README.md`, 1), the native shell's last TLS
  failure (`../host.md`, 1, *The handshake*), the link field's value, the no-project command
  composer's value, the sign-in's progress
  (asked, answered, lost, or the TUI's own refusal of what was pasted),
  whether it signs in from the engine's link and whether that ended,
  whether the link was signed out after a sign-in, and whether the
  credential's last write failed; the window's columns, for what a
  narrow row leaves out; the question set aside by "Tell it something
  else" (`chat.md`, section 2); the notice standing (`README.md`, section 1, *The notice*);
  the theme chosen, the terminal's scheme Auto reads, and whether the
  theme's list stands (`README.md`, section 2, *`/theme`*); the place
  not yet started, if one stands (`README.md`, section 2, *Not yet started*); the row picked in the
  launchpad's list, whether the list holds the focus and whether the keys stand (`launchpad.md`, 7, *The list*; `keys.md`, 7); the
  boxes' words kept (`README.md`, section 1, *Its words kept*); the reply whose choices
  were set aside; and whether it is on a
  box (`../directory.md`, 1, *On a box*). The root stays the one source of the
  link's state, of `me`, of the pages and their reads, of the box's
  words with a project and of the terminal's look, lists and notes.
- **Its words:** where the TUI says what `temper-client-view` says, it
  says the view's phrases (`temper-client-view`'s `words`): the link's
  states, "Live", "Connecting", "Offline", "Signed out" and "Out of
  date" (`../../view.md`, 1); a link used, expired or not this temper's, and the
  sign-ins full; "No project yet"; "This temper is out of date: run
  the temper the engine runs."; "Signed out.". On the launchpad and a
  chat it calls the view's shared surface, `temper_client_view::shared`,
  for what the browser's terminal says of the same thing, and never the
  view's builders: Home's headline, a chat's state as Home's rows word
  it, what a chat waits on (`waiting.md`, 3), a need's line, a run's line, the running line's words, the
  picker's closed line, a chat's short heading, the commands' words and
  when each is offered, the lists' heads and choices, a confirmation's
  question and acts, the chat's question, a card's line, the notes'
  words and the terminal's own phrases ("/ for commands", "✦", "❯").
  Its other words are its own phrases, under an owner of its own
  (skein's `ui/README.md`, section 9).
- **The link's state** stands in one place on every screen, the bottom
  row's first words, at its first column: a status in the view's words
  after the TUI's own `●`, "Live" once `me` is read on a live link,
  "Live · Behind" while a page's watch reopens
  (`../../view-navigation.md`, 1), "Connecting" while it starts or before `me`, "Offline", "Signed out",
  "Out of date", each in its token's paint (`../theme.md`); out of
  front, a build refused reads "Refused" in place of "Out of date"
  (`refused.md`). At a name, while the native shell's last handshake
  failed (`../host.md`, 1, *The handshake*), the state reads
  "Offline: " and why, in place of "Offline", "Signed out" or
  "Connecting", PLACE as `../directory.md`, 1, *Naming the place* names it: "Offline:
  PLACE's certificate isn't trusted" (`Untrusted`), "… has expired"
  (`Expired`), "… isn't valid yet" (`NotYetValid`), "… is for another
  name" (`OtherName`), and "Offline: the secure connection to PLACE
  failed" (`Failed`), each the TUI's own words, until a handshake
  succeeds; a narrow row cuts it at its end. On the
  sign-in screen it is the row's left half, what closes the TUI its
  right; on every other screen it begins the quiet line, Live included
  (`README.md`, section 1, *The quiet line*). The user's request `tui-21` of
  2026-11-15, after the state stood wherever the words before it ended:
  at the row's start on the welcome, after the project and the model on
  the launchpad, and only while not Live in a talk.

- `sign-in.md`: signing in and renewing from the engine's link.
- `refused.md`: the screen for a build the engine refuses.
- `launchpad.md`: the launchpad, its tabs and their list, and walking
  what needs you.
- `projects.md`: another project, `/project` and its list.
- `chat.md`: a chat's conversation and its question.
- `every-call.md`: Ctrl-t's every call shown, each with its result
  whole.
- `paste.md`: a paste into the box, its placeholder and the message it
  stands in.
- `copy.md`: a chat in its own copy: its start, first line, offers,
  attending and close.
- `design-session.md`: Ask temper's document pane and reply choices; the design session is retired.
- `talk.md`: talking with a standing role, its head, leaving and a
  proposal accepted in place.

## 1. The foot

The launchpad's and a chat's, from the bottom up: the
quiet line, or a list in its place; the box between two rules; on a
chat and a talk, the working row over them.

- **The working row:** a blank row, then the row saying, from the
  browser terminal's running line (`../../pages/chat/terminal.md`, 1,
  *The running line*; `shared::running`), that the agent works and for
  how long, or why the chat waits. It follows the conversation, under
  its last line, and stands just above the box once the conversation
  fills the body, or in the region `tui-working` where no conversation
  is drawn (`working-row.md`, 1).
- **The box,** the region `tui-box`, framed by two rules across the
  window and no sides (skein's `ui/screen.md`, 5.2): one text area
  (`tui-field`) that submits on Enter, named "Ask temper" on the launchpad
  and "Message" on a chat, as the browser's composers are, its name the
  tree's and not laid (skein's `ui/screen.md`, 3, `label`), "New chat" on
  the launchpad with a project (`copy.md`, 1); the focus's
  mark `❯` before it. Its placeholder: "What do you want to do in
  PROJECT?  / for commands" on the launchpad with a project (the words
  then two spaces and the terminal's phrase; `copy.md`, 1), "/ for commands" with no project, "Reply, or ← to leave." on a chat, and on a chat
  that has ended "/new starts another chat, or ← to leave.", as the browser's terminal
  keeps its box for commands there; on a talk its own (`talk.md`, section
  1, *The box*); in a place not yet started its own (section 2, *Not yet
  started*); none while a list stands under it.
  - *With a project its words are the root's:* Home's composer's on the launchpad
    (`Act::ChatWords`) and the chat's on a chat (`Act::MessageWords`),
    so that what the domain reads of them, a command's beginning, a
    send, a list's closing, is the browser terminal's. Its value is
    always those words; its write count moves whenever they change by
    anything but the person's typing (a command cleared them, a chat
    opened).
    With no project, the TUI owns the box's words separately from the
    sign-in field; typing, command completion, the footer and submission
    use that same value. Typing advances the TUI's revision without
    advancing the box's write count. Executing a command, dismissing its
    list and navigation clear the value and advance the write count; the
    link's changes, its sign-in and sign-out among them, leave the value
    alone (*Typed before the sign-in lands*).
  - *The focus:* the box asks for it as each screen opens and keeps it.
    It is the only node a person acts on outside a list, so Tab, Up and
    Down leave the focus where it is (skein's `ui/keys.md`, 2), but
    for the keys into the launchpad's list, the focus's other place
    (`keys.md`, 1), and `q` and `n` type in it: the first screen's "q to
    quit" is gone, and no bare letter is the box's key. Ctrl+C closes the
    TUI from anywhere (`../README.md`, 4). Ctrl-a and Ctrl-e are Home and
    End in it, and Ctrl-p and Ctrl-n Up and Down wherever those move, as
    in Emacs (skein's `ui/keys.md`, 2, *Emacs's keys*). It takes a
    shell's editing keys too (the user's word of 2026-12-02; the same
    6.2): Ctrl-b, Ctrl-f, Alt-b, Alt-f, Ctrl-← and →, Alt-← and → move;
    Alt-Backspace, Alt-d, Ctrl-w, Ctrl-k, Ctrl-u and Ctrl-d delete; Ctrl-y
    puts back the last words deleted. Ctrl-t, on a
    chat or a talk, shows every call whole, or hides them again
    (`every-call.md`, section 1).
  - *← at its start* (the user's word of 2026-11-27, as Claude Code
    and Codex go back): Left with the caret at the box's start, so on
    an empty box any Left, goes back, the box's words kept (*Its words
    kept*); with words, Home or Ctrl-a first, then Left. Ctrl-b goes
    back too on a chat's or a talk's empty box alone (`keys.md`, 1,
    *Ctrl-b on a chat's empty box*). On a chat, an
    ended chat among them, it goes to the
    launchpad as `/new` does, the list's focus on that chat's row
    (`launchpad.md`, 7, *Back from a chat*), the TUI's event `Back`;
    on a talk, as its leaving does, `Leave` (`talk.md`, section 1,
    *Leaving*); in a place not yet started, back where the person came
    from, `Back` (section 2, *Not yet started*). It goes back while no
    list stands under the box but one that stands by itself, the chat's
    question, a reply's choices or a talk's proposal, which stand again
    as before when the person comes back; with a list the person opened
    standing, a command's or one a command opens, the theme's,
    Left is the caret's, Esc closing the list first.
    On the launchpad's empty box Left puts the focus on its list
    (`keys.md`, 1); with words there, and on the welcome, the starting
    screen and the sign-in screen, Left is the caret's alone. The host reads it before skein's
    key reader (`../host.md`, 1, *A key*).
  - *Esc* closes the list standing under the box, or sets it aside, as
    each list says (section 2, *The list* and *A command's list*;
    `chat.md`, section 2; `design-session.md`, section 1; `talk.md`,
    section 1; `launchpad.md`, 6; `keys.md`, 3). With none, on a chat
    whose pane is open, at half or at all, it folds the pane
    (`design-session.md`, 1, *Esc*). With none and no pane open, on a
    chat, a design
    session among them, it stops the agent's turn at once, as `/pause`
    does, the TUI's event `Command { command: Pause }`, the root's
    `Act::Stop`, where `/pause` is offered (section 2, *Offered*),
    whatever the box holds, its words kept; on the launchpad it puts
    the focus on its list (`keys.md`, 1); elsewhere it does nothing.
    It leaves no screen (the user's word of 2026-11-27): not a talk, which
    has no stop (`../../pages/talk.md`, 1, *Not a chat's*), and not a
    place not yet started.
  - *Its words kept* (the user's word of 2026-11-27: leaving a box never
    loses its words): words not sent stay with their box for the TUI's
    run, a chat's and a talk's with its task, the launchpad's, and each
    place not yet started's with its command. Leaving a screen, by Left,
    `/new`, `/talk`, a row of the launchpad's list, a place's
    start or end or a `Show` followed (`../host.md`, 1, *Its pages*),
    keeps the box's words for the screen left, with their pastes
    (`paste.md`, 1), unless they are empty;
    coming back to it puts them in the box, `Act::ChatWords` on the
    launchpad and `Act::MessageWords` on a chat or a talk once its page
    stands, the caret at their end, and the TUI keeps them no longer.
    Sending clears them: words sent leave the box, and a place whose
    first words started its chat keeps none. Nothing is
    stored: they are `Tui`'s and go when the TUI closes. At most
    `limits::KEPT` boxes, 32, are kept: past it, the one left longest
    ago goes first.
  - *Enter:* before the sign-in lands, a command offered then, and any
    other words kept with the notice "Still signing in" (*Typed before
    the sign-in lands*); else the box's
    words, by what they are, in this order: a
    command's beginning, as `README.md`, section 2 says; in a place not
    yet started, its first words (section 2, *Not yet started*); on a chat whose question
    stands, its answer in words (`chat.md`, section 2); with no
    project, nothing; otherwise sent: on the launchpad `Act::StartChat`,
    which asks Ask temper in the project and opens the chat it makes
    (`../../pages/home.md`, 1, *In the TUI*), on a chat `Act::Send`. A refusal or a
    failure the root keeps for the send is drawn under the box, in
    `tui-refused`, in the view's words.
  - *No new line:* a terminal reads Shift+Enter as Enter, so the box
    takes one paragraph; words wrap as the box's lines (`../../README.md`, section 5).
  - *A paste* is taken whole, up to what one message holds. One of
    several lines, or a long one, stands as one placeholder, `[Pasted
    text #N +L lines]`, and is sent as its text (`paste.md`, 1).
- **Typed before the sign-in lands,** the user's request of 2026-11-09,
  after a key typed on the welcome while the TUI signed in was drawn
  nowhere and then thrown away:
  - *Whenever the box is drawn, keys go to the box:* the welcome in
    front, the launchpad's "Connecting to HOST:PORT" while the TUI signs
    in from the engine's or the handed link, the launchpad and a chat.
    The link's field takes keys only while the sign-in screen is drawn,
    `temper_client_tui::sign_in_drawn(root, tui)`, the one test the
    view's choice of screen and the host's routing of a key both read
    (`../host.md`, 1, `Typed`).
  - *The sign-in never clears the box:* the link's changes leave its
    words (*The box*), and the host's going to the launchpad from the
    start's address once `me` names a project (`../host.md`, 1, *Its pages*) carries
    the no-project box's words into Home's composer, `Act::ChatWords`,
    so words typed before `me` was read stay in the box.
  - *Before it lands,* while the link is signed out or the root has not
    yet read `me` (`temper_client_tui::landing(root)`), on the welcome,
    the starting screen and "Connecting to HOST:PORT" alike, the box
    offers the TUI's commands that need no engine, the request of
    2026-11-30, after "/" typed while the box downloaded showed none:
    `/theme`, `/help`, `/log` in front alone, and `/quit`, with `/exit`
    sent whole, in that order and in their words (section 2). "/" and
    their beginnings open the commands' list of those alone (section 2,
    *The list*); each, pressed or sent whole, does what it does once
    signed in (section 2, *Pressed*): `/theme` opens the theme's list,
    `/help` writes its note, which lists these alone, `/log` its note,
    and `/quit` closes as section 2, *`/quit`* and, in front,
    `../box.md`, 7 say. Any other words, a command offered once it has
    landed among them (`/web`, which opens the engine's pages, and
    `/new`), open no list, and Enter keeps them, sends and runs nothing,
    and the notice says "Still signing in" (*The notice*), never the
    unknown command's. Once it has landed, the words are acted on at
    the person's next Enter, as any words are.
- **The quiet line,** the region `tui-bottom`, spread, as the sign-in's
  bottom row (`../../../draft/surfaces.md`, 11.1: the project, the model and
  effort, the link's state, and "N need you", with "Tab" where the
  draft has "/needs", `../../../draft/surfaces.status.md`):
  - *at its left,* first, at the row's first column, "●" and the link's
    state in its token's paint (`README.md`, *The link's state*), on every
    screen and in every state, Live included: the welcome, the starting
    screen, the launchpad, a chat and a talk alike;
    then, each after " · ", the project's name (`tui-hint`) and the
    picker's closed line, the model, its effort, a speed other than
    standard and an account where its provider has two,
    "GPT-6.2 Sol · high · ultrafast · bob@example.com" (`shared::closed_line`,
    `tui-hint`); with no picker (no project, no usable account) the
    closed line and its " · " are left out, and with no project the
    project and its " · " too; on a talk, the project's name and the
    role's (`talk.md`, section 1, *The quiet line*). So the launchpad's
    reads "● Live · Hello · Claude Opus 5.5 · high", and the welcome's
    "● Live" alone. The state's words keep their own width, unpadded:
    "Connecting" turning into "Live" moves the words after it once, at
    the start, and the "●" never moves (the request left padding to the
    designer: padding "Live" to "Out of date" would leave seven blank
    columns on the line read most). The row's left edge stays put as
    the window is resized; its right end, where the right half stands,
    moves with the width;
  - *at its right,* each left out when absent, " · " between two (`tui-faint`):
    in front of a box, on the welcome until the TUI is signed in, the
    box's start (`../box.md`, *The box's stages*), then its state and
    "playground" (`../box.md`); on a chat in a copy, its own change, "T15
    · landing", and its offers set aside, "an offer stands · ↓ shows it"
    (`copy.md`, 5 and 7); "paused · a
    message resumes it" on a chat the person paused (`tui-hint`); on a
    chat whose draft can show, the pane's parts (`design-session.md`, section 1,
    *The quiet line*); on a talk with the person's talk open, its length
    and cost (`talk.md`, section 1); on a chat or a talk while every call
    is shown, "every call shown" and "Ctrl-t hides them" (`tui-hint`;
    `every-call.md`, section 1), and in their place while
    the calls are folded and the conversation holds a run of calls,
    "Ctrl-t shows every call" (`tui-hint`), with no run no hint; while
    something needs the person, "1 needs you", "3 need you", or "3+
    need you" where the read is cut (`tui-signal`): the rail's count of
    the project, on the launchpad as on a chat (`rail::count`,
    `launchpad.md`, 5);
    and, on the launchpad with that count, "Tab" (`tui-hint`), the key
    that reaches Needs you's tab (`keys.md`, 1), "1 needs you · Tab",
    where a chat and a talk say the count alone, "1 needs you" (the
    user's request of 2026-12-05, which took `/needs` away); on
    the launchpad while the focus is off its box or the keys stand,
    their keys, "Enter opens · r rename · d close · ? keys" on a chat's
    row (`tui-hint`), in place of the count and "Tab" (`keys.md`, 5);
    while a notice stands, the notice alone, in place of them all
    (*The notice*).

  The chat's spend is the browser's alone.
- **A narrow terminal:** the header's lines are cut at their ends
  (section 3); then, where the quiet line's two halves, two spaces between them and its
  padding are wider than the window's columns, it leaves out "Tab"
  and its " · ", on a chat or a talk "every call shown" and "Ctrl-t
  hides them" together, or "Ctrl-t shows every call", on a chat the pane's Ctrl-o
  words, each with its " · " (`design-session.md`, section 1), then the closed line
  and its " · ", and skein cuts what
  still does not fit from the left half's end, so the link's state, at
  its start, stands until the window is narrower than it. The rule above a
  conversation's box leaves out the context figure first (`chat.md`, section 1,
  *The rule above the box*). A notice goes after the link's state, before the line's
  other words (*The notice*).
- **The notice,** the user's request of 2026-11-09: a one-line notice
  of the TUI's, at the right end of the quiet line, never in the
  conversation. It is the place the box's state uses in front (`../box.md`),
  made general:
  - *What:* `temper_client_tui::Notice`, one of an unknown command's,
    "Unknown command /WORDS · /help lists them", WORDS the box's words
    after "/" (section 2); "Still signing in" (*Typed before the
    sign-in lands*); the theme taken's (section 2, *`/theme`*); a talk left's
    (`talk.md`, section 1, *Leaving*); a chat closed's, "Closed TN · TITLE"
    (`chat.md`, section 1, *Closing*); a role not found's (section 2,
    *`/talk`*); `/new`'s on the launchpad, "Type here to start a new
    chat." (section 2, *Pressed*); a paste refused and a send
    past what one message holds (`paste.md`, 1); in front, a box's group
    started, "Forgejo started" (`../box.md`, *The box's state*). Its words are
    the TUI's own (`tui-signal`).
  - *Where:* the quiet line's right half, alone: the box's start, its
    state, "playground", "paused · a message resumes it", the count and
    "Tab" give way to it for its time, then stand again. It stands on
    the launchpad, the welcome, the starting screen and a chat alike,
    and on the sign-in screen not at all.
  - *How long:* 6 seconds, a newer one replacing it, timed by the host's
    dues (`../host.md`, 1, *The notice's time*); a send, a key or another screen
    leave it standing.
  - *A narrow window:* where the quiet line's left half, two spaces, the
    notice and its padding are wider than the window's columns, the
    notice goes after the link's state, before the line's other words:
    "●" and the state first, at the row's start, then " · ", the notice,
    and " · " and the rest of the left half, which skein cuts from its
    end: "● Live · Theme: dark. · Hello · Claude Opus 5.5 · high".
  - *Not a notice:* a note of more than a line stays in the
    conversation, `/help`'s and `/log`'s among them, and so do
    `/open`'s "Open ADDRESS in your browser.", which holds an
    address to copy, `/web`'s, which holds the printed link to copy, and
    the box's give up note, which stands for good (`../box.md`).

## 2. The commands

The browser terminal's (`../../pages/chat/terminal.md`, 1,
*Commands*), illustrative (the request's 02):

```
────────────────────────────────────────────────────────────────────────────────
❯ /
────────────────────────────────────────────────────────────────────────────────
❯ /model   Change the model, from the next turn
  /new     Start a new chat
  /open    Open this on the web
  /theme   Auto, light or dark
  /help    Commands and keys
  /quit    Close temper
```

- **Offered** (the user's request of 2026-12-05: a command is offered
  only where pressing it changes what the screen shows, and the
  launchpad's tabs took `/brief`, `/needs` and `/chats`): on the
  launchpad `/model`, `/effort` and `/speed`, then `/theme`, `/help` and
  `/quit`, and no `/new`, its box already starting a new chat (*Pressed*); on a
  chat `/model`, `/effort`, `/speed`, `/pause`, `/close` and `/start-over`, then
  `/new`, `/theme`, `/help` and `/quit`; each of the first
  where the view says the browser's terminal offers it
  (`shared::offered`): `/model` while the picker is changeable, and
  `/effort` while it is and its chosen model has efforts, wherever
  `/model` is, as the browser's terminal offers it wherever its picker
  is (the user's request of 2026-11-08), and `/speed` as `/effort` but while
  that model has speeds (the user's, 2026-12-02); no `/draft` and no
  `/goal` (`design-session.md`, section 1), Ctrl-o showing an Ask temper
  chat's document; with no project `/theme`,
  `/help` and `/quit`; on a talk `/new`, `/theme`, `/help` and
  `/quit` alone, none of a chat's own (`talk.md`, section 1, *Its
  commands*). Never `/font`, the browser's alone, and never `/chats`:
  the launchpad's Chats tab, which Left at a chat's box's start
  reaches (`launchpad.md`, 7, *Back from a chat*), lists the project's
  chats. Before the sign-in lands, on any screen,
  `/theme`, `/help`, `/log` in front and `/quit` alone (section 1,
  *Typed before the sign-in lands*). On the launchpad `/model`, `/effort` and `/speed` change
  Home's composer's choice, which the chat its box starts takes
  (`copy.md`, 1). `/close` and `/start-over` are
  offered only on a chat with no delegate: a close that asks its
  delegates' fates is the web's sheet (`../../README.md`, section 5);
  but `/close` on a chat in a copy, whatever its work (`copy.md`, 9).
- **The TUI's own commands** (`../../../draft/surfaces.md`, 11.4), which the
  root's `Command` does not hold and which never reach the root as
  commands, as `/quit` and `/new` don't: offered on the launchpad with a
  project, `/talk` while the project has a live standing role (Team's roles'
  watch, `../../pages/team.md`, 1, *Its reads*), and `/ask` before the
  root's, `/project` while `me` names two projects or more
  (`projects.md`, 1), `/open`, and `/rename` and `/close` after it with a chat's row
  picked (`keys.md`, 3, *`/rename` and `/close`*); on a
  chat and on a talk `/waiting`, while it has a delegate, live or
  ended (`waiting.md`, 2), `/open` and a chat's `/rename` after it
  (`chat.md`, 1, *Renaming*); in front of a box, `/web` after
  `/open`'s, and first on the welcome, which offers no `/open`
  (`../box.md`, *`/web`, temper in the browser*). Those but `/talk` and
  `/ask` stand after the root's commands offered there, `/help` and
  `/quit` aside, and before `/theme`: after `/speed` on the launchpad
  and after `/new` on a chat or a talk, in the place `/chats` held.
  So the launchpad's
  order is `/talk`, `/ask`, `/model`, `/effort`, `/speed`,
  `/project`, `/open`, `/rename`, `/close`, `/web` in front, `/theme`, `/help`, `/quit`;
  a chat's `/model`, `/effort`, `/speed`, `/pause`, `/close`,
  `/start-over`, `/new`, `/waiting`, `/open`, `/rename`, `/web` in
  front, `/theme`, `/help`, `/quit`; a talk's `/new`, `/waiting`,
  `/open`, `/web` in front, `/theme`, `/help`, `/quit`; the welcome's
  `/web`, `/theme`, `/help`, `/log`, `/quit`. No screen offers `/brief`,
  `/needs`, `/chats` or `/tell` (the user's request of 2026-12-05):
  Tab and `4` reach Status, Enter on a need's row of Needs you walks it
  (`launchpad.md`, 6), the Chats tab lists the chats, and a finding is
  filed from the browser (`../../pages/needs-you.md`, 1, *Tell temper*)
  or by an agent. Sent whole, each is words no command of the TUI's
  names (*Words no command of the TUI's names*). `/theme` is
  the TUI's own wherever it is offered (*`/theme`*), in the place the
  root's held. Their words,
  the TUI's: "A role, about its area", "Ask
  temper", "Open another project", "What this chat
  waits on", "Open this on the web", "Rename this chat", "Open temper in your browser", "Auto,
  light or dark".
  - *`/ask`,* pressed or sent alone, goes to an Ask temper chat not yet
    started (*Not yet started*); `/ask WORDS` asks Ask temper, as the
    box's words did before a chat in a copy took them (`copy.md`, 1). A
    refusal is drawn under the box, as a send's, and the launchpad stays.
    `/change` is gone (`copy.md`, 1).
  - *Not yet started* (the user's request `tui-20` of 2026-11-15, after
    "/ask" pressed left "/ask " in the box and read as doing nothing; it
    replaces `tui-17`'s name left in the box): `/ask`,
    pressed, or sent alone with or without white
    space after the name, on the launchpad, which offers it, goes to its
    place not yet started: the TUI's own, `Tui`'s, as the theme's list
    is, over the launchpad, which stays the root's.
    Nothing reaches the root, and so nothing a model, until the person
    sends words there: the user's word on `tui-17` holds, "when entering
    /change no prompt should be started". It is a place of the TUI's
    rather than the root's `Ask { project }`
    (the request left it to the designer): going back ends the TUI's
    state alone, and the first words take the
    path `/ask WORDS` takes. A screen that doesn't offer the command
    takes such words as any other words.
    - *Drawn* as a chat before its first message: no header and no
      conversation yet, then the foot (section 1): the rule above the
      box as a chat's (`chat.md`, section 1, *The rule above the box*),
      the project, " / " and the place's title alone, without a context
      figure: there is no turn yet. The box is empty, with the focus and
      the place's placeholder, named by the place's title; and the
      quiet line of the launchpad (section 1, *The quiet line*),
      with no "Tab" and no pane parts. Its title, then
      its placeholder, the TUI's own words: "Ask temper"; "Ask temper
      anything, or ← to go back." The placeholder is skein's, painted
      while the box is empty
      (skein's `ui/screen.md`, 5.4), as a talk's "Talk to NAME, or ←
      to go back." is (`talk.md`, section 1).
    - *Its box* holds Home's composer's words (`Act::ChatWords`). Going
      to the place
      keeps the launchpad's words for it and puts the place's own
      kept words in the box (section 1, *Its words kept*), a command
      pressed leaving none (*Pressed*); it clears the launchpad's row
      picked and ends a walk standing. On its box Up reaches no list
      and Ctrl-o moves no pane.
    - *Its first words,* sent, do what `/ask WORDS` sent on the
      launchpad does: they ask Ask temper. The place
      stands while the start is asked, the words in its box, and ends as
      the root opens the chat the words made; a refusal stands under its
      box, the words kept and the place standing, so that the person
      can send again. Enter on an empty box, or one
      of white space alone, does nothing.
    - *Words that begin with "/"* are as on the launchpad: its
      commands offered, listed and pressed as there (*Offered*, *The
      list*, *Pressed*), the place standing; `/ask` alone keeps the
      place; `/ask WORDS` sent whole does as on the launchpad.
    - *Left at its box's start* with no list standing (section 1, *←
      at its start*) goes back where the person came from: the place
      ends, starting nothing, its words kept, and where a refused start
      left the root at `NewChat`, the root goes back to `Home { project
      }`. Esc leaves no place: with a list standing, it closes the list,
      as anywhere, and otherwise does nothing.
    - *It ends* too as the root goes to any other page: a chat or a
      talk opened, a `Show` followed (`../host.md`, 1, *Its
      pages*), the link signed out; and by `/new` sent whole, as on the
      launchpad (*Pressed*); never by the `NewChat` or `Home` its
      own start passes through.
  - *`/project`* lists the person's other projects, and `/project
    WORDS` goes to one (`projects.md`, 1).
  - *`/open`* opens the object in focus on the web, the opener given
    the origin printed (`Origin::print`, `../README.md`, 1),
    `http://HOST:PORT` or `https://NAME`, and the page's path (`address::print`) as one
    argument, as the approval's tab is opened (`../../sign-in.md`, 1.1): on the launchpad
    the picked row's page, a chat's (`/chats/T`), a goal's
    (`/tasks/T`), a need's or a role's (`keys.md`, 3, *Its page on the
    web*), else the project's Home (`/projects/P`); on a chat
    its page, or, where a goal was started from its draft, that goal's
    (`/tasks/T`, `../../pages/goal.md`, 3). Only the page's address: never a link, a code or a
    secret. Where no browser opened (no opener, or it failed), the TUI
    notes "Open ADDRESS in your browser." until the next send or screen.
  - *`/web`,* in front of a box alone, opens temper in the browser: the
    box's printed link while it is live, which signs the browser in as
    the owner, and once a browser has signed in by it the web's Home, as
    `/open` opens it; with no opener, the link in a note to copy
    (`../box.md`, *`/web`, temper in the browser*).
  - *`/talk`* (`../../../draft/surfaces.md`, 11.3), pressed or sent alone,
    opens its list (*A command's list*); sent with words, `/talk WORDS`
    opens the talk with the first of the project's live standing roles,
    in Team's order, whose name begins with WORDS, ASCII letters' case
    aside: the root to its `Talk { project, task }` (`talk.md`, section 1),
    followed as a chat opened from Chats is. With none, the notice
    "No role on PROJECT is named WORDS · /talk lists them", and the box
    keeps its words.
- **Pressing changes the screen:** a screen offers a command only
  where pressing it changes what it shows (the user's request of
  2026-12-05). Checked then: `/new` on the launchpad changed nothing
  and is offered on a chat and a talk alone (*Pressed*), and `/brief`
  on the Status tab, gone with `/brief`. Every other command offered
  opens a list, a note, a place, a confirmation or another screen,
  pauses the chat, or opens a page in the browser, `/open` and `/web`,
  else their note.
- **Their words:** each command's name and the browser terminal's words
  (`shared::description`), but the closing command's, and the TUI's own
  commands' (above).
- **`/quit`,** the user's request of 2026-11-09: the root's
  `Command::Exit` is named `/quit` in the TUI, `temper_client_tui::QUIT`,
  listed, completed and in `/help`'s note under that name, its words
  "Close temper", in front "Close temper and stop the box" (`../box.md`), and
  its question while work runs as `../box.md` asks it. `/exit` sent whole is
  the same command, never listed or completed, and its beginnings begin
  no command of its own; but on a talk `/exit` sent whole leaves the
  talk, as Left at its box's start does (`talk.md`, section 1, *Leaving*), and `/quit` closes. The browser's terminal keeps `/exit`: the
  view's `shared` words are unchanged, and the TUI names the command
  itself.
- **The list:** the box's words beginning with "/" and holding no white
  space open the commands under the box in the quiet line's place, the
  region `tui-list`: an options menu after the box (skein's `ui/tree.md`,
  1.2, *options*), named "Commands", with no head, every command offered
  there, in the order *Offered* and *The TUI's own commands* give, its
  name and, as its description, its words (`tui-command`). Typed on,
  the list stays whole and still (the user's word of 2026-12-01, "I'd
  expect to get the focus and highlight in the matching command"),
  where Claude Code's, and this one before, kept only the commands
  that match: those whose name begins with the words match, the first
  of them active; the rest keep their places, disabled and faint
  (`tui-faint`, no `tui-command`; skein's `ui/screen.md`, 5.3). While
  it stands the box keeps the focus: Up and Down move the active
  command among those that match, Enter presses it, Tab completes its
  name (skein's `ui/keys.md`, 2), Esc closes the list and clears
  the words (`terminal::Act::Dismiss`). A command moved to stays active
  while it matches, and gives way to the first that does once it
  doesn't (skein's `ui/screen.md`, 5.4). With no command beginning with
  the words, no list stands. On a project's launchpad a bare word
  lists the commands it begins (`launchpad.md`, 7, *Commands from a
  bare word*).
- **Pressed,** or sent whole, which with its list standing is the same
  press: `/quit` closes the TUI (`../README.md`, 4) and never reaches the root;
  `/new` on a chat or a talk opens the launchpad (`../host.md`, 1), whose next question starts a new
  Ask temper chat; any
  other is the root's `terminal::Act::Run {
  command }`, so that its list opens, its note is written or its act is
  taken, as in the browser's terminal. The box is cleared.
  - *`/new` on the launchpad* (the user's request of 2026-12-05, after
    "/new" sent on the launchpad's Chats tab left the screen as it was):
    not offered there, so never listed or completed, and its beginnings
    begin no command of its own, as `/exit`'s don't; but sent whole, with
    or without white space after it, it is still the command and never
    words sent as a chat: the box is cleared, a place not yet started
    standing ends (*Not yet started*), a walk standing ends, the row
    picked is cleared, the Chats tab opens with the focus in the box
    (`launchpad.md`, 7, *Coming back*), and the notice says "Type here
    to start a new chat." (section 1, *The notice*). It reaches the root
    as no command: the root stays at `Home { project }`, its composer's
    words cleared (`Act::ChatWords`). Before the sign-in lands it is
    kept, as any words then (section 1, *Typed before the sign-in
    lands*).
- **Words no command of the TUI's names:** words that begin with "/",
  hold no white space and begin no command the TUI offers there are
  cleared from the box (`terminal::Act::Dismiss`), nothing is sent, and
  the notice says "Unknown command /WORDS · /help lists them" (section 1, *The
  notice*), in the TUI's own words, never a note in the conversation.
  So `/font`, which the root knows, is unknown here, and so are
  `/brief`, `/needs`, `/chats` and `/tell`, which no screen offers
  (*Offered*): "/tell" sent is cleared with "Unknown command /tell ·
  /help lists them". Before the sign-in
  lands, such words are kept instead, with "Still signing in" (section
  1, *Typed before the sign-in lands*).
- **Words after a command that takes none:** the commands that take
  words are the TUI's own `/ask`, `/talk` and `/project`
  (*The TUI's own commands*); any other command's name followed
  by a space and more, `/new WORDS` or `/theme WORDS`,
  presses nothing and begins no command: Enter sends the words as the
  box's other words (section 1, *Enter*). So no command takes a row's
  number (the user's word of 2026-11-27): Chats' rows draw
  none, and a chat's place among them moves as rows come and go; the
  list's keys reach the rows and Enter opens one (`launchpad.md`, 4;
  `keys.md`, 1).
- **A command's list,** under the box in the quiet line's place, an
  options menu after it, its head a line of its own at the row's start
  (`tui-list-head`), its choices its items, the current one active;
  taking one closes it, Esc closes it, and words typed close it (the
  root's):
  - `/model`: the view's head, "Model. A change applies from the next
    turn."; the picker's models, each its shown name and, as its words,
    what pays and "default" on the default's (`shared::models`), taking
    one `choice::Act::Model`. A provider with no model, which the
    browser's terminal lists with "Connect a plan or key ›", is left
    out: connecting an account is the web's (`../../../draft/tui.md`,
    section 2).
  - `/effort`: "Effort. A change applies from the next turn."; the
    chosen model's efforts (`shared::efforts`), `choice::Act::Effort`.
  - `/speed`: "Speed. A change applies from the next turn.";
    "standard", then the chosen model's speeds (`shared::speeds`), the
    current one active, each with what it costs as its words, as the
    picker's "Speed" says it (`../../pages/chat/composer.md`, 1, *The
    work's account and model*), `choice::Act::Speed`.
  - `/talk`, the TUI's own: "Talk with a role on PROJECT"; the project's
    live standing roles in Team's order, as its rows hold them
    (`team::shown_at`'s `roles`, `../../pages/team.md`, 1), each its name and,
    as its words, the areas it holds joined by ", " (`team::areas`), else
    its Now's first line, else none (`tui-option`); taking one goes to its
    `Talk { project, task }`, as `/talk WORDS` does. Its state is `Tui`'s,
    as the theme's list's is.
  - `/close` and `/start-over`: the confirmation's question as the head
    and its two acts as choices, "Close" or "Start over" first, then
    "Keep it open" or "Keep this one" (`shared::confirmation`):
    `Act::Confirm` and `Act::Cancel`. "Close" taken goes back to the
    launchpad once the close is done (`chat.md`, section 1, *Closing*).
- **`/help`'s note:** the commands the TUI offers there, each name
  padded with spaces to the longest and two more, then its words; then
  its keys, a line each, the user's word of 2026-11-27: "Enter sends",
  "Tab completes a command"; on a chat, a talk and in a place not yet
  started "← at the start goes back"; on the launchpad with a project
  "? shows the keys" (`keys.md`, 6) and "5 opens Config, your
  preferences" (`config.md`); "PgUp and PgDn read back"; on a
  chat whose pane can show "Esc closes a list, folds the pane or stops
  the agent", on another chat "Esc stops
  the agent or closes a list", elsewhere "Esc closes a list"; on a chat
  whose pane can show "Ctrl-o cycles the draft pane"; on a chat and a
  talk "Ctrl-t shows or hides every call" and "Ctrl-g shows what it
  waits on"; and "Ctrl+C closes
  temper". The
  root keeps the note (`terminal::Note::Help`); its words are the TUI's.
- **`/theme`,** the user's request of 2026-11-09, since a flip on the
  terminal's own ground showed as almost nothing: the TUI's own command,
  `Own::Theme`, never the root's `Command::Theme` in the TUI. Pressed,
  or sent whole or begun, it opens the theme's list under the box in
  the quiet line's place, as a command's list stands, the box's words
  cleared: its head (`tui-list-head`) "Theme. Auto follows your
  terminal."; then "Auto", its words what Auto reads now, "light, as
  your terminal says", "dark, as your terminal says", or "dark: your
  terminal doesn't say" where the terminal says no scheme (`../theme.md`, *The
  scheme*); "Light"; and "Dark", with no words (`tui-option`); the
  theme chosen active. While it stands the box keeps the focus: Up and
  Down move the active choice, Enter takes it, Esc closes the list, and
  words typed close it.
  - *Taking one,* `Event::Theme { choice }`: the TUI draws in it at
    once (`../host.md`, 1, *The look*), keeps it for the next run (`../theme.md`, *The theme
    chosen*), lowers the list, and gives the notice "Theme: auto, light
    as your terminal says.", "Theme: auto, dark as your terminal
    says.", "Theme: auto, dark: your terminal doesn't say.", "Theme:
    light." or "Theme: dark." (`README.md`, section 1, *The notice*).
  - *Its state:* the TUI's, `Tui::theme_list`, as the quit question's
    is (`../box.md`), and never the root's: the root's lists and notes don't
    hold it.
  - *The browser's terminal's* `/theme` is the root's and flips, as
    before (`../../pages/chat/terminal.md`, 1).

## 3. The header

The user's request `tui-14` of 2026-11-15, after pi's, drawn as its
mockups by `tui-16` of the same day: a blank row and two lines at the
top of the launchpad and, in front of a box, of the welcome and the
starting screen (`../box.md`), where those drew the framed region
`tui-top`; then a blank row. Illustrative, in front, at 150 by 39, and
out of front, the first row blank in both:

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  temper box · a whole deployment on this machine
```

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  127.0.0.1:8367
```

- **The region** `tui-header` (`../theme.md`, *Its regions*): at the
  top, a blank row, then its two lines, no border and a padding of 1, so
  that the mark starts at the window's second column, the column the
  body's sections start at (`tui-sections`, padding 1), and the mark's
  lower row lines up with the body's text (the user: "let's reduce the
  left side padding of the text to 1 blank instead of 2"); a blank row
  under it, before the body's first section. The blank row on top is
  the header's own, wherever the header stands (the user: "I'll put a
  blank line on top"). It holds nothing but the mark and its two lines:
  no project, no state, no notice.
- **The mark,** fabrig.ai's factory, its smoke, chimney and sawtooth
  roof: six cells by two lines, in half blocks as pi draws its logo,
  each cell two square pixels, the upper and the lower. Its pixels, six
  by four, top to bottom, `C` cyan `#00C4FE` (`tui-mark-cyan`), `B`
  blue `#1B76FD` (`tui-mark-blue`), `V` violet `#8E2CF8`
  (`tui-mark-violet`), `.` none:

  ```
  ..CCC.
  .BC...
  .B.V.V
  BBVVVV
  ```

  A cell with no pixel is a space; with both of one colour, `█` in it;
  with the upper alone, `▀`, and with the lower alone, `▄`, in its
  colour; with two colours, `▀` in the upper's on the lower's as its
  background, which no cell of this mark has. Its rows are so ` ▄█▀▀ `,
  blue, cyan, cyan and cyan, and `▄█▄█▄█`, blue, blue and violet four
  times. Its colours are the brand's, the same in both themes, drawn at
  the terminal's depth (`../theme.md`, *The colours' depth*).
- **A terminal that can't draw it:** Apple's Terminal, where pi falls
  back too, its block elements drawn with gaps between rows: the binary
  reads `TERM_PROGRAM`, and `Apple_Terminal` there is `Start.plain`
  (`../host.md`, 1). With it the mark and the two cells after it are
  left out, and the two lines start at the region's padding, one column
  in, as the body's sections do: the word "temper" alone stands where
  the mark was. The blank row on top stands as with the mark.
- **Its first line,** two cells after the mark: "temper" (`tui-name`),
  then a space and the build as `temper --version` prints it after
  "temper ", its version and commit, "0.0.0 (b948f40d6df1)"
  (`tui-hint`): `Start.version`. An empty one, a recording's from
  before it, draws "temper" alone.
- **Its second line,** under the first's start: in front of a box,
  "temper box" (`tui-name`; the view's word, `../../pages/welcome.md`,
  1, *Its frame*), " · " (`tui-faint`) and "a whole deployment on this
  machine" (`tui-hint`), the TUI's own words, where the browser's
  welcome keeps "on this machine, to try it" (the user's word);
  elsewhere, the place the TUI is on, as the origin names it
  (`tui-hint`): `place(origin, false)`, a box out of front among them
  (`../directory.md`, 1, *Naming the place*).
- **What the framed top held** goes under it: on the launchpad,
  "Connecting to PLACE" (PLACE as the second line names it), out of
  date in front and a sign-in not kept (`launchpad.md`, 1, *Before a
  project*), or with a project the tab row; the headline, the brief
  and its byline and the playground's banner are the Status
  tab's (`launchpad.md`, 3); on the welcome, out of date, its first
  section (`../box.md`, *The welcome*). The project's name and
  "playground" are the quiet line's alone (section 1, *The quiet line*;
  `../box.md`).
- **Narrow:** a line wider than the window, its padding counted, is cut
  at its end by skein (skein's `ui/screen.md`, 5.2); the mark is never
  left out for the width.
- **Not the header:** the sign-in screen keeps its framed top, which
  holds its form, and a talk its framed head, which holds the role
  (`talk.md`, section 1); a chat has no header. The request named the
  welcome and the launchpad, and neither of those two holds what the
  header holds.
- **Its tests:** rows of the view for the blank row on top, the mark's
  cells, columns and tokens, the plain start at column 1, the two places
  and an empty version; golden frames at 80 by 24, dark and light, of
  the launchpad and the welcome with it, and at 150 by 39 of the welcome
  in front, the request's frame (`tui-16`'s rows, `../box.md`, *The
  welcome*).
