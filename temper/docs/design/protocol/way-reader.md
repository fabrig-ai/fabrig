# A way's one reader

Provisional, 2026-12-12, split from [way-file.md](way-file.md). The one
reader for a way's file and `ways.toml`, the texts it reads from a
work's record, and the lines of a standing role's grant.

## 1. One reader

- **The values:** the reader gives a way's file as its recipes, each
  member as written or left out, and its `takes`; and `ways.toml` as its
  offer, its defaults per command, its `[defaults]` and `[tasks]`, and
  its `[chat]`, the stock's where left out. Leaving out
  stays leaving out: the layers fill it (`../domain/ways/README.md`, 3).
- **An exit's kind,** landing or delegate (`way-file.md`, 4.4), is the reader's to say,
  from a way's values, so that the judgement, the resolution, a chat's
  delivery and its reads tell them apart by one function.
- **Its callers:** the judgement (`temper-dir.md`, 8), the engine's
  resolution of a way at a repository revision
  (`../domain/ways/README.md`, 4), the stock ways (`way-file.md`, 8),
  and `temper ctl way copy` (`../client/ctl/ways.md`); for a role's
  grant (1.2), the engine's checks of a role's acts and the role file's
  reader (`role-file.md`, 5).
- **A revision's files always read:** the revision took them judged
  (`../domain/forge/temper-dir.md`, 3), so a file that doesn't read at
  resolution is the build's fault, logged naming the file, and the start
  is refused as the way not resolving.

### 1.1 Written for a work's record

The texts a work's recipes keep for temper (`../domain/ways/README.md`,
6), written by the resolution alone, every member present, and read
back by the same reader to the same values:

- **A classes table:** a `[reaches]` table (`way-file.md`, 5) written
  whole, each of the seven kinds at its class, then each narrow item in
  order. Its narrow items run to a table's bound of items, 20, not a
  way's 13, so that a record written from a table of 20 reads back
  whole. The table is the work's alone, never sent or stored as a
  project's classes.
- **A recipe's models,** for an agent recipe whose executor names any of
  `way-file.md`, 3.1's model keys, and for no other: TOML holding `model`, `effort` and
  `speed`, each `[[sub_agents]]` in order, then `[later]` with its own,
  each as the executor writes it and left out where it does, a
  `sub_agents` naming none as `sub_agents = []` (`way-file.md`, 3.1 and
  11). Names stay
  names: the text is resolved against the catalogue at each creation,
  never when it is written (`../domain/ways/README.md`, 3).
- **A recipe's word,** for an agent's or a person's recipe that
  declares `doing`, and for no other: TOML holding `doing` as the
  recipe writes it (`../domain/ways/doing.md`, 4).
- **A change text,** what a change of the work, or a branch's landing,
  takes from its recipe: TOML holding
  - `into`, as `way-file.md`, 4.1, and `questions`, the route: `"up"`, or a build
    before's `"none"` (`temper-dir.md`, 10);
  - `[producer]`, a change's alone, `{ charter, scope }` as a gate's
    below, its producer recipe's charter, then that recipe's `model`,
    `effort`, `speed` and `[[producer.sub_agents]]`, as a recipe's
    models above, where its executor names them, and `doing`, its
    producer recipe's word, where that recipe declares one; a handed
    change instead holds `handed = true`, read as false where left out;
  - `landing`, as `way-file.md`, 4.3, `ci`, `up_to_date` and `approvals` each written;
  - `[[gates]]`, each `{ from, name, charter, scope, path_only,
    advisory, freshness, lens, max_verdicts, doing }` (the limit only
    where set, as `way-file.md`, section 3):
    `from` `"way"` or `"defaults"`, so a way's gate and a default's of
    one name are two; `name` its recipe's; `charter` the charter's name,
    and `scope` `"project"`, a charter of the work's set, `"deployment"`,
    the deployment's charter, or `"composed"`, the set's charter composed
    for the way and this recipe (`../domain/ways/README.md`, 5);
    `path_only = true`, written only where true and read as false where
    left out, for a default's gate that only a rule below adds: it runs
    only where a rule naming it covers the change. A default's gate the
    landing's `gates` name and a rule names too is one gate, not
    `path_only`. `path_only` on a gate from `"way"`, or on one no rule
    names, is a fault;
    `advisory = true`, written only where true and read as false where
    left out; `freshness`, `"exact"` or `"clean"`, always written (absent
    reads as `"exact"`); `lens`, if set, a TOML string preserving its
    bytes. `doing`, its gate recipe's word, written only where that
    recipe declares one and read as none where left out.
    Each entry also holds its recipe's `model`,
    `effort`, `speed` and `sub_agents`, as the producer's, where its
    executor names them; `later` in either is a fault;
  - `[[rules]]`, each a default rule with its sets' patterns written in:
    `{ patterns, unless_only, ci, up_to_date, approvals, gates }`, its
    `gates` the names of `[[gates]]` entries from `"defaults"`, and
    `unless_only = true` written only where true and read as false where
    left out;
  - `priority`, a change's alone, its own place in its queue: the
    start's `--priority` where the change is the work's start recipe,
    else its recipe's (`../domain/ways/README.md`, 3); written only
    where one is set, and read as none where left out;
  - `[share]`, as `way-file.md`, 4.5, written only where the recipe has one, each
    member only where the recipe writes it, `alone` only where true;
    read as no share where left out;
  - `catch_up`, a branch's alone, as `way-file.md`, 4.2, written only where it is
    `"after-each-landing"`, and read as `"when-needed"` where left out;
    a change's text never holds it.
