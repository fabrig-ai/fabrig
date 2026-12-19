Contract: the format number of every file a person writes for temper, when it moves, and how a release reads older and newer formats; every person's `temper.toml`, settings file, charter file and `.temper/` file, and the commands that read and print them, depend on it.

# The format of a file a person writes

Every file a person writes for temper names its format, a whole number;
a format moves only when an older file can't be read as the newer one;
and a release reads every format temper has shipped, converting an
older file as it reads it and refusing a newer one by name. This
document holds the rule every such file follows; each file's own
contract says its place, its words and its tests: [`file.md`](file.md)
for `temper.toml`, ctl's for a settings file and a charter file, and
the `.temper/` directory's for a repository's files.

## 1. In one page

- **Every file a person writes names its format** (section 2), `format`
  at its top; a file without one is format 1, so every file written
  before formats reads as it did.
- **A format moves only for what an older file can't say** (section 3):
  a key renamed, reshaped, moved out of the file or gone. An addition
  with a default never moves it. Each move is a record of its file's
  table of moves, with its code named there.
- **An older format is converted as it is read** (section 4), key by
  key, each key a move touched said in one line on stderr, then checked
  and used as a file at the newest format. Nothing it says is dropped in
  silence, and an unknown key is refused at every format.
- **A newer format is refused by name** (section 5), before anything is
  read further or applied.
- **A person sees and rewrites** (section 6): help shows the newest
  format and each move, and `config upgrade` and `settings upgrade`
  print a file at the newest format. Nothing rewrites a person's file.
- **Frozen fixtures** (section 7): for each format shipped, example
  files kept in the tree and never edited, a check refusing an edit.
- **Shipped means released** (section 3): until temper's first release
  no file's format moves, and a key whose feature goes is simply
  unknown at format 1. Every kind's newest format is 1 (section 8).

## 2. A file's format

| Kind of file | Its format's place | Newest | Reader |
|---|---|---|---|
| `temper.toml`, each binary's | `format`, a key of its top table | 1 | every command that reads it |
| a settings file | `"format"`, a member beside `items` | 1 | `temper ctl settings apply`, `propose` and `upgrade` |
| a charter file a settings file names | `format = N`, the one line of its `+++` front matter | 1 | the same, with its settings file |
| `.temper/`'s files: `ways.toml`, a way's, a charter's and `hooks/config.toml` | `format`, a key of its top table, or its front matter's line; `hooks/config.toml`'s before any header | 1 | the forge's read and check of `.temper/`; the worker, for `hooks/config.toml` |

- **A whole number from 1,** in decimal. Anything else in the place is
  refused alone, naming the file and `format`, since no other key can
  be judged without it: `temper.toml:3: format: a whole number from 1`.
- **Absent is 1.** No file written before formats needs a change.
- **One number per kind of file,** not per binary or per release:
  `temper.toml`'s formats are shared by the three binaries' shapes, each
  reading its own keys (`file.md`, section 1), and a charter file's
  format is its own, not its settings file's. A release that moves no
  format changes no file.
- **Written only above 1:** a renderer writes `format` only where the
  newest format is above 1, so no file this release prints names one,
  a settings file's and `init`'s among them, and a build that predates
  formats never meets a `format` its person didn't write.

## 3. When a format moves

- **Only for what an older file can't say as the newer one would:** a
  key renamed; a value's form or meaning changed; a group made a table
  or a table flattened; a key whose value moved out of the file, into
  settings or the store; a key whose feature is gone.
- **Never for an addition:** a new key with a default, or a new value
  of an existing key's form, keeps the format. An older file lacks it
  and takes the default.
- **One format per landing that moves it:** the moves one landing makes
  together are the next format, the newest plus 1, with their records,
  their code and that format's fixtures (section 7).
- **Each move is a record** of its file's table of moves, beside the
  table that declares its keys (for `temper.toml`, `temper-config-shell`'s
  rows; for a settings file, `FIELDS`' shape and member): the format the
  move made, the key's name in the format before it, and one of:

  | Move | It records | An older file's key is | Its notice, after `KEY: ` |
  |---|---|---|---|
  | renamed | its new name | read at its new name | `format F; format N writes it as NEW` |
  | converted | its name at the new format, a conversion, and words | converted by the conversion, then read at that name | `format F; format N writes it as WORDS` |
  | moved out | its home, a seeding, and words saying where its value lives | handed to its home's seeding (section 4) | `moved: WORDS; this start seeded it`, or `ignored; moved: WORDS` |
  | gone | the release that took it away | ignored | `ignored; RELEASE took it away` |

  F is the file's format and N the newest. A key's format is the format
  of the move that made it, or 1: a key added with a default makes no
  move, so it records none.
- **A conversion and a seeding are named code** in the reader's crate,
  each written and tested in the landing that makes its move. One table
  still declares every key at the newest format; a reader keeps each
  move for as long as temper ships.
- **Shipped means released** (the user, 2026-12-01): a format is
  shipped once a release of temper reads it, and only a shipped format
  has readers to keep. Until temper's first release, no file's format
  moves: a change that would move one changes format 1 itself, so a
  key whose feature goes is simply unknown at format 1, refused as any
  unknown key is (section 4).

## 4. Reading an older format

In order, for every file of section 2:

1. **Parsed, its format read** (section 2). A newer format is refused
   (section 5).
2. **Moved to the newest format:** at an older format, each move of
   each later format applies in the order of its format, key by key,
   so a file at format 1 read by a release at format 3 takes format 2's
   moves, then format 3's.
3. **Checked and used** as a file at the newest format, by its table.
   An unknown key is still refused, at every format, naming its line: a
   misspelt key is no older key, and a name a move took away (renamed
   from, converted from, moved out, gone) is unknown in a file at that
   move's format or later.
4. **Noted:** one line per key a move touched, in its file's form
   (`temper.toml:LINE: KEY: WORDS`; `settings file item N: PATH:
   WORDS`), WORDS section 3's notice, on stderr before the command goes
   on. The command goes on: a start starts, and a call is sent.

- **A key whose value moved out** is handed, with its value and line,
  to its home's seeding, which the start runs once the home can be
  read: where the home has no value yet, the key's value seeds it, and
  the start says so; at every later start the home has one, and the
  start says the key is ignored and where its value lives. The key's
  value never overrides its home's. A command that doesn't open the
  home, `config upgrade` among them, notes `moved: WORDS` alone.
- **A home's seeding comes with its first key:** what a home is (a
  setting, a record of the store), how a start reads whether it has a
  value and how it writes one are that home's, written in the landing
  that moves the first key there. This release moves no key, so it has
  none.
