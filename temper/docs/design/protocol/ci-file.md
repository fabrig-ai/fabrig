# `.temper/ci.toml`, a repository's gates and tiers

Provisional, 2026-11-30, from `../draft/archive/temper-dir-settings.md`, sections
3, 4.1, 6 and 8 (`../draft/archive/temper-dir-settings.execution.md`, S1). What a repository's `.temper/ci.toml` says: which of its own CI
workflows temper runs as its test gates and its tiers after landing, how
it reads their reports, and how often and how long it tries them. Its
form is read here, and the checks it adds to the judgement of `.temper/`
(`temper-dir.md`, 8) are section 5's. How the forge keeps the file as a
repository's own revision, guards a change of it and runs a repository's
gates and tiers by it is `../domain/forge/temper-dir.md`, sections 3.1,
4 and 5, and `../domain/landing-settings.md`, 1.4.

## 1. In one page

- **What it holds** (2): its repository's gates and tiers, and the
  members of the project's landing that say how each is tried, for its
  own gates and tiers alone. A repository with no file has no gates or
  tiers (`../domain/landing-settings.md`, 1.4).
- **A gate and a tier** (3, 4) take the members kind 5 held, in its
  names and forms, and `gate_retries`, `gate_timeout_ms` and
  `tier_retries` in `[landing]`'s (`landing-file.md`, 4). A member left
  out takes its default; a try left out takes the project's.
- **In order:** gates and tiers are arrays kept in the file's order,
  since proofs and trains name a gate by its position.
- **Each repository's own** (`temper-dir.md`, 6): read from the
  repository whose workflows it names, at that repository's landing
  branch, judged in every repository, the home or not.
- **The checks** (5): its form and format, then each gate's and tier's
  checks, then that each workflow is in the tree,
  that each tier's branch exists, and that an owner can sign a change of
  it; each fault `FILE:LINE: why`.
- **One reader** (6) for every caller; nothing writes the file out.
- **Format 1** (7); no stored value or setting moves (8).

## 2. The file

TOML, read by `skein-toml` (`skein/docs/design/data/toml.md`), at most
65,536 bytes, at `.temper/ci.toml` alone, a regular file
(`temper-dir.md`, 2). Its keys at format 1:

| Key | Its value | Absent |
|---|---|---|
| `format` | a whole number from 1 (`temper-dir.md`, 7) | 1 |
| `gates` | an array of tables, each a gate (3) | no gates |
| `tiers` | an array of tables, each a tier (4) | no tiers |

- **A file with neither** holds its repository's gates and tiers as none:
  the repository runs no gate and no tier.
- **An unknown key is a fault,** at any depth, naming its line, as in
  `ways.toml` (`temper-dir.md`, 3.1): ``.temper/ci.toml:9: unknown key
  `retries` ``. A key a later design adds reads from the build that adds
  it, and an older build refuses it (`configuration/file-formats.md`, 4).
- **A value of another type** is a fault naming its key and what it must
  be: ``.temper/ci.toml:7: `blocking`: true or false``.
- **A key a gate or tier needs and lacks** is a fault at its table's
  header line: ``.temper/ci.toml:4: `[[gates]]` has no `workflow` ``.

## 3. A gate

The gate kind 5 held (`../domain/landing-settings.md`, 1.1;
`configuration/engine.md`, section 2) and the landing's members that try it
(`configuration/engine.md`, section 3):

| Key | Its value | Absent |
|---|---|---|
| `name` | text: letters, digits, `-` and `_`, its status context's last segment | a fault |
| `workflow` | text: a workflow's file name, as `gate.yml` | a fault |
| `blocking` | true or false | a fault |
| `ignored` | an array of texts, each a path whose changes the gate's key leaves out | none |
| `base` | true or false: the gate reads the base | false |
| `report` | a table: `artifact`, text; `format`, `"junit"` or `"lines"`; and, each optional, `fuzzy`, `matched` and `rest`, texts | none |
| `gate_retries` | a whole number from 0 to 255: how many times a runner's fault is dispatched again per key | the project's (`../domain/landing-settings.md`, 1.4) |
| `gate_timeout_ms` | a whole number from 60,000 to 86,400,000: how long its run may be in flight before it holds its landing | the project's |

## 4. A tier

The tier kind 5 held (`../domain/after-landing-runs.md`, section 1;
`configuration/engine.md`, section 2) and the landing's member that tries it:

| Key | Its value | Absent |
|---|---|---|
| `name` | text, as a gate's | a fault |
| `workflow` | text, as a gate's | a fault |
| `artifact` | text: the artifact its run uploads | a fault |
| `format` | `"junit"` or `"lines"` | a fault |
| `results` | text: a second artifact its run uploads, one JUnit file of every case the run ran or skipped (`../domain/after-landing-runs.md`, 1 and 3, *Its results*), held to `artifact`'s form | none: its report, where JUnit, is its results' source |
| `ignored` | as a gate's | none |
| `branch` | text: a branch of the repository by its name on the forge, or `"goal"`, the goals' own branches | the repository's landing branch |
| `span_ms` | a whole number of milliseconds, the least time between two of its runs' starts on one branch; 0 is none | none |
| `description` | text: what the tier checks, 1 to 120 bytes of UTF-8 with no control character | none |
| `tier_retries` | a whole number from 0 to 255 | the project's |

