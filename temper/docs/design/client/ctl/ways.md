# Ways from the terminal

Provisional, 2026-11-28, from `../../draft/ways.md`, section 4, and
`../../draft/ways-temper-dir.md`, section 2
(`../../draft/ways.execution.md`, W4; the ways' models, W6, and the
gallery's copy, W9, 2026-11-29). How `temper ctl` starts work in a
way, lists a project's ways, copies a way of the gallery into a
repository, and
moves running work to its way's newest revision. What a start does is
`../../domain/ways/README.md`; a way's file is
`../../protocol/way-file.md`.

## 1. Starts

- **`--way NAME`** on `goal start` and
  `milestone new` (`areas-goals.md`, 1; `milestones.md`, 2), and on
  `change start` (below). The start is sent as temper's own request, a
  `StartWork` of the clients' wire (4), which the engine resolves at the
  project's repository revision (`../../domain/ways/README.md`, 2 and
  4). `--template` or `--charter` beside `--way` is refused before
  anything is sent: the way's recipes name them.
- **`chat start --project PROJECT (--budget AMOUNT | --as-allowed)
  WORDS`** starts the chat (`../../domain/copies/README.md`, 6): with no
  `--template`, it is sent as a `StartWork` naming the `chat` command and
  no way, whatever ways the project runs, and prints the chat's task,
  `chat: SOURCE` and the line on its saves. With `--template` it runs as
  today, a chat of that template with no copy. `--way` is refused before
  anything is sent, ``temper ctl: chat start takes no --way: a chat's
  exits are the project's ways``.
- **`change start TEXT --project PROJECT [--repository OWNER/NAME]
  (--budget AMOUNT | --as-allowed) [--way NAME] [--after TASK ...]`:** a
  piece of work whose first task is a change its producer writes from
  TEXT, its first line the title, as `goal start`'s. `--repository` is
  needed where the project has more than one writable repository.
- **With neither `--way` nor `--template`,** `temper ctl` reads the
  project's ways first (2), `chat start` too, which then sends its start
  whether the project runs its own or the stock's (above):
  where the project runs its own, it sends the
  start with no way and the engine takes the command's default; where it
  runs the stock's, `goal start` and `milestone new` start
  as today, and `change start` sends the start with no way, which takes
  Hand it over; where the project's `.temper/` is unread, it waits,
  saying ``waiting: PROJECT's .temper/ has not been read yet`` on stderr,
  and reads again within its wait (`tools-waiting.md`, 1); past it, exit
  1 with that line. Only the read waits: a start the engine answers
  unread is that request's answer, kept under its key, and exits 1 with
  that line.
- **The work's own values** are the start's flags, over the way's
  (`../../domain/ways/README.md`, 3): `--budget` or `--as-allowed`,
  `--deadline` or `--no-deadline`, `--priority`, `--model`, `--effort`
  and `--speed`, each as `goal start` takes it; and for the work's
  landings into the repository's landing branch, `--ci yes|no`,
  `--up-to-date yes|no` and `--approval ROLE:PEOPLE`, repeatable, ROLE
  `owner` or a role's number, or `--approval none` for no approval. A
  flag left out leaves the value to the way.
- **`goal start --milestone TASK`,** where the milestone is a way's work,
  sends the start naming the milestone: the engine makes the goal from
  the milestone's `gathers` recipe. `--way` beside it is refused: the
  milestone's way decides. Into a milestone of no way it runs as today
  (`milestones.md`, 3).
- **Its answer** prints the work's root task as a start's does, then
  `way: NAME (SOURCE)`, and a line per value ignored:
  ``ignored: --model claude-opus-5-5: charter implementer's settings
  offer no such model``. A refusal is exit 1 with its words, as the
  domain names it: ``temper ctl: way `fast` isn't offered in acme; it
  offers hand-it-over, milestone``.

## 2. `way list`

- **`way list --project PROJECT`** prints the project's ways as the
  engine reads them: a first line, `own ways at REVISION (SOURCE)`,
  `stock ways`, or `.temper/ not read yet`, and, where the last read was
  refused, a line with its words; then a line per offered way, its name,
  the command it fits and its headline, the default of its command
  marked `default`. `--json` prints the read as the wire gives it.
- **What this deployment drops of the ways' models**
  (`../../domain/ways/README.md`, 3), the way's file's preview of them
  (`../../draft/ways-recipes.md`, 2): under each way, a line per recipe
  whose models it can't run whole, ``  ignored: RECIPE: PART; PART``;
  and after the first lines, the same for `ways.toml`'s gate recipes,
  ``ignored: ways.toml: RECIPE: PART``. A PART is `[later ][sub-agent
  ]KEY VALUE: WHY`, KEY `model`, `effort` or `speed`, WHY one of `the
  deployment holds no such model`, `charter C's settings offer no such
  model`, `model M declares no such effort` and `model M declares no
  such speed`; or `later: charter C resumes, so its runs take one
  choice`. C is the recipe's settings charter by name; an authority's
  refusal, a creation's alone, is `the authority allows no such model`.
  The engine computes them for the newest revision, without the
  reading party's authority:
  ``  ignored: build: speed ultrafast: model gpt-6.2-sol declares no
  such speed``.