- **Nothing an older file says is dropped in silence:** each key is read
  at the newest format, moved with its notice, or refused.

## 5. A newer format

- **Refused by name,** with nothing read further or applied, since no
  release can know what a newer key means:
  `temper.toml: format 3; this temper-engine reads formats 1 to 2:
  upgrade it, or write the file at format 2`, the binary's own name;
  where a reader reads format 1 alone, `reads format 1`, and `write the
  file at format 1`. The binary doesn't start.
- **The same for every file:** a settings file at a newer format, or
  one naming a charter file at a newer format, is refused before
  anything is sent; a repository's `.temper/` at a newer format keeps
  its last good revision.

## 6. Printing a file at the newest format

- **`temper-box config upgrade`, `temper-engine config upgrade` and
  `temper-worker config upgrade`** (`file.md`, section 6), and **`temper
  ctl DIRECTORY settings upgrade FILE`**, read a file as their file's
  commands read it, print its notices on stderr and the file at the
  newest format on stdout, and exit 0. A file the read refuses prints
  its refusal as the file's other commands print it, and exits 1.
- **Rendered from its values,** as `init`'s file is, `format` written
  only above 1 (section 2): a person's comments aren't kept, so a person
  carries them over, or edits the file in place by the notices, which
  say what changed.
- **None writes a file.** A person writes the printed one. A key moved
  out of the file isn't printed: its notice says where its value lives.
- **A repository's files** are rewritten by a change Ask temper
  proposes after an upgrade, never in place.

## 7. Frozen fixtures

- **Where:** beside the tests that read them, in the reading package's
  `formats/` directory, a directory per kind of file and format:
  temper-config-shell's `temper-toml/1/`; temper-client-tools'
  `settings/1/` and `charters/1/`, side by side, since a settings
  overlay names its charters as `../../charters/F`;
  temper-protocol-temper-dir's `temper-dir/1/` and `ways/1/`. The
  landing that makes a format adds its directories there.
- **What each format's holds:** for `temper.toml`, one file per shape,
  `box.toml`, `engine.toml` and `worker.toml`, each holding every public
  key its shape reads at that format (`file.md`, 3.1), internal and test
  keys being no person's; for a settings file, files that together hold
  an item of every kind a settings file sets, an edit `removed` and
  `reset`, and an overlay of each form, one naming the charter files of
  the same format as `../../charters/F`; for charter files, a set of the
  names its format's release read, so format 1's holds five, without
  `design`, which an overlay may leave out. Format 1's name no
  `format`, as no file written before formats does.
- **Never edited after its release:** a focused check in
  `tests/boundary/` refuses a tree in which a file under one of those
  `formats/` directories, the roots it names, that its base holds is
  changed or gone, comparing bytes; a new file or directory passes. A
  format's fixtures that move to another package move no byte, and the
  landing that moves them names their new root. Its base is the
  landing's, found as the host tools' contracts check finds it
  (`tests/boundary/tests/repository/host_tools.rs`). A fixture found
  wrong after its release stays: the next format's fixtures show the
  right form.
- **Each is read by its reader's tests:** each fixture of each format
  reads, with its notices, to the same start's document, or the same
  settings items, as its rendering at the newest format does.

## 8. Upgrades

- **The first move, folded back before any release** (the user,
  2026-12-01: format 1 had no reader but us): a settings file's format
  2, which took away kind 4's `merge_job`, `close_job` and
  `check_timeout_ms`, is format 1 again, so that no format moves before
  temper's first release (section 3). Format 1 means what format 2
  meant: the three are unknown members at every format, refused as any
  unknown member is, naming it (section 4). `"format": 2` is a newer
  format, refused by name (section 5), so a file a build before printed
  at format 2 reads once its `format` is taken out.
- **Every kind's newest format is 1,** and each reader's own test table
  of moves is format 2, the mechanism for a later move. The settings
  stored and sent are their families', and no version moves.
- **Older builds:** a build that predates formats refuses `format` as an
  unknown key or member. Nothing this release writes names it, and its
  release notes say that a file naming `format = 1` is refused by a
  build before it.
- **The first move** of a format comes after temper's first release
  (section 3), with the change that needs it: its records, their named
  code and the new format's fixtures, in one landing.
