# The full-screen shell's terminal

The full-screen shell's terminal takes keys from its input and draws
frames from [the renderer](screen.md) on its output.

## 1. The terminal

`skein_ui_screen_terminal::Terminal`: ordinary Rust on skein's io, its
input adopted as a read pipe and its output as a write pipe (../runtime/io/sockets.md
), its operations under a tag of its own so its host routes their
completions to it, as the text shell's terminal (text.md, section 3).

- **Its settings,** `Settings`, given whole: the least time between two
  frames drawn; the colours' depth; the most cells of a frame; the most
  bytes of a paste; and the wait for the terminal's background
  (`background`), or none to ask nothing.
- **Its operations,** `Terminal::operations`, the most in flight at
  once, which the host's ring holds beside its own; none for settings it
  refuses.
- **Entering,** at adoption, before anything else: `ENTER`, the
  alternate screen (`ESC [ ? 1049 h`), the cursor hidden (`ESC [ ? 25
  l`), pastes bracketed (`ESC [ ? 2004 h`), no wrap at the last column
  (`ESC [ ? 7 l`), and the screen cleared. Then, where the settings give
  a wait, the background asked, `ASK_BACKGROUND`, OSC 11's query
  (`ESC ] 11 ; ? ESC \`), and the decoder set to read answers (`keys.md`, 1).
- **The terminal's background,** `Terminal::background`, a `Background`:
  `Waiting` from adoption until the decoder reads the background's
  answer, `Answered(Rgb)`, or an unreadable one, `Unanswered`; or until
  the wait has passed since the first iteration after adoption, or the
  input ended, both `Unanswered`. With no wait it is `Unanswered` from
  the start, and nothing is asked. While it waits, `next_deadline` holds
  the wait's end. Keys read before the answer wait in `keys` as any do.
  What the colour means, dark or light, is the application's.
- **Keys** are decoded as they are read and wait for the host
  (`Terminal::keys`); the terminal asks to read only once the host has
  taken every key it gave, a read's worth at once.
- **Frames:** the host gives each frame it lays (`Terminal::draw`). At
  most one is drawn per interval, the newest, as the bytes `draw` makes
  from the last drawn; one write at a time, each at most the output's
  room, so a frame larger than it goes in pieces before the next.
- **The window resized:** the host gives io's `Resized` to the terminal
  (`Terminal::resized`), which asks its input's window size (../runtime/io/README.md,
  section 4) and gives the size to the host (`Terminal::size`); the next
  frame is drawn whole.
- **Closing** (`Terminal::close`): the key reader's Ctrl+C, the input's
  end, a termination signal the host hears, or the application's own
  close. The terminal starts no new frame, finishes the write it began,
  then writes `LEAVE`: pastes no longer bracketed (`ESC [ ? 2004 l`),
  the paints reset (`ESC [ 0 m`), wrap at the last column (`ESC [ ? 7
  h`), the cursor shown (`ESC [ ? 25 h`) and the alternate screen left
  (`ESC [ ? 1049 l`); then it is closed (`Terminal::closed`) and writes
  nothing more.
- **Lent to a child** (`Terminal::lend`, `Terminal::lent`,
  `Terminal::resume`): an application hands the person's terminal to a
  program of its own for a while, as a shell runs a job or git an
  editor, and takes it back once the program ends.
  - *`lend`* starts no new frame, finishes the write it began, and
    takes back its read in flight, so that no read of the input is
    outstanding: a read that completes meanwhile is decoded, its keys
    the host's as any. It then writes `LEAVE`. Lending while closing,
    closed or lent does nothing.
  - *`lent`* is true once all of that is done: from then the terminal
    neither reads nor writes, and keeps only the newest frame the host
    gives. The input's and the output's descriptors are as the terminal
    found them at adoption, blocking where it made them non-blocking, so
    that a child given them (../runtime/io/processes.md, section 1,
    `Inherit`) reads and writes them as any program does. The host
    starts its child only once `lent` is true, after setting the kept
    modes back (`Kept::set_kept`, ../runtime/shell-startup.md, 1.3).
  - *`resume`,* once the child has ended and the host has taken the
    foreground back and set its modes raw again (`Kept::set_raw`),
    makes the descriptors as adoption made them, writes `ENTER` again,
    without asking the background again, asks the input's window size
    as at a resize, since the window's signal went to the child's group
    meanwhile, draws the next frame whole and reads again. Resuming a
    terminal not lent does nothing.
  - *Closing while lent* writes nothing more, `LEAVE` being written, and
    closes at once.
- **Its startup** is the host's binary's, with skein-shell's parts
  (../runtime/shell-startup.md, 1.3): the input set raw with the interrupt keys passed
  through as bytes (`Keys::Pass`), so that Ctrl+C is a key and Ctrl+Z
  and Ctrl+\\ stop nothing; the window's signal watched with the
  termination signals (`Watch::TerminationAndWindow`); and the full-screen
  shell run only when the input and the output are both terminals.
- **Every way out leaves the terminal as it was found.** Each closing
  above writes `LEAVE`, and once `drive` returns the binary's `main`
  sets the kept modes back (`Kept::restore`). A panic aborts (fail-stop),
  so it has a way of its own: once the input is raw, `main` gives
  skein-fail-stop the restoration skein-shell makes from the kept modes
  (`Kept::on_abort(output, LEAVE)`), which the hook runs before its
  report: `LEAVE` written to the output, then the modes set back, so the
  report reaches the person's own screen. `main` takes it back
  (`skein_fail_stop::before_report(None)`) before `Kept::restore`. Only a
  process killed outright leaves the terminal as it was set, as any
  program that sets it does.
