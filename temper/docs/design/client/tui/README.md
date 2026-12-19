# The TUI

## Purpose

Bare `temper`, and `temper box` run in a terminal: a person's
full-screen terminal client, where a person works with temper's agents,
one thing in focus, at length, in words, close to Claude Code's look and
feel. It is temper's client root drawn by a view of its own on skein's
full-screen shell, over jig's native shell, at a box on this machine or
at a deployment by name. What each screen shows is
[the TUI's pages](pages/README.md); what the pages read is
[the client's](../README.md).

## Ideas

- **The origin:** `temper [ADDRESS]` names the engine's clients'
  listener: `http://HOST:PORT`, HOST an IP address on loopback, or
  `https://NAME[:PORT]`, a deployment's public origin. Bare `temper`
  takes the engine's link file's address, else the origin last signed
  in to, else the clients' default port on loopback. A sign-in link is
  never an argument: it is pasted on the sign-in screen.
- **At a name:** the binary resolves NAME once at start and reads the
  machine's trust roots; the native shell carries each connection over
  skein's TLS client.
- **One host, one seam:** the host takes reports (the start's facts,
  keys, the transport's events, the window's size, its deadline) and
  answers duties (requests to the native shell, the credential kept or
  erased, the sign-in note, the loopback listener, a lend, closing),
  then lays the frame. The loop, the worlds, the recorder and the
  replay all reach the TUI through it alone.
- **The loop:** one io on skein's loop drives the terminal, the native
  shell, the signals, the loopback listener and, in front of a box, the
  box's lines. A wake, the wall clock run past the monotonic one by more
  than the link's silence bound, takes the stream as gone and opens it
  again, so no page holds what it read before a sleep.
- **A directory per deployment:** the TUI's private state directory
  holds one directory per origin, with its credential, small store and
  sign-in note, so a credential meets only the engine it was made at,
  and going between deployments signs nobody out.
- **The engine's local link:** a running engine keeps a one-time link
  of its own, never the printed one, in a private file, so a TUI on the
  same machine signs in with nothing to paste. The note tells a sign-in
  that expired, renewed by that file, from one that ended, which waits
  for a person's act.
- **Signing in elsewhere:** a pasted link; a browser's approval handed
  back through a loopback listener, one click; or a code typed on the
  page where the browser is on another machine.
- **In front of a box:** `temper box` in a terminal runs the TUI at
  once and `temper-box --front` as its child, found or downloaded
  first. The TUI shows the box's stages on a starting screen or the
  welcome, signs in by the link the box hands it, puts the box's state
  on the quiet line, offers `/log` and `/sign-in` (the printed link
  opened in a browser), and stops the box when the person quits, asking
  first while work runs.
- **Lending the terminal:** in front, a program's sign-in the engine
  asks for, Claude Code's, gets the terminal: the TUI steps aside, the
  child takes the foreground, and at its end the TUI takes it back and
  says how it ended.
- **The terminal's own colours:** the TUI paints only its accents on
  the terminal's own ground and ink, with one band, under the person's
  words, stepped from the terminal's answered background. Dark or light
  comes from `COLORFGBG`, else the terminal's answer at start; `/theme`
  takes Auto, Light or Dark, kept in the small store.
- **Journeys:** walks printed in a world through the shipped host by
  `temper-client-walk`; by hand, a person's recording, switched on by
  `TEMPER_INTERNAL_RECORD`, printed outside the repository by
  `temper-client-journeys print`.

## Invariants

- No secret on a command line, in the environment or in a log; the
  link file never holds the printed link's secret, and a TUI never
  spends the printed link.
- `http://` reaches loopback alone and `https://` a name alone, so a
  bearer never crosses a network in plaintext.
- The host holds no io, file, clock or randomness of its own: the same
  reports, clocks and seed give the same frames.
- No key is taken and no frame drawn before the start's facts.
- The terminal is left as it was found, on every exit and on a panic.
- Closing signs nobody out; what is pending stays in the small store.
- Wall time arms no deadline: it is compared at an iteration, never
  waited on.
- In front, the box never touches the terminal and stops when its life
  pipe ends; while the terminal is lent the TUI reads and draws nothing.
- One build's limits serve every origin, so they always carry TLS.

## Edges

- **The client root** (`temper-client-domain`) and its pages: the
  pages' map.
- **jig's native shell** (`jig-client-shell-native`): transport, token,
  small store; `temper-client-shell-terminal` holds its limits.
- **skein:** the full-screen terminal and screen, `skein-shell`'s loop,
  signals, private files and trust roots, and `skein-tls`.
- **The engine:** its clients' listener, and its link file, written by
  serve (`temper-shell`'s `link_file`); signing in follows the client's
  sign-in contract.
- **The box** ([its map](../../protocol/setup/box/README.md)): its
  front's descriptors, lines and life pipe.
- **Journeys:** `temper-client-walk`, `temper-client-journeys` and their
  one writer ([`journey-writer.md`](../journey-writer.md)); a
  recording's redaction is the web's contract.

## Decisions

- Two surfaces: the web says where things stand, the TUI is where a
  person works with agents; neither replaces the other.
- Agents never touch the person's machine: the TUI edits no checkout.
- Full screen, not inline: the TUI draws its own screens.
- Bare `temper` runs the TUI only with terminals on stdin and stdout.
- The local link at rest is the user's accepted risk: the person's
  processes can read the token anyway. It is the engine's own link, not
  the printed one nor a reusable one, so the browser's link stays the
  browser's.
- Names resolved once at start, until skein has a DNS client.
- The terminal's own colours, not a painted ground, as Claude Code.
- One seam shaped as the browser host's, so worlds, recorder and replay
  meet the shipped host.
- The box's lines to its front are no contract: both ends are one build.
- Journeys are printed from walks in a world, never from recordings.
- The design session is retired, and its mock-ups with it.

## In the code

- `temper-client-tui`: `Origin`, `Note`, `place`, `Scheme`,
  `ThemeChoice` and `theme`, `BoxStage`, `BoxLine`, `work_runs`,
  `limits`.
- `temper-client-shell-tui`: `start` (arguments, the directory, the
  move of an older one), `run::Run` (the loop, `front`, `lending`,
  `loopback`), `host::Host` (`Start`, `Report`, `Duties`), `journey`
  (recorder, replay, the TUI's redaction), `limits`, `opener`.
- `temper-client-shell`: the `temper` binary, which starts it.
- Tests: the TUI's golden frames and host tests,
  `temper-client-shell-tui`'s fuzzy quit cases, and
  `temper/bin/temper-box/tests`' TUI box story.

## Contracts

- [`directory.md`](directory.md): the TUI's directory, its files and
  their forms, and the engine's link at rest.
- The command's published words: `temper help tui` and the command
  reference, in `temper/crates/temper-docs/help/`.

## Open questions

- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
