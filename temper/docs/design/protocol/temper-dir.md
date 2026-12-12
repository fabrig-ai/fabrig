# A repository's `.temper/`

Provisional, 2026-11-28, revised 2026-11-30, from `../draft/ways-temper-dir.md`, sections 1,
6 and 8 (`../draft/ways.execution.md`, W2), and `../draft/one-door.md`,
7 (`../draft/one-door.execution.md`, C1), and revised 2026-11-30 from
`../draft/archive/temper-dir-settings.md`, sections 3, 4.1, 6 and 8
(`../draft/archive/temper-dir-settings.execution.md`, S1), for `ci.toml`, and
from its sections 4.2 and 6 (S2) for `areas.toml`. What temper reads of a
repository's `.temper/` and the one judgement it makes of it: its
entries, each file's form and format, names, links and home. The forge
makes it of the files it reads at one commit, both for the project's
repository revision and for the check before a change lands, as the
forge's design says. What a way's file and `ways.toml`'s defaults say
is `way-file.md`, which adds its checks to this judgement.

## 1. In one page

- **Temper's method files** are `ways.toml`, `ways/`, `charters/`,
  `areas.toml`, a project's areas (`areas-file.md`), `landing.toml`,
  its landing (`landing-file.md`), and `roles/`, its standing roles
  (`role-file.md`); with `hooks/` and
  `ci.toml`, a repository's gates and tiers (`ci-file.md`), they are what
  temper reads of `.temper/` (2). Anything else there is neither read nor
  judged.
- **Each file has a form** (3): `ways.toml` and a way's file are TOML,
  read by `skein-toml` (`skein/docs/design/data/toml.md`); a charter's
  file is Markdown with optional front matter; `hooks/config.toml` is
  the hooks' own subset (`hooks.md`, 2.3).
- **Names** (4) are jig's: 1 to 32 bytes of lowercase letters, digits
  and `-`, starting with a letter. A way is `ways/NAME.toml`, a charter
  `.temper/charters/NAME.md`.
- **Links** (5): `offer` names files that exist and `default` an
  offered way; a symbolic link stands only at a hook's name.
- **Home** (6): the method files sit in the project's home repository
  alone; `hooks/` and `ci.toml` are each repository's own.
- **Formats** (7): each file's `format`, absent 1; every shipped format
  reads, and a newer one is refused by name.
- **A charter's file** (3.3): a front matter naming its `format` and
  its `settings` charter, then its instructions and its parts, words
  alone.
- **One judgement** (8): the files of one commit and the deployment's
  charters in, the tree's faults out, each `FILE:LINE: why`, in a fixed
  order.

## 2. What temper reads

| Entry | It must be | Read |
|---|---|---|
| `.temper/ways.toml` | a regular file | its bytes (3.1) |
| `.temper/ways/` | a directory of `NAME.toml` regular files | each file's bytes (3.2) |
| `.temper/charters/` | a directory of `.temper/charters/NAME.md` regular files | each file's bytes (3.3) |
| `.temper/hooks/` | a directory | its listing; `config.toml`'s bytes (3.4) |
| `.temper/ci.toml` | a regular file | its bytes (`ci-file.md`); then the forge's workflow directory's listing and each branch its tiers name (`ci-file.md`, 5) |
| `.temper/areas.toml` | a regular file | its bytes (`areas-file.md`) |
| `.temper/landing.toml` | a regular file | its bytes (`landing-file.md`) |
| `.temper/roles/` | a directory of `.temper/roles/NAME.toml` regular files | each file's bytes (`role-file.md`) |

- **A tree holds temper's method** where `.temper/` holds `ways.toml`,
  `ways/`, `charters/`, `areas.toml`, `landing.toml` or `roles/`, as any kind of entry: the
  judgement says so (8), and the forge's design says what follows from
  it. A tree holding `areas.toml` alone holds method, and runs the stock
  ways, as one holding `charters/` or `roles/` alone does.
- **A tree holds `ci.toml`** where `.temper/` holds an entry of that
  name, of any kind: the judgement says so too (8). `ci.toml` is no
  method file: a tree holding it alone holds no method.
