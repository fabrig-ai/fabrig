# The TUI's host and seam

The TUI's host and seam are split from [the TUI](README.md).

## 1. Its host and the seam

- **One seam,** shaped as the browser's host's (`../web/journeys.md`, section
  2): `temper-client-shell-tui`'s `host::Host`. What reaches it is a
  report, what it asks back is its duties, and it lays the frame. The
  loop (4), the client's joint world (`../testing.md`) and the TUI's
  recorder and replay (`../../draft/tui.md`, section 5) all call it, and
  nothing else of it.
- **It holds** temper's client root, `temper-client-domain`'s `Domain`,
  linked, as `temper-box open`'s native client holds it (`../line.md`, 2); the TUI's
  state and view (`pages/README.md`); the focus; and the frame. It holds no io, no
  file, no clock and no randomness of its own: what it does is a
  function of its reports, its clocks and its seed.

  ```rust
  pub struct Start {
      pub size: skein_ui_screen::Size,
      pub scheme: Option<temper_client_tui::Scheme>,  // the terminal's word, or none (6.15)
      pub background: Option<skein_ui_screen::Rgb>,  // the terminal's answer to OSC 11 (6.15)
      pub address: temper_client_tui::Origin,         // the origin (1)
      pub working: Box<[u8]>,                         // the run's starting directory, shown in the file path prompt
      pub local: bool,                                // an engine's link file to read (6.12)
      pub boxed: bool,                                // on a box (6.12)
      pub kept: Vec<jig_client::Record>,              // the small store's records, `theme` among them (6.15)
      pub credential: Option<skein_lib::Secret>,      // DIRECTORY/token's
      pub note: Option<temper_client_tui::Note>,      // DIRECTORY/sign-in's, for this address
      pub project: Option<u32>,                       // DIRECTORY/project's, the project last visited
      pub plain: bool,                                // a terminal that draws no mark (`pages/header.md`)
      pub version: Box<[u8]>,                         // the build, as `temper --version` prints it after "temper "
  }
  pub enum Report { Start(Start), Due, Key(skein_ui_screen_terminal::Key), Resize(skein_ui_screen::Size),
      Heard(jig_client::Event), Kept { written: bool }, Opened { opened: bool },
      Local { link: Option<skein_lib::Secret> },      // the engine's link file, read
      Handshake { failed: Option<temper_client_tui::Handshake> }, // the native shell's last TLS failure
      Listening { port: Option<u16> },                // the loopback listener's port, or none (`pages/sign-in.md`, 4)
      Returned(loopback::Returned) }                  // one request the loopback listener read
  pub enum Handshake { Untrusted, Expired, NotYetValid, OtherName, Failed } // temper_client_tui's
  pub struct Duties {
      pub asked: Vec<jig_client::Request>,            // to the native shell, in order, the TUI's `theme` record among them
      pub keep: Option<Option<skein_lib::Secret>>,    // the credential to write; Some(None) erases it
      pub note: Option<temper_client_tui::Note>,      // the origin's sign-in to write (6.12)
      pub address: Option<temper_client_tui::Origin>, // the origin signed in to (6.12)
      pub visited: Option<u32>,                       // the project visited, when it changes
      pub local: bool,                                // the engine's link file to read (6.12)
      pub open: Option<Box<[u8]>>,                    // an address for a browser
      pub listen: bool,                               // the loopback listener to open
      pub unlisten: bool,                             // the loopback listener to close
      pub answer: Option<loopback::Answer>,           // the answer to this report's `Returned`
      pub close: bool,
  }
  // temper-client-shell-tui's `loopback` (`pages/sign-in.md`, 4)
  pub struct Returned { pub get: bool, pub target: Box<[u8]>, pub host: Option<Box<[u8]>> }
  pub enum Answer { Redirect { to: Box<[u8]> }, NotFound }
  pub fn grant(returned: &Returned, port: u16) -> Option<skein_lib::Secret>; // the one path's grant, or none
  impl Host {
      pub fn new(settings: &Settings, seed: u64, now: Time, wall: Wall) -> Host;
      pub fn clocks(&mut self, now: Time, wall: Wall);
      pub fn report(&mut self, report: Report) -> Duties;
      pub fn frame(&mut self) -> &skein_ui_screen::Frame;
      pub fn tree(&self) -> &skein_ui::Tree;
      pub fn event_of(&self, key: &skein_ui_screen_terminal::Key) -> Option<temper_client_tui::Event>;
      pub fn deadline(&self) -> Option<Time>;
  }
  ```

