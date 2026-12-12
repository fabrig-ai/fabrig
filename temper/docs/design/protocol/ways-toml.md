# `ways.toml`'s defaults

Provisional, 2026-12-12, split from [way-file.md](way-file.md). What
`ways.toml` adds for the project's defaults across its ways and for
the chat's own recipe.

## 1. `ways.toml`'s defaults

`ways.toml` (`temper-dir.md`, 3.1) gains two tables at format 1:

- **`[defaults]`**, what every way takes where it says none
  (`../draft/ways.md`, 5.3):
  - `landing = { base = LANDING, held = LANDING }`, each as `way-file.md`, 4.3: for
    changes and branches into the repository's landing branch, and into
    a branch a task holds;
  - `gates = { base = [NAME, ...], held = [NAME, ...] }`, each NAME a
    recipe of `ways.toml`'s `[tasks]`;
  - `[defaults.reaches]`, a classes table as `way-file.md`, 5;
  - `[[defaults.sets]]`, at most 6, each `{ name, patterns, reaches }`:
    a name (`temper-dir.md`, 4), unique; 1 to 6 patterns of at most 80
    bytes, well formed (`../domain/forge/attention.md`, 6); and
    `reaches`, a class as `way-file.md`, 5's, which a choice touching
    the set takes at least, whatever its kind and its way, left out for
    a set that serves `[[defaults.rules]]` alone;
  - `[[defaults.rules]]`, at most 8, each `{ sets, unless_only, ci,
    up_to_date, gates, approvals }`: `sets` 1 to 6 names of
    `[[defaults.sets]]`; `unless_only` a boolean, left out `false`; and
    at least one of the rest, as `way-file.md`, 4.3 and `gates` as above. A rule adds
    what it says to every change touching one of its sets; with
    `unless_only = true`, to every change but one touching only its sets
    ("CI unless only documentation"), a form the floor's rules don't
    have (`../draft/ways.md`, 5.3);
  - `combine = { main = METHOD, other = METHOD }`, each METHOD `"merge"`
    or `"squash"`: the project's combine, how a train combines its
    members, `main` for the trains into a repository's landing branch and
    `other` for those into any other branch, the default a change's
    `share.combine` narrows (`way-file.md`, 4.5; `../domain/landing-share.md`, 4).
    Present, it holds the project's combine whole: a member it leaves
    out takes its default, `main` `"merge"` and `other` `"squash"`.
    Absent, the project's combine is those defaults, the stock's: kind
    4, which held it before, is retired and read by no one
    (`configuration/settings-kinds.md`, 1). Its members are
    judged by their names alone:
    ``.temper/ways.toml:9: `combine.main`: `merge` or `squash` ``; any
    other member is an unknown key (`temper-dir.md`, 3.1). It is read
    from the home's last good revision in each decision that makes a
    train's prepare request (`../domain/landing-prepare.md`, 1.2), never
    at a start, and the stock's defaults hold none
    (`../draft/archive/temper-dir-settings.md`, 3.2 and 4.3).
- **`[tasks]`**, at most 8 gate recipes, each an agent with `contract =
  "verdict"`, its `lens`, `advisory`, `freshness` and `doing` as a way's
  gate's (`way-file.md`, 3; `../domain/ways/doing.md`, 2), and no other
  member, its `agent` a charter's name and never composed in place,
  its models as `way-file.md`, 3.1's but `later`, as a change's gate's
  (`way-file.md`, 3.2), named as a way's tasks are. Only `[defaults]`
  names them.
- **The stock's defaults,** where `ways.toml` says none, or where the
  repository has none: `landing.base` CI and up to date, `landing.held`
  neither, no approval; `gates.base` the stock review, a recipe
  `{ executor = { agent = "reviewer" }, contract = "verdict", doing =
  "in review" }` named `review`, `gates.held` none; the stock classes
  (`../domain/forge/attention.md`, 6); no sets and no rules
  (`../draft/ways.md`, 5.3).

### 1.1 `[chat]`

The chat's recipe (`../draft/one-door.md`, 7): the agent `temper ctl
chat start` starts, holding a copy, whose exits are the project's ways
(`way-file.md`, 4.4; `../domain/copies/README.md`). It is no way: it has no file of its
own, no `start`, no `[reaches]` and no name a start can give.

- **Its members** are an agent recipe's (`way-file.md`, 3 and 3.1; its
  model a start's, `../domain/copies/README.md`, 6): `executor`,
  `contract`, `holds`, `conversation`, `wakes`, `budget` and `deadline`.
  `holds = ["copy"]` and `conversation = true` are required, and
  `contract` is `"report"` where written. Any other member of
  `way-file.md`, 3 is a fault naming it: ``.temper/ways.toml:9:
  `delegates`: the chat starts nothing; its exits are offers``; so are
  `tracked = true` and `priority`, since the chat is untracked.
- **Its charter** is a project charter file's in a project's
  `ways.toml`, judged as a way's agent's (`way-file.md`, 9): `[chat]`
  written with `agent = "chat"` needs `.temper/charters/chat.md`.
- **Left out,** the chat's recipe is the stock's (`way-file.md`, 8), in
  a project with its own `ways.toml` too, its charter `chat` then the
  project's `.temper/charters/chat.md` where its set holds one; where
  it holds none, the judgement says nothing and a `chat start` is
  refused, naming the file (`../domain/ways/README.md`, 2), since a
  project's ways never run the stock's words
  (`../draft/ways-charters.md`, 1) and a `ways.toml` written before
  `[chat]` existed must still judge as it did.

## 2. Later

None: what it leaves is [way-file.md](way-file.md)'s, section 12.
