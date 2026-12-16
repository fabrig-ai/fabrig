# Ways from the terminal

Provisional, 2026-11-28, revised 2026-12-03 from
`../../draft/ways-only.md`, 4.4 and 6.3, for one start and a work's
way in `task show`, from
`../../draft/ways.md`, section 4, and
`../../draft/ways-temper-dir.md`, section 2
(`../../draft/ways.execution.md`, W4; the ways' models, W6, and the
gallery's copy, W9, 2026-11-29). How `temper ctl` starts work in a
way, lists a project's ways, copies a way of the gallery into a
repository, and
moves running work to its way's newest revision. What a start does is
`../../domain/ways/README.md`; a way's file is
`../../protocol/way-file.md`.

## 1. Starts

- **`work start --project PROJECT [--way NAME] [--into TASK]
  [--from BRANCH[@COMMIT]] [--repository OWNER/NAME]
  (--budget AMOUNT | --as-allowed) [VALUES]
  TEXT`** starts a piece of work in one of the project's ways
  (`../../draft/ways-only.md`, 4.4): TEXT its words, its first line the
  title, warned past 60 characters. It is sent as temper's own request,
  a `StartWork` of the clients' wire (4), which the engine resolves at
  the project's repository revision (`../../domain/ways/README.md`, 2
  and 4); the way's `start` recipe says what is made. `goal start`,
  `change start` and `milestone new` are gone, with no alias.
- **With no `--way`,** the project's default for words alone; with
  `--from`, the first landing exit `offer` names, never a delegate exit
  taking `diff` (`../../protocol/way-file.md`, 4.4). With no such
  way, the start is refused: ``acme offers no way that lands code you
  hand in``. For either default, `temper ctl` reads the
  project's ways first (2), then sends the start with no way; where the
  project's `.temper/` is unread, it waits, saying ``waiting: PROJECT's
  .temper/ has not been read yet`` on stderr, and reads again within its
  wait (`tools-waiting.md`, 1); past it, exit 1 with that line. Only the
  read waits: a start the engine answers unread is that request's
  answer, kept under its key, and exits 1 with that line.
- **`--into TASK`** adds a task to TASK's work, whose start gathers: the
  engine makes it from the gathering's `gathers` recipe. `--way` beside
  it is refused before anything is sent, ``temper ctl: work start:
  --into's way decides; give no --way beside it``.
- **`--from BRANCH[@COMMIT]`** hands in code already pushed
  (`../../draft/ways-only.md`, 4.5). BRANCH is a nonempty ref name, at
  most 1,024 bytes. The last `@` separates the commit where given, 40
  or 64 hexadecimal digits sent lowercase; a malformed suffix is a usage
  error. Without it, take the branch's head once. A way taking `diff`
  lands that code; a way taking `branch` starts its held branch there;
  neither writes, holds or deletes the person's branch. TEXT gives the
  words as at any start, and no documents pass. `--into` still names a
  gathering task, never the branch to land into. Source refusals are
  `../../domain/forge/change/opened.md`, 2's. A start without code where
  it is required is refused, ``way `land` lands code you hand in: give
  --from BRANCH``; code where the way takes none, ``way `change` takes
  no code: leave out --from``.
- **`--repository`** is needed where the project has more than one
  writable repository and the way's start holds a branch or makes a
  change; `way list` says which ways' starts take it (2).
- **The work's own values,** VALUES, over the way's
  (`../../domain/ways/values.md`, 1): `--deadline TIME` or
  `--no-deadline`, `--priority`, `--model`, `--effort` and `--speed`;
  for the work's landings into the repository's landing branch, `--ci
  yes|no`, `--up-to-date yes|no` and `--approval ROLE:PEOPLE`,
  repeatable, ROLE `owner` or a role's number, or `--approval none` for
  no approval; and `--after TASK`, repeatable, the work's first task's
  dependencies. A flag left out leaves the value to the way.
