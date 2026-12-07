# Home while its brief is written

This document holds what a project's Home draws before the person's
brief is ready: a line when the cooldown defers it, then pale shapes
where the brief's points and Progress's rows will go and a byline saying
how long the status agent has been writing.

## 1. A brief being written

- **Being written:** a brief is being written while the `status`
  document's `writing` holds (`../forge/records-status.md`, 1), and from a
  Refresh's press until its new brief comes (`home.md`, 1.1,
  *Refresh*), as the page takes the Refresh before the engine says so.
  The writing parts are drawn only then, each where `home.md`, 1.1 says,
  and never while the project's status agent is off
  (`home-status-agent.md`, 1).
- **Deferred:** in Brief, with no brief shown, no writing or account
  line taking its place, and the `status` document's `brief_deferred`
  true, the byline says "Your next brief is delayed by the one-hour
  cooldown." In the browser it uses the usual byline's place and colour;
  in the terminal it is one line. Neither shows a spinner or pale points
  yet. A look after the hour can start the run, replacing this line with
  the writing state below. Delivery replaces that state with the brief
  and its written byline.
- **A pale bar,** `temper-home-pale`: a shape holding no text, on
  `--gf-line`, with 5 px corners, pulsing: its opacity goes to 0.4 and
  back over 1.6 s, ease-in-out, endlessly, every bar on the page
  together. It stands where text will go, at that text's place and
  about its length, so that the page doesn't move when the text comes.
  It is drawn in the browser alone and says nothing to assistive
  technology: the byline says what is happening.
- **The pale points,** with no brief shown (`home.md`, 1.1, *The
  brief*): the points' room, `temper-home-points`, holds four list
  items, each with no marker and a point's 24 px line, and in
  each a pale bar 10 px tall, 86%, 72%, 80% and 58% of the line wide, in
  that order. The terminal draws none, as it draws no empty point.
- **The writing byline,** with no brief shown, in the byline's place,
  `temper-home-byline`, 12 px, in its writing form, `temper-home-writing`,
  in `--gf-muted` rather than the faint colour:
  - *the spinner,* `temper-home-spinner`, 9 px, a 1.5 px ring in
    `--gf-line-2` with its top in `--gf-muted`, turning once each 0.9 s,
    evenly, 7 px before the words; no text, the browser's alone;
  - *the words,* "The status agent is writing your brief";
  - *its time,* `temper-home-writing-time`, in `--gf-faint`, with
    tabular figures: " · " and the time since the run began, `now` less
    the document's `writing_since`, rounded down: "N s" under a minute,
    "0 s" to "59 s", "0 s" too where `writing_since` is ahead of the
    page's wall; then "N min", "1 min" to "59 min", a run past its hour
    being no longer `writing` (`../../domain/forge/attention.md`, 2,
    *Its document*). It moves as it changes, each second under a minute
    and each minute after; the terminal, which wakes no line each
    second, moves it each minute alone. With `writing_since` none, as
    from a Refresh's press until the delivery that says its run, no
    time: the words alone.

  In the terminal the byline is one line: "The status agent is writing
  your brief · 40 s".
- **Progress, being grouped:** with more than four pieces in flight,
  `status` delivered, and no purpose in the person's latest brief to
  draw (`home.md`, 1.1, *Progress*, *More than four*), while a brief is
  being written, whether or not one is shown:
  - *its head's right side* says "Being grouped", 12 px and faint, as
    "Grouped by the status agent at 18:02" is, and no "Work" link;
  - *its rows' room* holds three pale rows, `temper-home-pale-row`,
    ruled and laid out as a purpose's line is (`home.md`, 1.1,
    *Progress*: its columns and height, and a phone's), holding no
    disclosure: in the name's column, a pale bar 10 px tall, 38%, 52%
    and 30% of that column wide, row by row; in the bar's, a pale bar
    the bar's size; in the count's, at its right, a pale bar 36 x 10 px,
    and nothing there on a phone, which draws no count;
  - *the fourth row's room* stays empty, unruled, as Progress's empty
    rooms are: no "N more in flight · Work".

  In the terminal, the head and "Being grouped", and no rows. Once the
  brief comes, its purposes are drawn, or, where it names none, the
  first three pieces and "N more in flight · Work"; where the run ends
  with no brief, as found unpaid or past its hour, the pieces as before.
  A purpose's grouping, once given, is drawn while the next brief is
  written, so a sitting never goes from grouped rows back to pale ones.
- **Reduced motion:** under `prefers-reduced-motion: reduce`, no pale
  bar pulses and the spinner doesn't turn: the bars stand at full
  opacity, the spinner a still ring with its top.
- **The TUI's launchpad** (`../tui/pages/launchpad.md`) keeps its own
  lines and draws none of this.

## 2. Open questions

- **The wait past an hour** (1, *its time*): a run over an hour counts
  as none (`../../domain/forge/status-agent.md`, 1, *In flight*), so the
  pale shapes go and the page reads as though no brief were coming,
  though the run may still end with one. Default: as the engine says;
  saying a late run would be the engine's change.