- **The reports:** `Start`, once and first, with the window's size, the
  scheme the terminal says, or none where it says none, the terminal's
  background where it answered (`theme.md`), the
  address, whether the TUI has an engine's link file to read
  (on Linux, `XDG_RUNTIME_DIR` absolute; on macOS, always), whether it
  is on a box (`directory.md`, 1, *On a box*), the small
  store's records and the credential as the native shell loaded them,
  the note as the binary read it for this address (2), the project
  last visited there as the binary read it (`directory.md`, 1), whether the
  terminal draws the header's mark, `plain` where `TERM_PROGRAM` is
  `Apple_Terminal`, and the build the header names, `temper-version`'s
  version and commit as `temper --version` prints them after "temper ",
  "0.0.0 (b948f40d6df1)", which the binary hands down, since no library
  links `temper-version` (`pages/header.md`); `Local`,
  the engine's link file read for the duty `local`, its bytes or none;
  `Due`, the root's
  deadline reached; `Key`, one key as skein's decoder made it (skein's
  `ui/keys.md`, 1); `Resize`, the window's new size; `Heard`, one of
  the transport's or the small store's events, as the native shell gives
  them; `Kept`, the credential's write ended, written or not; `Opened`,
  the browser's opener ended, done or not (`../sign-in.md`, 1.1);
  `Handshake`, the native shell's last TLS failure changed (*The
  handshake*, below); `Listening`, the loopback listener the duty
  `listen` asked for listening at its port, or none where the run has
  no opener or couldn't listen; `Returned`, one request that listener
  read, its method `GET` or not, its target and its `Host` as sent, at
  most `limits::RETURN_HEAD` (`pages/sign-in.md`, 4); `Read`, a file
  the duty `read` named, as the run read it, and `Written`, a download
  the duty `save` named, written or why not (*A chat's files*, below).
  Any report before `Start` is the host's defect.
- **The handshake** (`../../draft/tui-remote.md`, 4): at an `https://`
  origin, the run reads the native shell's `Shell::refused` after each
  iteration (jig's `protocol/client/shells.md`, section 1) and, when it
  changed, reports it as the TUI words it, `temper-client-tui`'s
  `Handshake`: skein-tls's `Certificate::Issuer` or `Invalid`,
  `Untrusted`; `Expired`; `NotYetValid`; `Name`, `OtherName`; any other
  TLS error, `Failed`; none once a handshake succeeded. The host keeps
  it in the TUI's state, and while it holds a failure the link's state
  says why (`pages/README.md`, *The link's state*). A connection that
  fails below TLS is no handshake's, and says "Offline" alone, as on
  loopback. At an `http://` origin the run reports none.
- **The duties** of each report: the root's requests for the native
  shell, in order, each routed as `temper-box open` routes them (`../line.md`, 2), and
  after them the TUI's `theme` record to save, when the person took a
  theme (`theme.md`, *The theme chosen*); the
  credential to keep, or none to erase it; the note to write, when the
  sign-in's standing changes (`pages/README.md`); the address signed in to, once, the
  first time the link is live with a party; the project visited, when it
  changes (*The project visited*, below); the engine's link file to
  read, each time the TUI signs in from it (`pages/README.md`); an address for a
  browser to open, once for each approval asked (`../sign-in.md`, 1.1); the
  loopback listener to open, for each one-click ask, and to close, once
  its ask ends (`pages/sign-in.md`, 4); the answer to a `Returned`
  report's request, in that report's duties, which the run writes to
  that request's connection; a file to read and a download to write
  (*A chat's files*, below); and closing, once.
  After closing, every report but `Heard` and `Kept` does nothing, so
  the native shell's last write still lands.
- **A chat's files** (`../pages/chat/files.md`, 2.1 and 3;
  `../../draft/chat-files.md`, 7, *The terminal*): the root's state for
  them is the browser's, one state; the terminal's host gives the root's
  `Files` and answers its `Save` through the run, since the text shell
  carries out no effect. The terminal's commands and composer are in
  `pages/README.md`, 2, *File commands*.
  - *Given:* Enter on a nonempty file path, or `/send PATH`, asks the
    run to `read` one literal path, relative to the directory `temper`
    started in unless absolute. The host gives the prompt this starting
    directory. Path input is separate from the message and its pastes. The run reads it as one regular file, at most the
    composer's bound (`../pages/chat/files.md`, 5) and one byte more,
    and reports `Read`: the path's last part as the file's name, and its
    bytes whole; past the bound, its size; or unread, where it is no
    regular file, can't be opened or read, or its path has no last part.
    Only a report for the current attempt on the same still-eligible
    chat gives the root `Files` with that file and none `more`
    (`../pages/chat/files.md`, 2.1). Esc or leaving the chat abandons
    the attempt, even if the person returns before the report. One
    outstanding read at a time; a repeated Enter cannot send.
  - *Sent:* Enter on a chat's box with no words and files attached
    sends them as Send with words does (`../pages/chat/files.md`, 2.2);
    with words, the files go first, then the words.
  - *Saved:* the root's `Save { task, number, name, bytes }` is the
    duty `save`. The run writes the bytes into its download directory as
    a new file of that name, never replacing one, and reports `Written`,
    the file's path or why not: a name that isn't one path part (empty,
    `.`, `..`, or holding `/` or a NUL), a file of that name already
    there, or the write's error. The host gives the root `Saved { task,
    number, saved }`, `Written { path }` or `Failed { why }`. When the
    root accepts a successful report for the pending save, the host
    posts the `Saved: PATH` notice, timed from that report. Startup
    supplies the directory `temper` started in for downloads as well as
    relative path reads (`../../draft/chat-files.md`, 7).
    A host started without a download directory answers `Save` with
    `Failed` and asks no duty.
- **The note:** after each report, once the link is live with a party,
  an expiry it names (`link().expires`, jig's `client/domain/client/watches.md`,
  2) that differs from the note's `Until` is a duty to note `Until`
  it. A sign-in judged ended (`pages/README.md`) is a duty to note `SignedOut`, once.
- **The credential:** after each report the host reads it from
  `jig-client`'s `link()`, through the root. One that differs from the
  one kept is a duty to keep it, before the launchpad is drawn on it;
  none, while the link is signed out by any means (a sign-out
  elsewhere, a sign-in ended, a held credential the engine does not
  know), is a duty to erase it. A sign-in kept by the engine leaves the
  credential as it was, and writes nothing (`../sign-in.md`, section 1).
- **A key** goes through skein's key reader (skein's `ui/keys.md`,
  2) on the tree and the focus the last frame laid, so that a key
  acts on what the person saw: an act on a node becomes the TUI's event
  through its view, if the view names one (`pages/README.md`); the focus moved draws
  again; Ctrl+C closes. Some keys go first to the view, each read as
  the key skein's `alias` says it stands for (skein's `ui/keys.md`,
  2, *Emacs's keys*), and skein's key reader is not asked for one
  that makes an event there. A key whose alias is a page key, Ctrl-v
  as PgDn, Alt-v as PgUp and Ctrl-Alt-v as Alt-PgDn (skein's
  `ui/keys.md`, 2), the host takes
  as that page key once, as it takes the key, before any other reading,
  and `Host::event_of` (below) the same way: the view's keys, the keys
  screen's, the row's rename and the key reader all read PgUp or PgDn,
  the catch-up space is let go as for them, and skein's alias table
  stays the one place naming the alias. A recording keeps the key as it
  came, with the event the page key makes, so a replay pages alike
  (`journeys.md`, 3.3). The keys read first: Ctrl-o, the pane's
  (`temper_client_tui::pane_key`, `pages/design-session.md`, 1); on a
  chat whose pane shows, its keys Alt-PgUp and Alt-PgDn, whatever holds
  the focus, given to skein's key reader as they are at half, where
  they page the side region, and as PgUp and PgDn at all, where they
  page the body and let the catch-up space go as those do, making no
  event (`pages/design-session.md`, 1, *The pane's keys*); Ctrl-t,
  every call's, on a chat or a talk (`temper_client_tui::calls_key`,
  `pages/every-call.md`, 1); on the
  launchpad, the keys from the box into its list, Tab and Shift-Tab
  from the box while no list stands under it, `?` on its empty box, and
  every key while the list holds the focus or the keys stand
  (`pages/keys.md`, 1, 2 and 6); and Left itself,
  never Ctrl-b, which `alias` gives as Left, with
  the host's caret at 0 in the box, where the view says it goes back
  (`pages/README.md`, 1, *← at its start*); in the box, a paste, and
  Backspace right after a placeholder (`pages/paste.md`, 1), and on the
  sign-in screen a paste, cut to the link's 512 bytes (`pages/sign-in.md`,
  1, *The paste*). Ctrl+_ (`ControlUnderscore`) is the prompt's undo
  (`pages/keys.md`, 1). The host keeps up to 32 edits and 512 KiB of
  snapshot bytes, including paste text, dropping the oldest to make
  room. It keeps the old caret, words and pastes before an edit changes
  them. Undo takes the newest snapshot without keeping another, and a
  different draft or a replacement of the prompt's words outside an
  edit drops the history. So does a send in flight, even if a chat start
  or file upload still shows the same words. The key reader's last
  deletion stays beside the focus for the run, independent of undo
  (skein's `ui/keys.md`, 2, *The last deletion*). Any other key goes to the
  key reader. Escape, which no node of the TUI's names, makes the event
  the view says (`temper_client_tui::escape`): while it draws a list,
  `Dismiss` on a command's list, `Aside` on the chat's question or a
  talk's proposal, and each list's own as `pages/README.md` says; on the
  launchpad's list, `Picked { row: None }`; with none, on a chat where
  `/pause` is offered, `Command { command: Pause }` (`pages/README.md`,
  1, *Esc*); and nothing otherwise, on a talk and in a place not yet
  started among them. `Host::event_of` gives the event a key
  would make, without giving it.
- **The frame:** `Host::frame` lays the view's tree with skein's
  renderer at the window's size, in the theme of the scheme the root's
  look names and the start's background, `temper_client_tui::theme(scheme,
  background)` (*The look*, below; `theme.md`), with the host's focus (skein's
  `ui/screen.md`, section 5). After each report the host has already
  built its view from the root and the TUI's state, so `Host::tree` is
  the tree the next key reads.
  - *The body's rows:* laying a frame measures the rows its body has,
    what the top and bottom bands leave of the window (skein's
    `Focus::rows`, `ui/screen.md`, 5.2). Where they differ from the
    rows the TUI's state holds, `Tui::body_rows()`, 0 before the first
    frame, the host tells the TUI (`Told::Body { rows }`), builds its
    view again and lays it again before the frame is written, so that
    no frame written draws the launchpad's list for another body
    (`pages/launchpad.md`, 1, *The window*). The body's rows follow
    from the bands alone, never from the body's tree, so the second
    laying measures what the first did; a resize, the box growing a
    row or a list standing under it each change them.
- **Its pages:** the root starts at `Inbox { filter: ALL }`, as `temper-box
  open`'s does, and the host moves it:
  - *to the launchpad,* `Went(Home { project })`, the project last
    visited (*The project visited*, below) while `me` names it, and
    otherwise the first of `me`'s projects in `me`'s order, after the
    report in which the link is live with `me` read and naming a project
    while the root is still at its start's address; until then, and while `me` names none, the root
    stays there and the TUI draws the launchpad with no project (`pages/launchpad.md`, 7),
    or in front of a box the welcome (`box.md`);
  - *where the root asks:* a `Request::Show` or a replacing one, a chat
    started, a role's talk chosen by `/talk`
    (`Talk { project, task }`, `pages/talk.md`), is followed at once as `Went`
    to that address, as the browser's host follows it, within the same
    report; an address the TUI draws no page for, `Ask { project }` after
    Start over among them, is followed to `Home` of its project, or of
    the root's;
  - *from a talk:* Left at its box's start, or `/exit`
    sent whole there, `Went(Home { project })`, the talk's project, which
    leaves the talk, with the notice of a talk left (`pages/talk.md`,
    section 1, *Leaving*);
  - *by `/new`* on a chat or a talk, or Left at a chat's box's start: `Went(Home { project
    })`, the root's project; `/new` sent whole on the launchpad goes
    nowhere, the root staying at its `Home` (`pages/README.md`, 2,
    *`/new` on the launchpad*);
  - *not for a place not yet started* (`pages/README.md`, 2, *Not yet
    started*): it is the TUI's state over the root's page, which stays
    where it was until the place's first words are sent; the root's
    going to any other page ends it, but the `NewChat` or `Home` its own
    start passes through;
  - *back to the start's address,* `Went(Inbox { filter: ALL })`, after
    the report in which `me` no longer names the root's project, the
    playground's reset among them (`box.md`), so that the next project `me`
    names is gone to as at the start.
  With each move the box's words go as `pages/README.md`, 1, *Its words
  kept* says: the host keeps the words of the box it leaves in `Tui`,
  and gives the box it comes to its own kept words once its page
  stands.
  Every other duty of the root's but its requests to the native shell,
  `KeepLook` and `Screen` among them, is the browser's and is dropped,
  as `temper-box open` drops them.
- **The project visited** (the user's word of 2026-12-02, "save the
  last visited project"): the project whose launchpad, chat or talk the
  TUI draws: `Home { project }`'s, with a project, a talk's `Talk {
  project, .. }`'s, and a chat's, its task's project once its row is
  read; another screen, the welcome or the sign-in, visits none and
  keeps the one before. The host
  keeps the last one, at first `Start.project`; after each report, a
  project visited other than the one it keeps is the duty `visited`,
  and the one it keeps from then, so the start going back to the
  launchpad (*Its pages*) goes to it while `me` names it. Once closed,
  the binary keeps the last `visited` as `directory.md`, 1 says.
- **The look:** right after `Start` the host gives the root `Event::LookKept
  { look: Look { terminal: true, theme, font: Font::DejaVu } }`, `theme`
  the scheme of the theme kept (`theme.md`, *The theme chosen*), and again
  with the scheme of each theme the person takes, so that the root's terminal machinery is the TUI's
  as a browser's chat terminal's is (`../pages/chat/terminal.md`, 1): commands
  sent whole, the lists they open, the notes, a confirmation as a list,
  a chat's question read while it waits on the person. After each
  report, a theme of the root's look other than the one drawn is the
  theme drawn from then on (`theme.md`).
- **The launchpad's reads:** right after that first `LookKept` the host
  gives the root `Event::Launchpad`, once, so that the root holds the
  launchpad's reads, kept for its run, whatever page stands
  (`pages/launchpad.md`, 2, *Read once, then kept by watches*); and
  `Event::Projects { open }` as the list of projects comes and goes
  (`pages/projects.md`, 1); and `Event::StatusTab { shown }` as the
  launchpad's Status tab comes and goes on the screen, `true` in the
  report after which it first stands, `false` in the one after which
  it no longer does, another tab, another page or the launchpad left
  among them (`pages/status.md`, 1, *Read on demand*). No other
  shell gives any of them.
- **The TUI's events** and what the host does with each, by screen (`pages/README.md`; `pages/launchpad.md`):

  | Event | Does |
  |---|---|
  | `Typed { value }` | while the sign-in screen is drawn, the link's field, as before; else the box, whenever it is drawn (`pages/README.md`, 1, *Typed before the sign-in lands*): on the launchpad with a project `Act::ChatWords { words }`, keeping the row picked in its list while the words begin with "/" and clearing it otherwise; with no project, the welcome and "Connecting" among them, the TUI's command composer; on a chat or a talk `Act::MessageWords { words }`. Typed while the theme's list stands, it lowers the list too |
  | `SignIn` | signing in's Enter, as before; at a name, the sign-in screen's "Ask again" button pressed (`pages/sign-in.md`, 3), which asks the one click again where there is an opener |
  | `TypeCode` | at a name, the sign-in screen's "Type a code instead" pressed while a one-click ask waits (`pages/sign-in.md`, 3): the duty `unlisten`, and a typed code's ask, `Event::AskApproval { port: None }`, for which no tab opens |
  | `Send` | the box's Enter (`pages/README.md`, 1, *The box*): before the sign-in lands, words that begin a command offered then (`/theme`, `/help`, `/log` in front only, or `/quit`) press it as once signed in, with `/exit` sent whole as `/quit`. Any other words give only the notice "Still signing in" and stay in the box (`pages/README.md`, 1, *Typed before the sign-in lands*); words that begin a command the TUI offers press it, as `Command` or `Own`, `/exit` whole as `/quit`, or on a talk as `Leave`; on the launchpad, in a place not yet started over it too, `/new` whole, with or without white space after it, as `Command { command: New }` (`pages/README.md`, 2, *`/new` on the launchpad*); `/ask`'s name on the launchpad, followed by white space alone, as `/ask` pressed, `Own { command: Ask }`; in a place not yet started, words that begin no command as `/ask WORDS` on the launchpad, and empty words or white space alone nothing (`pages/README.md`, 2, *Not yet started*); words that begin with "/", hold no white space and begin none, `terminal::Act::Dismiss` and the TUI's notice of an unknown command (`pages/README.md`, 1, *The notice*); the chat's question standing, `needs::Act::OpenReply`, `Act::CardWords` and `needs::Act::SendReply` for its object, then `Act::MessageWords` with no words; with no project, nothing; else `Act::StartChat` on the launchpad, `Act::Send` on a chat or a talk |
  | `Command { command }` | `Exit`, the TUI's `/quit`, closes (4); `New` goes to the launchpad from a chat or a talk, and on the launchpad clears its box, ends a place not yet started or a walk standing, clears the row picked, opens Chats with the focus in the box and gives the notice "Type here to start a new chat." (`pages/README.md`, 2, *`/new` on the launchpad*); any other `Act::Terminal(terminal::Act::Run { command })`, `Pause` from Esc on a chat too (`pages/README.md`, 1, *← at its start* and *Esc*) |
  | `Act { act }` | a list's choice, the root's act as the view bound it: `choice::Act::Model` or `Effort`, `Act::Go`, `Act::Confirm` or `Cancel`, `needs::Act::Choose`; `Act::Confirm` taken on a chat's `/close` keeps the chat as closed by the person, and the root's answer done to that close goes to the launchpad, `Went(Home { project })`, with the chat closed's notice (`pages/chat.md`, 1, *Closing*); Enter or Right on a chat's row of the launchpad's list, `Act::Go` to its `Chat { task }`, or on a role's, to its `Talk { project, task }`; Enter or Right on Status's "Show more", `Act::MoreEndedWork { project }` (`pages/keys.md`, 3); and Enter on the list of projects, `Act::Go` to that project's `Home { project }`, the box cleared (`pages/projects.md`, 1) |
  | `Aside { object }` | "Tell it something else", or Esc or words typed on the chat's question: the TUI sets that question aside (`pages/README.md`); "Not now", Esc or words typed on a talk's proposal: the TUI sets that card aside (`pages/talk.md`) |
  | `Accept { object, revision }` | "Accept it" on a talk's proposal: the root's `Act::Decide { object, revision, act: Accept }`, then `Act::Confirm` (`pages/talk.md`, 1, *A proposal in place*) |
  | `Leave` | Left at a talk's box's start, or Ctrl-b on its empty box, with no list the person opened, or `/exit` sent whole on a talk: the notice of a talk left while the person's talk is open, then `Went(Home { project })`, the talk's project (`pages/talk.md`, 1, *Leaving*) |
  | `Dismiss` | Esc on a command's list: `Act::Terminal(terminal::Act::Dismiss)`, clearing the launchpad's row picked too |
  | `Picked { row }` | on the launchpad, a key from the box into its list and the list's moves, `Some(ROW)` the row they reach, the list holding the focus; Esc there, Up at its first row, Down past its last row, `/` or `n` there, or a row no longer drawn, `None`, the focus back in the box, but words typed beginning with "/" keep the row as the object in focus (`pages/keys.md`, 1 and 2) |
  | `WalkFrom { object }` | Enter or Right on a need's row of the launchpad's list: the walk, that need first (`pages/launchpad.md`, 6) |
  | `Tab { tab }` | on the launchpad, Tab or Shift-Tab, from its list or from its box while no list stands under it, `1` to `4` from its list, `/new` there, or Left from a chat wanting its row: the tab opened (`temper_client_tui::Tab`: `Chats`, `Needs`, `Team`, `Status`), and from the list the focus on its first row, or in the box where it has none (`pages/keys.md`, 2) |
  | `ClosedChats { shown }` | `c` on Chats while the list holds the focus: the closed chats shown or hidden, the pick kept but on a closed chat hidden (`pages/launchpad.md`, 4, *The closed chats*) |
  | `Own { command }` | one of the TUI's own commands pressed or sent alone (`pages/README.md`, *The TUI's own commands*), or on a chat's row of the launchpad's list `Rename` by `r` and `Close` by `d`, Delete or Backspace (`pages/keys.md`, 3), `Own::Ask` going to its place not yet started, the launchpad's words kept for it (`pages/README.md`, 1, *Its words kept*), the row picked cleared and a walk ended (`pages/README.md`, 2, *Not yet started*), `Web` the object in focus opened, `SignIn`, in front, the box's live printed link opened (`box-web.md`, 1), `Talk` its list opened, a choice there `Act::Go` to the role's `Talk`, `Project` "/project " left in the box, so the list of projects stands, `Theme` the theme's list opened (`pages/README.md`, *`/theme`*) |
  | `Back` | Left at a place not yet started's box's start with no list standing: the place ends, starting nothing, and a root its refused start left at `NewChat` goes to `Home { project }` (`pages/README.md`, 2, *Not yet started*); Left at a chat's box's start, or Ctrl-b on its empty box (`pages/keys.md`, 1, *Ctrl-b on a chat's empty box*), an ended chat's among it: to the launchpad as `New` does, wanting the chat's row (`pages/launchpad.md`, 7, *Back from a chat*) |
  | `Theme { choice }` | on the theme's list, `Some(choice)` taken: the host draws in it, keeps it (`theme.md`, *The theme chosen*) and gives its notice; `None`, Esc there: the list lowered |
  | `Open { address }` | a page opened through the opener, the whole address the view made: Enter or Right on a live or retained ended piece's row, and `o` on a row with an opener, the row staying picked (`pages/keys.md`, 3, *Its page on the web*); a sign-off's "Review on FORGE ↗", "Open it on the web" (`pages/launchpad.md`, 4 and 6) |
  | `Keys { shown }` | on the launchpad, `?` from its list or its empty box, `true`: the keys screen stands in the body's place; `?` or Esc while it stands, or the launchpad left, `false` (`pages/keys.md`, 6) |
  | `Walk { object, step }` | a choice on the walk's prompt for the need `object` (`pages/launchpad.md`, 6): `Choose { words }`, `needs::Act::Choose`; `Open { address }`, the page opened as by `Open`; `Next`; each then marks the need shown |
  | `EndWalk` | Esc on the walk's prompt: the walk ends |
  | `Calls` | Ctrl-t on a chat or a talk: every call shown, or hidden again, the TUI's state for its run (`Tui::calls_shown`, `pages/every-call.md`, 1) |

  `Send` on the launchpad also takes
  `/ask WORDS`, `/talk WORDS` and `/project WORDS` before the root's commands
  (`pages/README.md`, 2, *The TUI's own commands*), and no other
  command's name with words after it (`pages/README.md`, 2, *Words
  after a command that takes none*), and, with the walk's question set aside, answers it in
  the box's words as a chat's question's are, then marks it shown. On
  a talk it sends the box's other words as the talk's
  (`pages/talk.md`).
  `Duties.open`, which opens the approval's tab, carries a page's
  address the same way, and in front `/sign-in`'s printed link, the one
  secret it ever carries (`box-web.md`, 1).
  Every address the TUI opens is its origin's,
  `Origin::print` and then the page's path: the approval's tab
  (`../sign-in.md`, 1.1), `/web` and the walk's "Open it on the web" (a
  sign-off's "Review on FORGE ↗" keeps the forge's own address), so
  that at a name a page opens on the deployment the TUI reads, `https://dev.fabrig.ai/chats/T2` (`../../draft/tui-remote.md`, 3).

  A key that makes `Act`, `Command`, `Aside`, `Accept`, `Dismiss`, `Leave`, `Picked`,
  `WalkFrom`, `Own`, `Back`, `Open`, `Walk`, `EndWalk`, `Theme` or `Calls` marks the frame it acts on
  in a recording, and typing marks none
  (`journeys.md`, 3.3). Words typed on the launchpad but those beginning
  with "/" clear the row picked; leaving it keeps the row for the
  return, and `/new` clears it (`pages/launchpad.md`, 7, *Coming back*).
- **The notice's time:** the TUI's notice (`pages/README.md`, 1, *The notice*) stands
  `limits::NOTICE`, 6 seconds, from the report that gave it, a newer
  one replacing it and its time. The host keeps its end, which
  `Host::deadline` counts among the times it gives, the soonest first;
  a `Due` at or past the end lowers the notice. So a recording keeps it as any turn's deadline
  (`journeys.md`, 3.2), and a replay lowers it at the same turn.
- **The seam's shape:** `Start` carries the start's facts, the
  terminal's background, whether the TUI is on a box and whether it is
  in front of one among them (`box.md`; the user's requests of 2026-11-08);
  `Start.address` is the origin and `Report` gains `Handshake`
  (`../../draft/tui-remote.md`, 3 and 4); `Report` gains `Listening`
  and `Returned`, and `Duties` gains `listen`, `unlisten` and `answer`,
  the loopback return's (`../../draft/tui-remote.md`, 5.1;
  `pages/sign-in.md`, 4);
  `Report` gains `Front` (`box.md`) and, in front, `Lent`, and `Duties`
  gains `lend` and `unlend`, its one lent terminal's (`box.md`, *Lending
  its terminal*); the root is given `Event::Lends` once in front;
  `Start` gains `project` and `Duties` gains `visited`, the project
  kept (*The project visited*). Following a
  `Show`, the look, `/theme`'s list and the theme taken, `/new`, `/quit`
  and the notice's time are
  the host's own steps on the root and the TUI's state, and closing is
  the duty `close` it has; the `theme` record crosses to the run as a
  `Save` among `asked` (`theme.md`, *The theme chosen*), the root is given
  `Event::Launchpad` once and `Event::Projects` as the list of projects
  comes and goes (*The launchpad's reads*), and nothing else new
  crosses.
- **Shaped for the recording now:** a recording is the start's facts,
  then turn by turn the clocks, each report with its duties, each key
  with its event, and a mark for each frame the person saw; a replay
  gives the same reports to a fresh host and finds the same duties and
  frames. The browser to open is a duty now, so that the browser's
  approval (`../../draft/tui.md`, 4.2) and the recording add no field to
  the seam.

## 2. Open questions

None.