- **Read by** the `Ways` read of the clients' wire (4), by any party with
  a role in the project.

## 3. `way copy`

- **`way copy NAME [--into DIR]`** writes the gallery's way NAME
  (`../../protocol/way-gallery.md`, 2), Hand it over and Milestone among
  them, into `.temper/ways/NAME.toml` under DIR, the working directory
  where it names none, whole; each charter file of the entry's own that
  `.temper/charters/` lacks, as the gallery holds it; and each other
  charter file its recipes name that `.temper/charters/` lacks, with the
  stock's text as `charter copy` writes it (`tools-reads.md`, 1), so the
  copy resolves; then it names NAME in `offer`: a new `ways.toml` with
  `offer = ["NAME"]` where there is none, else NAME appended to the
  array, every other byte kept. It prints each path written and its
  bytes.
- **Refused, writing nothing,** in this order: a name the gallery lacks,
  naming the ways this build holds, ``temper ctl: the gallery has no way
  named fast; its ways: hand-it-over, milestone,
  owner-approved-milestone, second-opinion, careful-newcomer``; an entry
  that is no way, naming what it is and the page that shows it,
  ``temper ctl: docs-fast-lane is a default of ways.toml, not a way;
  temper help way-gallery shows its files``, "the floor's settings" and
  "a standing role's grant" for the other kinds; a held way, naming what
  it needs, ``temper ctl: way hotfix isn't in this build: it needs a
  change's own place in its queue``; a way's file already there, as
  `charter copy` refuses one; a `ways.toml` whose `offer` it can't
  append to in place, saying the line to write. It sends nothing but the
  reads of the charters' words.
- **Why it adds to `offer`:** a copy is the project's to change, and a
  way named in no `offer` runs nowhere; writing a first `ways.toml`
  switches the project to its own ways once it lands
  (`../../draft/ways-temper-dir.md`, 1), which the line printed says.

## 4. `way update` and the wire

- **`way update TASK`** moves the piece of work TASK, whose requester
  the party is, to its way's newest revision
  (`../../domain/ways/README.md`, 9), printing the revision it moved to,
  or the refusal's words.
- **The clients' wire** (`temper-client-wire`,
  `../../protocol/wires.md`, 9) gains, each with its default: the
  `StartWork` request, `{ project, command, way, words, repository,
  milestone, values, after }`, `--deadline TIME` and `--no-deadline`
  sent as their own deadlines, `--after` as the work's first task's
  dependencies, answered with the root task, the way, its source
  and the values ignored, or a refusal, unread among them; the `Ways`
  read; and the `MoveWork` request. A client of the build before sends
  none of them.
- **The `Ways` read's ignored lines** (2): the read gains `ignored`, the
  lines for `ways.toml`'s gate recipes, and each offered way its own,
  each a list of at most 8 lines, one per recipe, `RECIPE: PART; PART`,
  of at most 480 bytes, cut at a character's end with `…`, defaulting
  to none. A client of the build before reads the ways without them.
- **`task show`** prints a task's way, `way: NAME (SOURCE), recipe:
  RECIPE`, from jig's task read (`jig/docs/design/domain/tasks/recipes.md`,
  8), and nothing for work of no way.

## 5. Testing

Focused, in the terminal's tests over the fake engine; one story in
temper's world.

- **Starts:** each command with `--way`; with no way in a project with
  its own, with the stock's and unread; `--template` and `--charter`
  beside `--way` refused before sending; `change start` with and without
  `--repository`; the landing flags; the answer's `way:` and `ignored:`
  lines; `chat start` sending `StartWork` with no template, its `chat:`
  line, today's chat with one, and `--way` refused.
- **`way list`,** each state, and `--json`; a way's and `ways.toml`'s
  ignored lines, each PART's words, a line cut at 480 bytes, and none
  for a way whose models all run.
- **`way copy`:** into an empty directory, beside an existing
  `ways.toml`, over an existing way's file, and a charter file already
  there kept; each built way of the gallery copied into an empty
  directory and judged with no fault, an entry's own charter written
  from the gallery; a name the gallery lacks, an entry that is no way
  and a held way, each refused in its words, writing nothing.
- **`way update`,** moved and refused.

## 6. Later

- **The pages' pass** (`../../draft/ways.md`, section 12): the terminal's
  forms for picking a way, and a role's names beyond `owner`.