- **`ways/`, `charters/` and `roles/` are temper's alone:** an entry there that
  isn't a regular file named `.temper/ways/NAME.toml`, `.temper/charters/NAME.md` or `.temper/roles/NAME.toml` is a fault, a
  directory, a link or a submodule among them.
- **The rest of `.temper/` is not judged:** `hooks/`' other entries,
  a `README.md`, any other file or directory. The listing of `hooks/`
  tells whether it contains a file or link named `deliver`, without
  reading its contents or following a link. Hooks are
  checked where they run (`hooks.md`, 2.2 and 4.3).
- **A listing names kinds** (skein's `forge/vocabulary.md`, 1.3): a
  file, a link, a directory or a submodule. An entry of the table above
  of another kind than it must be is a fault, naming its path and what
  it is: ``.temper/ways.toml: a symbolic link; temper reads a regular
  file here``.

## 3. The files

### 3.1 `ways.toml`

TOML, at most 65,536 bytes, its keys at format 1:

| Key | Its value | Absent |
|---|---|---|
| `format` | an integer from 1 (7) | 1 |
| `offer` | an array of names (4), at least one, none twice: the ways the project offers, for every start; those with `takes` are the chat's exits, in this order (`way-file.md`, 4.4) | a fault |
| `default` | a name `offer` holds whose way isn't a landing exit: the way an unnamed start with words alone takes (`../domain/ways/README.md`, 2; `way-file.md`, 9); a table here is not read, and gives none | the first way `offer` names that isn't a landing exit |
| `defaults` | the project's defaults across its ways (`ways-toml.md`, 1) | the stock's |
| `tasks` | the gate recipes `defaults` names (`ways-toml.md`, 1) | none |
| `chat` | the chat's recipe (`ways-toml.md`, 1.1) | the stock's |

- **An unknown key is a fault,** at any depth, naming its line:
  ``.temper/ways.toml:4: unknown key `defualts` ``. A key a later design
  adds reads from the build that adds it, and an older build refuses
  it, as `configuration/file-formats.md`, 4 has it for every file.
- **A value of another type** is a fault naming its key and what it
  must be: ``.temper/ways.toml:2: `offer`: an array of way names``.

### 3.2 A way's file

`ways/NAME.toml`: TOML, at most 65,536 bytes. Its `format` is judged
(7); its other keys are `way-file.md`'s, which judges them as it reads
them. A way's file `offer` doesn't name is judged as one it names, and
offers nothing.

### 3.3 A charter's file

`.temper/charters/NAME.md`: UTF-8, at most 65,536 bytes: a front matter
or none, then the charter's instructions, then its parts, the project's
charter NAME whole (`../domain/agent/project-charters.md`, 3). One
reader serves every caller, `temper-charter-set`'s, called for one
file's text: this judgement, the root's set
(`../domain/agent/project-charters.md`, 4) and `temper ctl charter
copy` (`../client/ctl/tools-reads.md`, 1). A settings file's overlay
files are read by it too, taking `format` alone
(`../client/ctl/overlays.md`, 2).

- **The front matter:** from a first line `+++` to the next line `+++`,
  TOML read by `skein-toml`, at format 1:

  | Key | Its value | Absent |
  |---|---|---|
  | `format` | a whole number from 1 (7) | 1 |
  | `settings` | a name (4): the deployment's charter whose settings it runs by, its models, tools, hosts, waiting, resume and budget | the file's own name |
  | `line` | a string of one line, 1 to 184 bytes: what the charter is for, its stop's card's line (`../domain/forge/change/branch-path.md`, 4, *A card's line*) | the first sentence of its instructions |
  | `runs` | an inline table of two names (4), `first` and `later`, neither `job`: what its tasks are called, `first`'s until a task's first activation ends, `later`'s after (jig's `jig/docs/design/domain/engine/views.md`, 7): `runs = { first = "designer", later = "coordinator" }` | none: its tasks take the stock run names for its name (`configuration/engine.md`, 9) |

  A `line` of another form names its key and what it must be:
  ``.temper/charters/careful.md:2: `line`: one line of 1 to 184 bytes``.
  It is words alone: no run reads it, and the charter's instructions
  don't hold it. No stock or gallery charter writes one yet, and `charter
  copy` writes none, since a build before this one refuses the key (10).
  An overlay's file naming `line` is refused at apply as one naming
  `settings` is (below), ``…: `line` is a project's charter file's
  key``: a deployment's charter's line is its first sentence.
  `runs` is words alone too: no run reads it, so it changes no charter's
  room (8.1). Its faults, each at the key's line, are judged after
  `format`'s and `settings`' own, so a file naming a bad `settings` and
  a bad `runs` gives `settings`' fault:
  - a value that isn't an inline table of strings, a `[runs]` table
    among them, or one missing `first` or `later` or holding another
    key: ``.temper/charters/goal.md:2: `runs`: an inline table of two
    names, `first` and `later` ``;
  - a string that isn't a name: ``.temper/charters/goal.md:2:
    `runs.first`: `Designer` is no name: 1 to 32 lowercase letters,
    digits and `-`, from a letter``;
  - `job`: ``.temper/charters/goal.md:2: `runs.later`: `job` names
    jobs``.

  An overlay's file naming `runs` is refused at apply as one naming
  `line` is, ``…: `runs` is a project's charter file's key``, and
  `charter copy` writes none (10).
  Any other key is a fault naming its line: ``.temper/charters/careful.md:3:
  unknown key `model`: a charter's file holds words alone; models,
  tools, wakes and budgets are settings``. A first line `+++` with no
  closing one is ``FILE:1: front matter: no closing `+++` ``; a value of
  another type names its key and what it must be, as in `ways.toml`
  (3.1). An overlay's file naming `settings` is refused at apply,
  naming its line: ``…: `settings` is a project's charter file's key``.
- **The instructions:** the text after the front matter up to the first
  part's heading, or to the file's end where it has none.
- **The parts:** each from a line beginning `## part, on:` to the next
  such line or the file's end, other headings included; its reasons the
  rest of that line, split at commas, each trimmed of spaces, named as
  jig names a part's reasons (`jig/docs/design/domain/tasks/messages.md`,
  6). The heading line is no part of its text. A heading whose reasons
  are none, hold an empty name between commas, repeat one, or name one
  jig doesn't, is a fault at its line: ``.temper/charters/lead.md:40:
  `## part, on: frist`: `frist` is no reason a part is selected by``.
