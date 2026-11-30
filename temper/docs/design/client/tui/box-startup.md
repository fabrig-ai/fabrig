# The box front's startup screens

The box front's stages and startup screens are split from [the TUI in front of a box](box.md).

## 1. The box’s stages

**The box's stages**, illustrative (a first run's start downloading,
the look request `tui-box-download` of 2026-11-27, its 02 at 80 columns
as the body's room draws it; then a stop):

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  temper box · a whole deployment on this machine

 Welcome. Set temper up in your browser: its link comes once the box starts.

 Downloading temper-box  ━━━━━━━━━━━━───────  15.4 of 24.1 MB · about 10 s left

 It signs you in as this temper's owner, once, within 2 hours.

 In the browser  1 Welcome · 2 Forge · 3 Model · 4 Ready
...
────────────────────────────────────────────────────────────────────────────────
❯ / for commands
────────────────────────────────────────────────────────────────────────────────
 ● Connecting
```

```
 Stopping the box…
   Ctrl+C again ends its steps at once.
   10:52:01 Stopping
   10:52:02 serve exited 0
```

- **The stages,** `temper_client_tui::BoxStage`, the host's to tell, in
  this order, `Failed` and `Ended` ending it wherever they come:
  `Finding`, the fetch spawned; `Fetching { done, total }`, each
  `fetched` line; `Starting`, the box spawned; `Running`, its link read;
  `Stopping`, the person's stop asked; `Ended { end }`, the box's exit,
  `BoxEnd::Exited { code }` or `BoxEnd::Killed { signal }`; and `Failed
  { why }`, its start failed, `why` its first line, cut at 512 bytes,
  `limits::LOG_LINE`.
- **The box's row,** one row in the body where the link will come,
  saying what the box's start is doing, by the browser's first paint's
  rules (`../web/look.md`, 1, *The first paint*; the look request
  `tui-box-download`), in its parts:
  - *Starting:* "Starting the box…" (`tui-hint`), from the first frame:
    through `Finding`, through a download's first second, through
    `Starting`, and once a download with a size has every byte in (DONE
    at least TOTAL). So a download that ends within its first second, as
    the browser draws the paper alone for 250 ms, is never drawn, and a
    box found beside `temper` or in its cache never flashes one.
  - *Downloading,* `Fetching` from one second after its first report:
    "Downloading temper-box, once for this build" (`tui-hint`), two
    spaces, the bar, two spaces, then "DONE of TOTAL MB" (`tui-hint`)
    and, once an estimate stands, " · about N s left" or " · about N
    min left" (`tui-hint`); DONE and TOTAL in millions of bytes with one
    decimal, its tenths cut, not rounded.
  - *The bar,* the browser's `temper-flow-meter`, ink over the hairline:
    32 cells, of which DONE × 32 / TOTAL, rounded to the nearest and a
    half up, are "━" in the ink, with no token, and the rest "─"
    (`tui-faint`).
  - *The estimate,* the browser's loader's (skein's `ui/web/bundle.md`,
    3, *The line*), its rounding too: once 3 s have passed since the
    first report with a byte, S = (TOTAL − DONE) / DONE × the time since
    that report; under 5 s, no estimate; under a minute, N is S to the
    nearest 5 s, "about N s left"; else S to the nearest minute, "about N
    min left".
  - *Waiting:* no byte for 15 s, counted from the latest report whose
    DONE grew or else the download's first: "waiting for SITE…"
    (`tui-hint`) in the place of the figure and the estimate, the bar
    standing. SITE is the fetch's site as its URLs name it, `fabrig.ai`
    (`../box-binary.md`, 3, *The site*), told to the TUI in front
    (`box.md`, 1, *The seam*).
  - *No size:* no bar and no estimate: the words, two spaces, then "DONE
    MB" or the waiting words.
  - *Narrow:* where the row is wider than its room, ", once for this
    build" goes first; then the bar narrows a cell at a time, to 16;
    then the estimate goes, the bar staying at 16; then the row is cut at
    its room's end, never wrapped. The welcome's room is its body's, the
    window's columns less the column it keeps clear on each side (78 at
    80 columns); the starting screen's, its step's (*The starting
    screen*). A window whose width is not known takes the widest form.
  - *Timed by the view:* each stage report carries the turn's wall clock
    it was told in (`box.md`, 11, *The stage's surface*), and the row is
    read against the turn's wall clock; the TUI wakes for each change no
    report brings, a second after the download's first report, 3 s after
    its first byte, 15 s after its last, once a second while an estimate
    stands, and, while S is under 5 s, when S would reach 5 s with no
    byte more.
  - *Failed:* "temper-box could not start: WHY" (`tui-refused`), WHY read
    as UTF-8 with a replacement for each invalid byte, and under it
    "Ctrl+C closes; temper then says what to do." (`tui-hint`), in the
    row's place. Running, stopping or ended, the stage has no row.
- **On the welcome,** so that its body keeps its size while the box
  starts (the user's request `tui-13` of 2026-11-15): before the box's
  first `link` line, the lead says "Welcome. Set temper up in your
  browser: its link comes once the box starts." and the link's place,
  at the link's column, holds the box's row, with the link's blank rows
  and "It signs you in…" under it as with the link; once the link is
  printed, the lead says "…: open this link on this machine." (section
  3). Each lead is one row at 80 columns, so the body doesn't move. A
  failed start's two lines stand in the link's place under the lead
  before the link, "It signs you in…" left out: the failure is the
  body's, for good. Stopping or ended before the link, the link's place
  is a blank row. On the quiet line nothing of the stage stands.
- **The box's start on the quiet line,** on the welcome alone, until
  the TUI is signed in by the handed link, first at the quiet line's
  right (`pages/README.md`, 1, *The quiet line*), in `tui-hint`: the
  box's last `log` line, once the box is spawned (`Starting`, then
  `Running`) and has one, its time and the space after it left out
  ("23:32:06Z Starting serve" stands as "Starting serve"), a line with
  no such time standing whole; so the person sees the box start its
  steps where the notice stands, and the body does not move. Read as
  UTF-8 with a replacement for each invalid byte, and cut by skein
  where the row lacks the room (`pages/README.md`, 1, *A narrow
  terminal*). Before the box is spawned, and once its start failed,
  stops or ends, nothing stands there: the download is the body's
  (*The box's row*). A notice stands in its place for its time. Once
  signed in, the log is `/log`'s alone; the starting screen draws the
  stage in its own steps and never here (*The starting screen*,
  below).
- **Stopping:** from "Stop the box" taken, or a quit with nothing to
  ask (*Quitting*), until the box has ended: a note of its own, after the
  others, standing for good: the head "Stopping the box…" (`tui-head`),
  then, two columns in, "Ctrl+C again ends its steps at once."
  (`tui-hint`) and the box's last lines as `/log` draws them, its end
  following them. The box's state on the quiet line says "stopping"
  (`tui-signal`). The box's words stay, taking nothing but commands.

## 2. The starting screen

**The starting screen**, illustrative (the user's request `tui-11` of
2026-11-15, a box set up before, its Forgejo starting):

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  temper box · a whole deployment on this machine

 Starting temper
   ✓ The box started · its log in /srv/temper/box/logs/box.log
   ▸ temper starting…
   · Signing in
   · Your projects

 This screen follows the box as it starts. /log shows its log.
...
────────────────────────────────────────────────────────────────────────────────
❯ / for commands
────────────────────────────────────────────────────────────────────────────────
 ● Connecting                                                  Forgejo starting…
```