- **Kept reading** as format 1's files are (`temper-dir.md`, 7): a
  record written by one build is read by every later one.

### 1.2 A role's grant

A standing role's grant (`../domain/ways/README.md`, 10) is lines of
its spec's words, read by the same reader wherever they stand there,
each a whole line from its first byte:

- **`Ways: NAME, NAME`:** 1 to 16 ways' names (`temper-dir.md`, 4),
  none twice, separated by commas, the spaces around each name ignored.
- **`May set: VALUE, ...`** and **`May tighten: VALUE, ...`:** each 1 to
  8 of `ci`, `up_to_date`, `approvals`, `llm`, `producer`, `priority`
  and `deadline`, separated as `Ways:`'s are; `May tighten:` names only
  `ci`, `up_to_date` and `approvals`; no value twice, in one line or
  across both; `questions` is read and ignored (`temper-dir.md`, 10).
- **Each line at most once.** Words with no `Ways:` line hold no grant,
  and a `May` line without one is a fault.
- **A fault** names the line by its number in the words, from 1, and
  why, as `way-file.md`, 9's do: ``line 6: `May tighten:` names `llm`, which only `May
  set:` gives``.
- **Laid down** from the role's file (`role-file.md`, 5) after the
  words and a blank line: `Ways:`, then `May set:` and `May
  tighten:` where each names any, in that order, names in the order
  given, joined by a comma and a space, each line ending in a line feed;
  read back to the same values.
- **Kept reading:** every later build reads these lines; a value a later
  design adds is a fault to a build before it, which refuses the role's
  starts naming the line.

### 1.3 Its names

- **One table of the names the reader takes,** from
  `../draft/ways-recipes.md`, 5: for each place, a way's file and its
  `takes`, a recipe,
  an agent's executor and its sub-agents and `later`, a change, a
  branch, a `landing` and its approvals, a `share`, `[reaches]` and its narrow
  items, `ways.toml`, its `default`, `[defaults]`, a default set and
  rule, `[tasks]` and `[chat]`, and a role's grant's lines and values (1.2), a row
  a name: the executors it is for, its values and bound, what leaving it
  out means, a line on what it does, and who else sets the value, by the
  layers (`../domain/ways/README.md`, 3), its text documentation
  (`documentation.md`, 2.3).
- **The reader takes a name only through it:** wherever it refuses an
  unknown key or value, it refuses one the table lacks for that place, in
  the same words, so a name the reader takes is a row. Every fault, its
  words and its order stay as `way-file.md`, 9 gives them. A member
  `way-file.md`, 3.2 names as a
  later build's keeps its own refusal and is no row until a build reads
  it.
- **Rendered** as the reference page `way-file` (`documentation.md`, 8),
  from which a chat writes a way (`way-gallery.md`, 3).

## 2. Later

None: what it leaves is [way-file.md](way-file.md)'s, section 12.