- **Texts** keep every byte as written but the line feeds that open and
  close the instructions and each part, as the stock's set joins them
  (`../domain/agent/charter.md`, 1). Empty instructions are none; a part
  is a part whatever its text.
- **Written back the same:** a charter written in this form, no front
  matter, its instructions, then for each part a blank line, its heading
  `## part, on: ` and its reasons' names joined by `, ` in jig's order,
  and its text, reads back to the same instructions and parts. A text
  holding a line that begins `## part, on:`, in its instructions or a
  part, can't be written so, and the writer refuses it, naming the
  part and the line.

### 3.4 `hooks/config.toml`

Read by the hooks' own reader (`hooks.md`, 2.3), each fault it names
this judgement's, at its line. Missing, it is silent.

## 4. Names

- **A name** is 1 to 32 bytes of lowercase ASCII letters, digits and
  `-`, starting with a letter: jig's `is_name`
  (`jig/docs/design/domain/engine/settings.md`, 1, *Names*). A way's
  name is its file's stem in `ways/`, a charter's in `charters/`, a
  role's in `roles/`.
- **Unique within its kind,** by its path: no two ways, no two
  charters and no two roles share a name. A way, a charter and a role
  may.
- **Free:** no deployment's name is reserved here (`../draft/ways.md`,
  section 9): a charter's file named as a deployment's charter is the
  project's charter of that name.
- **A fault names the entry:** ``.temper/ways/Hand-over.toml: `Hand-over`
  is no name: 1 to 32 lowercase letters, digits and `-`, from a
  letter``; in `offer` or `default`, its line.

## 5. Links

- **Between files:** each name in `offer` has its file,
  ``.temper/ways.toml:2: `offer` names `pair`, and `.temper/ways/pair.toml`
  is missing``; `default` is in `offer`, ``.temper/ways.toml:6:
  `default` names `pair`, which `offer` doesn't``.