- **`chat start --project PROJECT (--budget AMOUNT | --as-allowed)
  WORDS`** starts the chat (`../../domain/copies/README.md`, 6): with no
  `--template`, it reads the project's ways as a start does, then sends
  the clients' wire's `StartChat` (4), whatever ways the project runs,
  and prints the chat's task, `chat: SOURCE` and the line on its saves.
  With `--template` it starts Ask temper's chat alone
  (`../../draft/ways-only.md`, 7), a chat of that template with no copy:
  a template whose charter names the asking family
  (`../../domain/agent/ask-temper.md`), the stock's template 5,
  `ask-temper`. Any other is refused, exit 1, before anything is sent,
  naming the project's ways as `way list` reads them, ``temper ctl: chat
  start: --template starts Ask temper alone, and chat is no Ask temper
  template; start a chat with no --template, or work with work start
  --way NAME: acme offers change, goal, milestone``. `--way` is refused
  before anything is sent, ``temper ctl: chat start takes no --way: a
  chat's exits are the project's ways``. `work start` takes no
  `--template`, refused as any flag it lacks.
- **Its answer** prints `done: task N`, then `way: NAME (SOURCE)`, and a
  line per value ignored: ``ignored: --model claude-opus-5-5: charter
  implementer's settings offer no such model``. A refusal is exit 1 with
  its words, as the domain names it: ``temper ctl: way `fast` isn't
  offered in acme; it offers change, goal, milestone``.

## 2. `way list`

- **`way list --project PROJECT`** prints the project's ways as the
  engine reads them: a first line, `own ways at REVISION (SOURCE)`,
  `stock ways`, or `.temper/ not read yet`, and, where the last read was
  refused, a line with its words; then a line per offered way, `NAME
  START  HEADLINE`, then `  takes INPUT, INPUT` for its declared `takes`
  in file order and the controls its start reads (`repository`,
  `priority`, `from`), omitting the line with none, then `  default` for
  the project's default. START is its recipe's executor: `agent`,
  `change`, `gathering` or `person`. So a script knows which flags apply,
  including that a way taking `diff` requires `--from`. `--json` prints the read as the wire
  gives it.
- **What this deployment drops of the ways' models**
  (`../../domain/ways/values.md`, 1), the way's file's preview of them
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
  What is dropped is left to the charter, as a member the recipe leaves
  out is, and that needs no PART (`../../domain/ways/values.md`, 1).
  The engine computes them for the newest revision, without the
  reading party's authority:
  ``  ignored: build: speed ultrafast: model gpt-6.2-sol declares no
  such speed``.
- **Read by** the `Ways` read of the clients' wire (4), by any party with
  a role in the project.

## 3. `way copy`

- **`way copy NAME [--into DIR]`** writes the gallery's way NAME
  (`../../protocol/way-gallery.md`, 2), the stock's among them, into `.temper/ways/NAME.toml` under DIR, the working directory
  where it names none, whole; each charter file of the entry's own that
  `.temper/charters/` lacks, as the gallery holds it; and each other
  charter file its recipes name that `.temper/charters/` lacks, with the
  stock's text as `charter copy` writes it (`tools-reads.md`, 1), so the
  copy resolves; then it names NAME in `offer`: a new `ways.toml` with
  `offer = ["NAME"]` where there is none, else NAME appended to the
  array, every other byte kept. It prints each path written and its
  bytes.
- **With Land where it hands in code:** a delegate exit taking `diff`,
  the stock's `goal` and `milestone` among them
  (`../../protocol/way-file.md`, 8), lands its code through a landing
  exit `ways.toml` offers, and a tree offering none is refused
  (`../../protocol/way-file.md`, 4.4). So where NAME is such a way and
  `offer`, NAME named, would name no landing exit, `way copy` also
  writes the gallery's `land` into `.temper/ways/land.toml`, kept where
  the file is already there, and names `land` in `offer` before NAME:
  a new `ways.toml` holds `offer = ["land", "NAME"]`. The copy then
  judges with no fault. A batch on How work runs is not helped: one
  adding Goal without Land, or removing Land while Goal is offered,
  shows the check's fault under its row, as any fault shows. Free
  Ekanayaka decided it, 2026-12-16, over relaxing the check or refusing
  the copy until Land is offered.
