# A repository's `.temper/`

## Purpose

The files a project writes in its repositories to tell temper how its
work runs: its ways, charters, areas, landing and standing roles in its
home repository, and each repository's hooks and CI gates and tiers. It
is a published surface, so its documents are its contract. It serves
whoever writes a project's `.temper/`, and the forge, which reads and
judges it at a commit. Part of [the protocol layer](../README.md).

## Ideas

- **Method files and repository files.** `ways.toml`, `ways/`,
  `charters/`, `areas.toml`, `landing.toml` and `roles/` are the
  project's method, read from its home repository alone; `hooks/` and
  `ci.toml` are each repository's own. Anything else in `.temper/` is
  neither read nor judged.
- **A form per file:** TOML for the settings files and a way's file,
  Markdown with front matter for a charter, and the hooks' own subset of
  TOML for `hooks/config.toml`.
- **Formats:** each file names its `format`, absent 1; every shipped
  format keeps reading, and a newer one is refused naming the file, its
  format and the newest the binary reads.
- **One judgement:** the files of one commit and the deployment's
  charters in, the tree's faults out, each `FILE:LINE: why`, in a fixed
  order. The forge runs it for the home's revision and as a check before
  a change to `.temper/` lands; a revision that fails keeps the last good
  one in force.
- **One reader per file** for every caller, so the check before landing
  and the use after read alike.
- **Ways:** a way's file is a heading, a start and a few task recipes;
  `ways.toml` holds the defaults across ways and the offer. The stock
  ways (`land`, `change` and the rest) ship in temper's build, and the
  gallery's entries are files a project copies by `temper ctl way copy`.
- **Hooks, named by their moment:** `deliver`, `finish`, `pre-merge`,
  `merge`, `close`, `trial` and `warm` under `.temper/hooks/`. Present,
  a hook runs; missing, that moment has none. Each runs from its own
  branch's version, with no credential, bounded by `hooks/config.toml`
  under the deployment's ceiling.
- **Hooks as commands:** `pre-merge`, `merge` and `close` are run as
  jobs on a worker, given a directory and a request file, writing a
  result file, their exit code saying which.

## Invariants

- No setting names a hook or a path: a repository's files say it all.
- A repository with no `.temper/hooks/` runs no hook; the older
  `pre-pr`, merge and close settings are read by nothing.
- A symbolic link stands only at a hook's name, naming a file beside it.
- Names are jig's: 1 to 32 bytes of lowercase letters, digits and `-`,
  starting with a letter.
- A hook reaches no forge; only `warm` may use the network.
- Running work keeps the way it started with.

## Edges

- **The forge** reads `.temper/` at a commit, runs the judgement,
  guards changes to it and holds the last good revision
  ([the domains' map](../../domain/README.md)).
- **smith** runs `deliver` and `finish` in an agent's run, found by the
  conventions temper's charter names.
- **The worker** runs `pre-merge`, `merge`, `close`, `trial` and `warm`
  as jobs, reading `hooks/config.toml` with the shared reader.
- **Configuration** sets the deployment's ceilings, such as the hooks'
  longest time ([its map](../configuration/README.md)).
- **The client** offers the gallery and writes a project's files as a
  change for review ([its map](../../client/README.md)).

## Decisions

- Settings as files in the repository, not stored settings: a project's
  method is reviewed and landed as its code is.
- Every hook runs from its own branch's version: a change can edit any
  hook, so CI and the landing rules are what must hold.
- `hooks/config.toml` is a strict subset of TOML, read in the worker's
  own steps with no TOML library; any other form is refused, never
  misread.
- A format moves only when an older file can't be read as the newer;
  adding a key with a default never moves it.
- The stock is used only where a judgement shows `.temper/` absent,
  never because a forge's read failed.
- A hook link's target is judged where it runs, since the forges'
  listings give none.

## In the code

- `temper-protocol-temper-dir`: reading and judging `.temper/` at one
  commit (`judge`, `reading`), with the `ci`, `areas`, `landing`,
  `role` and `charter` readers.
- `temper-protocol-ways`: way files, `ways.toml`, the stock ways and the
  gallery.
- `temper-protocol-hooks`: the `hooks/config.toml` reader.
- `temper-protocol-reaches`: the classes and judgement behind
  `[reaches]`.
- This repository's own `.temper/` is a working example.

## Contracts

- [`temper-dir.md`](temper-dir.md): what temper reads and the judgement.
- [`way-file.md`](way-file.md), [`ways-toml.md`](ways-toml.md) and
  [`way-reader.md`](way-reader.md): ways.
- [`landing-file.md`](landing-file.md), [`role-file.md`](role-file.md),
  [`areas-file.md`](areas-file.md) and [`ci-file.md`](ci-file.md).
- [`hooks.md`](hooks.md) and [`tooling.md`](tooling.md): hooks and what
  they are given.

## Open questions

- A rule no person on a covered forge can meet holds every merge it
  covers, its own fix among them; today a rule is judged by form alone.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