- **Symbolic links:** a link stands only at a hook's name
  (`hooks.md`, 2.2); at any path of section 2's table, or inside
  `ways/`, `charters/` or `roles/`, it is a fault (2), and its bytes are never
  read. A hook's link is judged where the hook runs, since the forge's
  listing gives no link's target (skein's `forge/vocabulary.md`, 1.3).

## 6. Home

- **A project's method has one home:** its home repository, the one its
  path is drawn over (`../domain/forge/change/branch-path.md`, section
  1). In another of the project's repositories, each of `ways.toml`,
  `ways/`, `charters/`, `areas.toml`, `landing.toml` and `roles/` that `.temper/`
  holds is a fault:
  ``.temper/ways.toml: a project's ways live in its home repository,
  OWNER/NAME``, or, where the project has none, ``...: a project's ways
  live in its home repository, and it has none``; for `areas.toml`, "a
  project's areas" (`areas-file.md`, 4); for `landing.toml`, "a
  project's landing" (`landing-file.md`, 5); for `roles/`, "a project's
  roles" (`role-file.md`, 4).
- **Hooks are each repository's own:** `hooks/` is judged in every
  repository.
- **So is `ci.toml`:** it names the workflows of the repository that
  holds it, and is judged in every repository, the home or not
  (`ci-file.md`, 5).
- **A context repository's `.temper/`** is never read.

## 7. Formats

| File | Its format's place | Newest |
|---|---|---|
| `ways.toml` | `format`, a key of its top table | 1 |
| a way's file | `format`, a key of its top table | 1 |
| a charter's file | `format = N`, its front matter's line | 1 |
| `hooks/config.toml` | `format = N`, before any header (`hooks.md`, 2.3) | 1 |
| `ci.toml` | `format`, a key of its top table (`ci-file.md`, 7) | 1 |
| `areas.toml` | `format`, a key of its top table (`areas-file.md`, 6) | 1 |
| `landing.toml` | `format`, a key of its top table (`landing-file.md`, 7) | 1 |
| a role's file | `format`, a key of its top table (`role-file.md`, 6) | 1 |

- **The rule is `configuration/file-formats.md`'s,** whole: absent is 1;
  a format moves only for what an older file can't say, with its moves'
  records; every format shipped keeps reading; temper writes `format`
  only above 1; nothing rewrites a person's file.
- **Judged before the file's keys:** a format that isn't a whole number
  from 1 is ``FILE:LINE: format: a whole number from 1``; one above the
  newest is ``FILE:LINE: format N; this temper-engine reads format 1:
  upgrade it, or write the file at format 1``, and neither judges the
  file further.
- **Longer than the store's rule:** a repository's file lives where
  temper has no say, so a format reads for as long as temper ships
  (`../draft/ways-temper-dir.md`, 8).
- **Frozen fixtures** (`configuration/file-formats.md`, 7):
  `temper/crates/temper-protocol-temper-dir/formats/temper-dir/1/` holds a `.temper/` at
  format 1, with `ways.toml`, two ways' files, two charters' files and
  `hooks/config.toml`, none naming `format`, written before a way's
  members were read: its reader's test reads it to the faults
  `way-file.md` names for its ways, their words pinned, and to none
  else. `temper/crates/temper-protocol-temper-dir/formats/ways/1/` holds a `.temper/` whose
  ways and defaults read with no fault (`way-file.md`, 10).

## 8. The judgement

- **What it is given:** the listing of `.temper/` and of each directory
  of section 2 it holds, each entry a name and a kind; the bytes of each
  file section 2 reads, and whether its read was cut; whether the
  repository is the project's home, with the home's name; and the
  deployment's charters, as the root last gave them to the forge (8.1).
  Where the tree holds `ci.toml`, also the forge's workflow directory's
  listing at the commit, whether each branch its tiers name exists, and
  the deployment's bounds on gates and tiers; where it holds
  `landing.toml`, the deployment's figures its rules and landing are
  judged by (`landing-file.md`, 5); where it holds `roles/`, the
  deployment's `forge.role_budget` (`role-file.md`, 4). Whether an owner has an
  account on the repository's forge is not given: an owner signs in
  temper wherever none has one (8.2).