- **Refused, writing nothing,** in this order: a name the gallery lacks,
  naming the ways this build holds, ``temper ctl: the gallery has no way
  named fast; its ways: land, change, goal,
  milestone, second-opinion, hotfix, careful-newcomer``; an entry
  that is no way, naming what it is and the page that shows it,
  ``temper ctl: docs-fast-lane is a default of ways.toml, not a way;
  temper help way-gallery shows its files``, "the floor's settings" and
  "a standing role's grant" for the other kinds; a held way, naming what
  it needs; a way's file already there, as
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
  `../../protocol/wires.md`, 9) holds, each with its default: the
  `StartWork` request, `{ project, way, words, repository, into, from,
  values, after }`, `from` absent or `{ branch, at }` (1), `--deadline TIME` and `--no-deadline` sent as their own
  deadlines, `--after` as the work's first task's dependencies,
  answered with the root task, the way, its source and the values
  ignored, or a refusal, unread among them; the `StartChat` request,
  `{ project, words, budget, deadline, llm }`, answered as a start is,
  its way empty and its source the chat's; the `Ways` read, each
  `OfferedWay` with its `start`, the executor its start recipe names,
  its declared `takes` and its `inputs`, the controls its start reads (2); a ways batch's `default`, one way's
  name or none; and the `MoveWork` request. `StartWork` names no kind of
  work (`../../draft/ways-only.md`, 6.3): its `command` is dropped whole,
  and `milestone` renamed `into`, since a client at another layout is
  refused at its hello and nothing converts for it.
- **The `Ways` read's ignored lines** (2): the read gains `ignored`, the
  lines for `ways.toml`'s gate recipes, and each offered way its own,
  each a list of at most 8 lines, one per recipe, `RECIPE: PART; PART`,
  of at most 480 bytes, cut at a character's end with `…`, defaulting
  to none. A client of the build before reads the ways without them.
- **`task show`** prints a task's way from jig's task read
  (`jig/docs/design/domain/tasks/recipes.md`, 8), after its
  `requester:` line (`results.md`, 1), so a person reads a piece of
  work by its way's own words (`../../draft/ways-only.md`, 6.3):
  - where the read names the work's recipes, a root's, `way: NAME ·
    SHOWN · SOURCE · revision R`, SHOWN and its separator left out where
    it is empty: ``way: change · Change · acme/shop at 1a2b3c4d5e6f ·
    revision 41``;
  - where the task has a recipe, `recipe: RECIPE`, then ` · work: task
    W` where W, its work's root, is another task: ``recipe: reviewer ·
    work: task 40``;
  - a chat's root, its recipes named `chat`, `chat: SOURCE` in place of
    both; a task of no work, ended or live, and a task of a work made
    from no recipe, neither.

  `--json` keeps the read's members: `work` where it isn't 0, `recipe`
  where there is one, and `way`, `{name, shown, source, revision}`,
  where the read names the recipes, a chat's among them.

## 5. Testing

Focused, in the terminal's tests over the fake engine; one story in
temper's world.

- **Starts:** `work start` with `--way`, with `--into`, and with
  neither in a project with its own ways, with the stock's and unread;
  `--way` beside `--into` refused before sending; with and without
  `--repository`; each of VALUES reaching its field; the answer's
  `way:` and `ignored:` lines; `goal start`, `change start` and
  `milestone new` unknown; `chat start` sending `StartChat` with no
  template, its `chat:` line, today's chat with one, and `--way`
  refused.
- **`way list`,** each state, and `--json`; each START and the
  `takes` line; a way's and `ways.toml`'s
  ignored lines, each PART's words, a line cut at 480 bytes, and none
  for a way whose models all run.
- **`way copy`:** into an empty directory, beside an existing
  `ways.toml`, over an existing way's file, and a charter file already
  there kept; each built way of the gallery copied into an empty
  directory and judged with no fault, an entry's own charter written
  from the gallery; `goal` into an empty directory writing `land.toml`
  and `offer = ["land", "goal"]`, `milestone` beside a `ways.toml`
  offering `change` alone appending `land` then `milestone`, and beside
  one already offering `land` writing no `land.toml`; a name the gallery lacks, an entry that is no way
  and a held way, each refused in its words, writing nothing.
- **`way update`,** moved and refused.
- **`task show`,** text and `--json`: a root of a way's work, with a
  shown name and with none; another task of it, with a recipe and with
  none; a chat's root; a root whose read names no recipes; a task of no
  work.

## 6. Later

- **The pages' pass** (`../../draft/ways.md`, section 12): the terminal's
  forms for picking a way, and a role's names beyond `owner`.
