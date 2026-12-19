# The TUI's pages

## Purpose

What bare `temper` draws in a terminal, screen by screen: signing in,
a build refused, the launchpad, a chat, a talk with a standing role and
a change's page, with the foot they share. It serves a person who
works from the terminal as from the browser, on a slow link too. How
the TUI starts, its host, its box and its theme are the TUI's map
([`../README.md`](../README.md)); what each page reads is the client
root's ([`../../README.md`](../../README.md)).

## Ideas

- **A screen is a tree built from two states:** the client root's
  (the link, `me`, the page and its reads) and the TUI's own (`Tui`:
  the origin, the sign-in's progress, the box's words, the focus, the
  picked row, the notice, the theme, the window's size). Building is
  pure; the host applies the keys' events and makes the root's acts.
- **The screens:** signing in while the link is signed out, by a
  pasted link, from the engine's link, or at a name by one click
  through a loopback return; a build refused out of front; once signed
  in, the launchpad at `Home`, a chat at `Chat`, a talk at `Talk`
  (drawn as a chat under its role's head), and a change's page in front
  of them. In front of a box, its starting screen and welcome stand
  first.
- **The launchpad:** the header (mark, build, place), then tabs, Chats,
  Needs you, Team, Status and Config, over a list driven by single
  keys, and the box. The focus has two places, the box and the list;
  `?` shows the keys screen. `/project` reaches another project.
- **Config** holds the person's preferences, a row each: whether
  thinking shows and the theme, kept in the TUI's directory; the
  autonomy dial, the status agent and run confinement, the engine's,
  changed by the root's acts.
- **A conversation** (a chat's or a talk's) reads from its end: each
  run's calls folded to a line (Ctrl-t shows every call whole), a
  run's end said where it ended without words, an OpenAI turn's
  thinking where the person asked for it, a delegate's start and end
  alone. Under it the working row says that the agent works and for
  how long; the waiting row says what the chat waits on, and Ctrl-g or
  `/waiting` lists it all.
- **A chat in its own copy:** started from the launchpad's box, its
  first line says what it is and how it ends, its offers stand under
  the box as a question's choices, the TUI attends it while open, and
  its pane holds the copy's changes and their diff.
- **The pane** beside a conversation, cycled by Ctrl-o (folded, half,
  all) and folded by Esc: an Ask temper chat's document, with the
  sections the last turn wrote marked new, or a copy's changes.
- **The foot:** the box, then the quiet line or a list. The quiet line
  starts with the link's state; a one-line notice stands at its right.
  Words beginning with "/" open the commands' list.
- **Commands:** the root's shared terminal commands, named and worded
  as the browser's terminal says them, plus the TUI's own (`Own`:
  `/talk`, `/ask`, `/project`, `/waiting`, `/send`, `/files`, `/web`,
  `/change`, `/rename`, `/close`, `/sign-in`, `/theme`), with `/quit`
  for the root's exit and `/new` for a blank composer.
- **A paste** of several lines, or a long one, stands in the box as one
  placeholder; the message is sent with the text in its place.
- **Kept chats:** the root keeps the committed window of chats not
  open, filled on leaving and read ahead from the launchpad, so a chat
  opened again draws at once and then catches up.
- **Loading said:** a screen still reading says so in one line with
  the time waited, so a slow link never leaves it empty.

## Invariants

- The link's state is the bottom row's first words on every screen;
  a failed handshake at a name says why in its place.
- The TUI makes no read of its own: every read a page draws is the
  root's, and the browser is unmoved by what only the terminal draws.
- Where the browser says the same thing, the TUI says the view's shared
  words (`temper_client_view::shared`); its other words are its own.
- A command is offered only where pressing it changes what the screen
  shows; words naming no offered command are cleared and noticed,
  never sent.
- Leaving a box never loses its words: each box (launchpad, chat,
  talk, a place not yet started) keeps its own, and keys typed before
  sign-in lands go to the box drawn.
- A notice is one line in the quiet line, never in the conversation.
- Below `HALVES` columns the pane at half shows as all; a narrow quiet
  line leaves out its least needed words first.
- A kept chat holds no watch: nothing in it is live until it is open.
  Reading ahead runs one read at a time, never while another read is
  out, within the terminal's limits (`KeptChats`).

## Edges

- **The client root** (`temper-client-domain`, its pages in
  `temper-client-domain-pages`): pages, reads, acts, the terminal's
  shared commands, kept chats and read ahead.
- **The view's words and parts** (`temper-client-view-words`,
  `temper-client-view-parts`): the shared surface the TUI says.
- **skein's UI** (`skein-ui`, `skein-ui-screen`): the tree, the
  full-screen shell, its side region and key reader.
- **The TUI's host** (`temper-client-shell-tui`): keys, the loopback
  return, preferences kept, journeys; the native shell
  (`temper-client-shell-terminal`) holds the terminal's limits.
- **The journeys** record these screens, written by their own writer
  ([`journey-writer.md`](../../journey-writer.md)).

## Decisions

- The design session is retired: `/draft` and `/goal` are no command;
  a chat in its own copy writes documents instead. Its pane stays for
  Ask temper's document and a copy's changes.
- Ctrl-o cycles the pane, not Ctrl-p, which is Up as in Emacs.
- The launchpad's tabs replace `/brief`, `/needs` and `/chats`.
- A kept chat's read ahead compares a row's state by its chat status's
  kind, not its words, which change with each tool a working chat uses.
- The terminal keeps chats; the browser keeps none for now.
- A copy's diff loads at Ctrl-o and says the time waited, not a bar:
  the client holds nothing of an answer until it is whole.
- A chat opened again draws a changes row for its latest ended run
  alone: the engine keeps the latest turn span only.
- The working row is the body's last lines and follows the
  conversation, as Codex's does, rather than a placement skein's screen
  lacks.
- The waiting list stands above the box, in the waiting row's place,
  with a command's list's look and keys.
- On an immediate quit no attend leave is sent; the engine's lease ends
  attendance.
- The old designs' frames were illustrative; the golden frames are the
  look.

## In the code

- `temper-client-tui`: `Tui` (state), `View` and `build`, `Event`,
  `Own`, `Tab`, `Notice`, `Words` (its own phrases), `look` and
  `theme`, `paste`, `marked`, `HALVES`; `view/` holds each screen and
  the foot. Golden frames in `src/tests/golden/`.
- `temper-client-shell-tui`: the `host` applying events and keeping
  preferences, `loopback` for the one-click return.
- `temper-client-domain-pages`: `pages::kept` and `kept::read_ahead`,
  `pages::terminal`'s commands, the copy's changes.

## Contracts

None here. The keys a person presses are a published surface, but
their published words are `temper help tui`
([`help/tui.md`](../../../../../crates/temper-docs/help/tui.md)), the
keys screen and `/help`'s note, all held by code and tests; no
document here is read word for word.

## Open questions

- Unbuilt work and open questions: [`unbuilt.md`](unbuilt.md).