- **What the tree is laid on:** nothing, a tree, or itself. A way's
  `line` past 160 bytes is a fault only in a way's file the tree it is
  laid on lacks byte for byte (`way-file.md`, 2): laid on nothing, every
  way's file is held to it; laid on itself, as a landing branch's tree
  is, none is.
- **What it gives:** whether the tree holds temper's method (2), whether
  it holds `ci.toml` (2), and its faults, in order, at most 16, the
  count of those past 16 beside them. No fault is a good tree.
- **Its warnings,** beside its faults: each a member read and ignored
  (10), written as a fault is, ``PATH:LINE: WHY``, in the same order, at
  most 16, those past it dropped. A warning refuses nothing: a tree with warnings
  and no fault is good, and its read gives its values as if the member
  were left out. The forge logs a revision's warnings
  (`../domain/forge/temper-dir.md`, 3); the check before landing and
  every other caller drop them. A grant (`way-reader.md`, 1.2) is read
  the same, its warnings ``line N: WHY``, which `temper ctl role start`
  prints (`../client/ctl/tools-acts.md`, 1).
- **A charter's file, judged whole** (3.3, 8.1): its front matter and its
  part headings; then its settings charter, `settings` or its own name,
  one the deployment's charters hold:
  ``.temper/charters/careful.md:2: `settings` names `careful-impl`,
  which this deployment's settings don't offer``, or, with no
  `settings`, ``.temper/charters/careful.md: no `settings`, and this
  deployment offers no charter `careful` ``; then its words within the
  room that charter leaves them (`../domain/agent/room.md`, 4.6): whole,
  within jig's bounds, ``.temper/charters/implementer.md: its words take
  70,112 bytes and 3 parts on every wake, as jig counts a run's; charter
  `implementer` leaves them 52,000 bytes and 8 parts``; then on each wake
  that section judges, in its order, the instructions and the parts
  whose `on` meets the wake, ``.temper/charters/goal.md: on a first wake
  its words take 27,578 bytes owned; charter `goal` leaves them
  25,081``, the wake spelt as a refusal of `room.md`, 4.5 spells it and
  the measure the one that sets the room. A file has one such fault,
  the first that fails, the whole before the wakes. Past the files, the charters' count
  within the deployment's: ``.temper/charters/: 40 charters; this
  deployment's tasks hold at most 32``.
- **Its order** is the reader's: entries before files; paths in byte
  order; in a file, its format first (7), then its lines in order, then,
  for a charter's file, its settings charter and its room, for a way's
  file, its recipes' agreement, the guardrails and its charters
  (`way-file.md`, 9), for `ci.toml`, its checks in `ci-file.md`, 5's
  order, for `areas.toml`, `areas-file.md`, 4's, for
  `landing.toml`, `landing-file.md`, 5's, and for a role's file,
  `role-file.md`, 4's; the charters' count
  after the files; home last.
- **Bounds:** at most 64 files read, each within its section's bytes,
  at most 524,288 bytes in all. A listing or a file the forge cut is a
  fault, ``FILE: past what temper reads, 65,536 bytes``; past the files'
  or the bytes' count, ``.temper/: past what temper reads: 64 files``.
- **One judgement, four callers:** the forge's read and the landing
  check give it the same input for the same commit, the same tree it is
  laid on and the same deployment's charters, and get the same answer.
  The forge's read, and a revision judged again, lay a landing branch's
  tree on itself; the check lays the tree that will land on the tree
  below it (`../domain/forge/temper-dir.md`, 4). The read `WaysBatch`
  gives it a client's batch laid over the home's last good tree, so
  that what a page accepts is what lands
  (`../domain/forge/temper-dir.md`, 4.1); a chat's copy gives it its
  tree whole, composed as a batch is and laid on that last good tree,
  so that what a chat shows is what would land
  (`../domain/copies/ways.md`, 3).

### 8.1 The deployment's charters