The welcome with its sign-in link is for a first run alone: on a box
set up before, the TUI says what it waits for, rather than drawing the
welcome for the seconds it takes to sign in and read `me`.

- **When:** in front, on a box set up before (`Start.set_up`), from the
  first frame until the TUI has signed in and read `me` for the first
  time in its run, while the sign-in screen is not drawn; then at once,
  by `me`, the launchpad of its project, where the host goes at any
  `me` naming one (`host.md`, 1, *Its pages*), or, with none, the
  welcome at its step. It never stands again in that run: a link lost
  or an engine restarting later shows the launchpad's or the welcome's
  "Connecting", as before. On a first run it is never drawn.
- **Its header** is the TUI's, in front (`pages/README.md`, 3).
- **Its section** (`tui-sections`): "Starting temper" (`tui-head`) and,
  two columns in, four steps, each marked as the welcome's steps are,
  "✓" done (`tui-step-done`), "▸" under way (`tui-step-now`), "·" ahead
  (`tui-step-ahead`), the first not done under way:

  | Step | Ahead | Under way | Done |
  |---|---|---|---|
  | the box | | the box's row (*The box's stages*), its words bold | "The box started", then " · its log in PATH" (`tui-hint`) |
  | temper | "temper starting" | "temper starting…" | "temper started" |
  | the sign-in | "Signing in" | "Signing in…" | "Signed in" |
  | the projects | "Your projects" | "Your projects…" | |

  The box is under way until its link is read (the stage `Running`);
  temper from then until the engine answers the handed link's sign-in
  otherwise than not ready or busy, since the box starts serve after it
  hands the link and the sign-in waits for it (*Signed in by the handed
  link*); the sign-in from then until the link is live with a party;
  and the projects from then until `me` is read, when the screen goes.
  The marks follow those facts as they stand. PATH is `Start.box_log`,
  read as UTF-8 with a replacement for each invalid byte, drawn whole
  and wrapped at the window's columns.