## 5. What the judgement adds

The file's checks join the judgement of `.temper/` (`temper-dir.md`, 8)
wherever the tree holds `ci.toml`, in this order, each fault
`FILE:LINE: why`:

1. **Its form and format** (2 to 4; `temper-dir.md`, 7). A format the
   build doesn't read, or a form that doesn't read, judges nothing
   further.
2. **Each gate's and tier's checks,** in the file's
   order (`../domain/landing-settings.md`, 1.1, *Judged in the files*),
   with the deployment's bounds:
   the counts (`forge.gates`, `forge.tiers.tiers`), names unique across
   the repository's gates and tiers, the workflow's and the paths' forms,
   the report's artifact and labels, a tier's results' artifact, as its
   report's artifact is checked, the description, the branch's bound
   and `gate_timeout_ms`'s range. A fault is at the line of the gate's or
   tier's table, its words the field and the rule it breaks:
   ``.temper/ci.toml:12: gates.name: given twice``.
3. **Each `workflow` in the tree:** a regular file of that name in the
   forge's workflow directory at the judged commit, the one the forge's
   CI workflows are read from (`../domain/forge/adoption.md`, 11):
   `.github/workflows` on GitHub; on Forgejo `.forgejo/workflows`, and
   `.github/workflows` where that is absent. ``.temper/ci.toml:5:
   `workflow` names `gate.yml`, and .forgejo/workflows/gate.yml is
   missing``.
4. **Each tier's `branch`** a branch the repository has when the tree is
   judged, or `goal`, or left out: ``.temper/ci.toml:20: `branch` names
   `release`, which this repository doesn't have``.

No check asks whether an owner has an account on the repository's forge:
an owner signs a change of the file in temper wherever none has one
(`../domain/forge/temper-dir.md`, 5.1), so a tree is judged the same on
every forge, the playground's included.

Checks 3 and 4 are the forge's reads at the judged tree (`temper-dir.md`,
8): the workflow directory's listing at its commit, and each branch a
tier names, read as the judgement's other reads are, whole or no read.

## 6. One reader

- **One reader** in `temper-protocol-temper-dir` reads the text to the
  file's gates and tiers in order, each with its line, for every caller:
  the judgement, the forge's start (`../domain/landing-settings.md`,
  1.4) and the clients' file-held rows. The forge takes what it read as
  the repository's gates and tiers, with the tries that override
  `[landing]`'s, and judges them (5, 2).
- **Nothing writes it out:** a repository's file is written by its
  people, or by a chat in the project's copy, and landed as a change of
  that repository's (`../domain/landing-settings.md`, 1.4, *Changing is
  a landing*).

## 7. Formats

- **Format 1** is the form of sections 2 to 4, the newest; the rule is
  `configuration/file-formats.md`'s, whole (`temper-dir.md`, 7).
- **Frozen fixture:** `temper/crates/temper-protocol-temper-dir/formats/ci/1/`
  holds a `.temper/ci.toml` at format 1 naming no `format`, with two
  gates, one with a report and both tries, and two tiers, one following
  `goal` and one with a span and a description. Its reader's test reads
  it to the gates, tiers and tries it holds, pinned.

## 8. Upgrades

- **A new file:** a build before this design neither reads nor judges
  `ci.toml` (`temper-dir.md`, 1), so a file landed before the redeploy
  that carries this design changes nothing until a start of that build.
- **A tier's `results`** (2026-12-12) reads from the build that adds it,
  and an older build refuses it as an unknown key (2), so a repository
  names it only once its deployment runs that build: fabrig's own
  `.temper/ci.toml` gains it after dev.fabrig.ai does
  (`tools/tiers/results.md`, 4). The format stays 1, and the frozen
  fixture of 7 stays as it is: a file naming no `results` reads as
  before.
- **No setting moves:** kind 5 is retired, a stored value of it read
  by no one, and a repository without the file has no gates or tiers
  (`configuration/settings-kinds.md`, 1; `../domain/landing-settings.md`,
  1.4).

## 9. Testing

Focused, in the reader's crate, with fuzzy where it says; the checks of
section 5 that need the deployment's bounds, the tree and the forge are
the forge's (`../domain/forge/temper-dir.md`, 7).

- **Every form fault** of section 2: a table of texts, each with its
  words and line.
- **The fixture** of 7 reads to its pinned values.
- **Any value reads:** fuzzy, any gates and tiers within the bounds,
  given as a text built from them, read to them.

## 10. Later

- **The draft's other files** are designed where each belongs
  (`../draft/archive/temper-dir-settings.md`, section 9):
  `areas-file.md`; `ways-toml.md`, 1, for `combine`; and
  `../domain/agent/project-charters.md`, 3, for the triager's words.