- **What they are:** for each charter the newest settings offer that has
  a name (`jig/docs/design/domain/engine/settings.md`, 1, *Names*), its
  name and the room it leaves a project's words, by the one measure the
  engine's start and the settings' entrances judge a charter by
  (`../domain/agent/room.md`, 4.6): whole, the most bytes and parts a
  project's charter run by its settings may hold so that the charter
  jig composes (`jig/docs/design/domain/engine/project-charters.md`, 5)
  passes jig's bounds, `core.run_bytes` and `tasks.charter_parts`, the
  words counted as jig counts a charter's, its instructions and each
  part with what joins it; and on each wake that section judges, the
  most bytes its words on that wake may take, with the measure that sets
  it; none where nothing fits. Beside
  them, `tasks.charters`, the most charters a project may keep, and the
  floor's reviewer as a work's path takes it (its name, words and parts),
  so that a nested path (`way-file.md`, 9) is counted against the tree's
  own charters as the work it starts will draw it.
- **Given by the root,** which holds the settings and the limits: at its
  start, before the forge's first read, and in each decision that makes a
  settings revision. The forge keeps the last in memory, never in the
  store, and judges every tree against it.
- **A settings change is judged against every project's `.temper/`:** at
  the entrances that judge a charter's room (`../domain/agent/room.md`,
  4.1), a change that would move the deployment's charters is judged
  against each project's current repository revision
  (`../domain/forge/temper-dir.md`, 3) that holds temper's method: its
  files judged as section 8 judges a tree, against the deployment's
  charters now and against those the change would make, its listing the
  revision's files, each a regular file, with no `hooks/`, its home the
  project's. Where the revision judges with no fault now and would fault
  then, the change is refused as a charter left too little room is
  (`../domain/agent/room.md`, 4.1), naming the first of its items that
  touches a charter, a model or the limits, its words ``project NAME's
  .temper/ at COMMIT would fail: PATH:LINE: WHY``, NAME the project's
  name, COMMIT the revision's at 12 hexadecimal digits and the fault the
  first the judgement gives; the first such project in number order is
  named. So a revision that passed passes still, and the binding
  (`jig/docs/design/domain/engine/project-charters.md`, 6) refuses
  nothing a read admitted.
- **What isn't judged again:** a proposal's acceptance, as for a
  charter's room (`../domain/agent/room.md`, 4.1). A revision a landing
  moved between a proposal and its acceptance is judged at the next
  read and at the next check before landing, against the charters then,
  where a fault the base has is held for a person and repairs no change
  (`../domain/forge/temper-dir.md`, 4); and an engine's start, whose
  defaults may move, reads each home again (there, 2), and judges each
  last good revision again, the stock running where it faults
  (`../domain/forge/temper-dir-stock.md`, 2).

### 8.2 Who can sign

- **Not the judgement's:** an owner signs a change of `.temper/` in
  temper, on any forge (`../domain/forge/temper-dir.md`, 5.1), so no
  tree is judged by whether an owner has an account on its forge, and
  the root gives the forge no list of forges where none can sign.
- **Who may sign** is a person holding the project's owner role, on the
  forge where the root knows their account
  (`../domain/forge/adoption-person.md`, 3) or in temper at any time
  (`../domain/forge/temper-dir.md`, 5.2). The owners' sign-off, the
  home's `[landing] sign_off` as the guards in force give it
  (`../domain/forge/guards.md`, 1), is in force wherever it is on, on
  every forge (`../domain/forge/temper-dir.md`, 5).

## 9. Testing

Focused, with fuzzy where it says, in the judgement's crate.

- **Every fault:** a table of trees, one per fault of sections 2 to 8,
  each with its words and line, given a deployment's charters.
- **A charter's file:** front matter with `format` and `settings` in
  either order, and with neither; parts with one and several reasons;
  instructions alone; and the writer's text of any instructions and
  parts reading back to them, fuzzy too. Its room: parts on reasons no
  wake joins judged apart and parts a wake joins summed, each wake and
  the whole at exactly its room and a byte past it, each refusal naming
  its wake, measure and figures.
- **A settings change** refused for a project whose current revision it
  would fail, naming the project and the file, and admitted where the
  revision faults already or the change moves no charter's room.