- **The box's step under way** is the box's row after its "▸" (the look
  request `tui-box-download`, 04): its words, "Starting the box…", or
  "Downloading temper-box" with or without ", once for this build",
  bold as the step under way's are, its bar, figure, estimate and
  waiting words as on the welcome. Its room is the step's, the window's
  columns less the body's column clear on each side, the steps' two
  columns in and the mark with its space (74 at 80 columns), and the
  row is cut there, never wrapped.
- **Under them,** "This screen follows the box as it starts. /log
  shows its log." (`tui-hint`).
- **A failed start:** in the box's step's place, with no mark, "temper-box
  could not start: WHY" (`tui-refused`) and under it "Ctrl+C closes;
  temper then says what to do." (`tui-hint`), as on the welcome (*The
  box's stages*); the other steps ahead, and the line under them left
  out. A box that gives up or ends while it stands gets its note, as on
  any screen (*A give up and an end*).
- **Its foot** is the welcome's: the box takes commands alone, its
  placeholder "/ for commands". The sign-in has not landed while it
  stands, so "/" lists `/theme`, `/help`, `/log` and `/quit`, each
  acting as once signed in, and any other words typed are kept for the
  launchpad (`pages/README.md`, 1, *Typed before the sign-in lands*);
  the quiet line's left "● Connecting", its right the box's state, a
  group starting among it (*The box's state*), and a notice; the box's
  start is never on it, its steps holding the stage. `/log` and the quit
  are as on the welcome.
- **Ended otherwise:** out of date, it gives way to the welcome, whose
  first section says so (*The welcome*, *Its header*); a sign-in fallen
  back, to the sign-in screen, as the welcome does (*Signed in by the
  handed link*).

## 3. The welcome

**The welcome**, illustrative (the request's 01, before the person
signed in, drawn as the user's request `tui-16` of 2026-11-15 gives its
first rows at 150 by 39, dark; and 02, after):

```

  ▄█▀▀   temper 0.0.0 (b948f40d6df1)
 ▄█▄█▄█  temper box · a whole deployment on this machine

 Welcome. Set temper up in your browser: open this link on this machine.

 http://127.0.0.1:8367/sign-in?secret=…

 It signs you in as this temper's owner, once, within 2 hours.

 In the browser  1 Welcome · 2 Forge · 3 Model · 4 Ready
```

```
 Setting temper up in your browser
   ✓ Signed in as the owner
   ✓ 1 Welcome
   ▸ 2 Forge · connecting GitHub…
   · 3 Model
   · 4 Ready

 The steps are the browser's; this screen follows them.
```

- **When:** in front, while the sign-in screen and the starting screen
  are not drawn and `me`, read or not, names no project: in the
  no-project launchpad's place (`pages/launchpad.md`, 7), "Connecting"
  included; on a first run, from the first frame, since the person needs
  its link (*The starting screen*, below). Once `me` names a project the
  host goes to its launchpad (`host.md`, 1, *Its pages*), and once it
  names none again, the welcome stands again.
- **Its header** is the TUI's (`pages/README.md`, 3), in front: "temper
  box · a whole deployment on this machine" under the mark's first line.
  Out of date, the view's line is the welcome's first section, before
  its others, as on the launchpad.
- **Before the person signed in** by the printed link
  (`welcome::signed_in`, below), its sections (`tui-sections`,
  `tui-spaced`):
  - "Welcome. Set temper up in your browser: open this link on this
    machine."; under it, one blank row, then the printed link, the URL
    of the box's latest `link` line, drawn whole and wrapped at the
    window's columns, then one blank row (the user's request `tui-14`);
    and "It signs you in as this temper's owner, once, within 2 hours."
    (`tui-hint`), the box's own words for it
    (`../../protocol/setup/box-supervision.md`, 1). Before the box's first `link`
    line, the lead says "Welcome. Set temper up in your browser: its
    link comes once the box starts." and the link's place holds the
    box's row, or a failed start's lines (*The box's stages*, above).
    Each of them, the link, the box's row, its failed lines and the
    line under them, stands on its own at the column "Welcome." starts
    at, never indented under it, and the link wraps to that column too
    (the user's request `tui-16`, 2026-11-15); the box's row is cut, as
    it says, never wrapped. The welcome
    opens nothing by itself: the person opens the link, in a browser on
    this machine, or has `/web` give it to the opener (*`/web`, temper
    in the browser*).
  - "In the browser" (`tui-head`), two spaces, then on the same line the
    welcome's four steps, numbered, none started, joined by " · ", "1
    Welcome · 2 Forge · 3 Model · 4 Ready" (`tui-hint`), their labels
    the view's (`../pages/welcome.md`, 1, *Its steps*): one line, which
    fits 80 columns (`tui-16`). A window too narrow for it wraps it as
    any paragraph.
- **After,** "Setting temper up in your browser" (`tui-head`) and, two
  columns in, a list: "Signed in as the owner", ticked; then the four
  steps, numbered, each marked as `welcome::step_marks` marks it at the
  step `welcome::decision` reaches (`../pages/welcome.md`, 1, *The store's state*): Welcome
  while the store is empty, the step left undone while it is unfinished,
  Ready once whole. A step ticked is "✓" (`tui-step-done`), the current
  one "▸" (`tui-step-now`), any other "·" (`tui-step-ahead`); before the
  decision's facts are in, every step is "·". Then "The steps are the
  browser's; this screen follows them." (`tui-hint`).
  - *Read-only:* the TUI follows the steps and takes none. Setup runs in
    the browser alone: the forge is chosen and set up there, a Forgejo
    fetched, GitHub connected or the playground. The step under way is
    the decision's, the first not done, never the step the browser's tab
    shows, which lives in its address, so a person who goes back to an
    earlier step there is not followed.
  - *The forge under way:* on Forge, after its label, " · " and what the
    `forges` watch says of the first real forge in number order, the
    playground's left out (`../forge/records.md`, `../forge/family.md`, 7), in `tui-hint`: while it is under
    way (`connect::underway`), "fetching Forgejo…" while it fetches,
    "setting up Forgejo…" while it prepares or runs, "connecting
    Forgejo…" or "connecting GitHub…" while it connects or while
    GitHub's installation waits to be accepted, and "making its first
    repository…" while that is made; its set up or its first repository
    failed, "stopped: the browser says why"; else nothing.
- **`welcome::signed_in`** (`temper-client-domain`): the person signed in
  by the printed link: the forges document says so (`linked`, `../forge/records.md`;
  `Side::linked`), or the welcome's decision is past its first step,
  unfinished or whole, or `me` names a project. The two last hold after
  the engine restarts, when `linked` reads false again: a store set up
  so far says someone signed in.
- **Its foot** is the no-project launchpad's: the box takes commands
  alone, its placeholder "/ for commands", then the quiet line; before
  the sign-in lands, while the box downloads among it, the commands
  are those `pages/README.md`, 1, *Typed before the sign-in lands*
  offers. Its notes
  follow its sections, as the launchpad's do.
- **Model's detail:** once a model is usable, "3 Model" ticked reads,
  after its label, " · " and ACCOUNT (`tui-hint`), the first usable
  account as the browser's Ready names it (`../pages/welcome.md`, 1,
  *Ready*: "Claude subscription", "ChatGPT plan", "OpenAI API key"),
  and for a program's source ", through Claude Code" after it: "✓ 3
  Model · Claude subscription, through Claude Code"
  (`../../draft/archive/claude-sign-in.md`, 3, t3).

## 4. Open questions

None.