- **The fixtures** of 7 read with no fault.
- **`ci.toml`:** each check of `ci-file.md`, 5, with its words, in the
  forge's crate where it needs the bounds or the reads; a tree holding
  `ci.toml` alone holds no method; a tree holding it judged the same on
  the playground's forge and on one where no owner has an account.
- **`areas.toml`:** each check of `areas-file.md`, 4, with its words; a
  tree holding it alone holds method; it is a fault outside the home.
- **Order and bound:** a tree with more than 16 faults names the first
  16, in order, and the count past them.
- **Fuzzy:** any tree within the bounds, of any entries, kinds and
  bytes, is judged within the bounds and the same twice; a good tree
  with one entry changed to a fault's form is judged with that fault.

## 10. Upgrades

- **No version moves:** every `.temper/` file's newest format is 1, the
  form of every file written before this design, and `hooks/config.toml`
  without `format` reads as before.
- **`ci.toml` is new** at format 1: a build before it neither reads nor
  judges it (1), so its landing before the redeploy changes nothing
  (`ci-file.md`, 8).
- **`areas.toml` is new** at format 1 too, and so is a tree's method
  holding it: a build before it neither reads nor judges it, and takes a
  home holding it alone as holding no method (`areas-file.md`, 7).
- **Older builds** refuse `format` in `hooks/config.toml`, as a key
  before any header; nothing temper writes names it
  (`configuration/file-formats.md`, 9).
- **A charter's file at format 1** gains `settings` and its parts' form
  (3.3) with no format's move: a file written before them, with no front
  matter or `format` alone and no part heading, reads to the same text,
  its instructions. A build before them refuses a front matter naming
  `settings`, as 3.1 has a key a later design adds, so the last good
  revision holds on it.
- **A charter's `line`** (3.3) joins format 1 the same way: a build
  before it refuses a front matter naming it, so nothing temper ships or
  writes names it until the release after the build that reads it.
- **A charter's `runs`** (3.3) joins format 1 as `line` did: a build
  before refuses it, so nothing temper ships or writes names it, and
  fabrig's own `.temper/charters/goal.md` gains
  `runs = { first = "designer", later = "coordinator" }` in a landing of
  its own once dev.fabrig.ai runs a build that reads it; meanwhile its
  goals are named so by the stock run names (`configuration/engine.md`,
  9). A build gone back then drops the stored names (jig's
  `jig/docs/design/domain/engine/project-charters.md`, 8), and its last
  good revision of `.temper/` is the one before the key.
- **`ways.toml`'s `default`** (3.1) is one name at format 1, in place of
  the `[default]` table keyed by start commands
  (`../draft/ways-only.md`, 9): this build reads a table there as none,
  with no fault, so a file written before, the frozen fixtures of 7
  among them, keeps reading, its default then its first offered way
  that isn't a landing exit. A build before refuses a name there, as
  "a table of start commands", so a project landing `default = NAME`
  keeps its last good revision on that build, and the check before
  landing (`../domain/forge/temper-dir.md`, 4) refuses it there: fabrig's
  `.temper/` drops its table and orders `offer` instead, its default its
  first offered way under both builds, and writes `default` once
  dev.fabrig.ai runs a build that reads it.
- **`questions` goes** (`../draft/project-as-code.md`, 3): a change
  recipe's and `[defaults]`' (`way-file.md`, 4.1, and `ways-toml.md`, 1) and a grant's
  (`way-reader.md`, 1.2), since every change a task makes relays its
  questions (`../domain/forge/change/questions.md`, 1). Until
  dev.fabrig.ai runs this build, `questions = "up"`, and `questions` in
  a grant's `May set:`, is read and ignored with a warning (8),
  `` `questions`: questions always go up; read and ignored``; any other
  value is a fault, `` `questions`: questions always go up``, so a
  revision holding one stays the last good one. A later build reads
  each as an unknown key. A change text (`way-reader.md`, 1.1) keeps
  `questions`, written `"up"`, and a build before's `"none"` reads as
  it did, so running work keeps its route. The stock ways, the
  gallery's and fabrig's `.temper/` hold none; the frozen format-1
  fixture of 7 that holds `questions = "up"` reads with its warning.

## 11. Later

- **A hook link's target,** where a forge's read gives it, judged before
  it lands.
