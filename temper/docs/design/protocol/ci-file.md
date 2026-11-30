# `.temper/ci.toml`, a repository's gates and tiers

Provisional, 2026-11-30, from `../draft/temper-dir-settings.md`, sections
3, 4.1, 6 and 8 (`../draft/temper-dir-settings.execution.md`, S1). What a repository's `.temper/ci.toml` says: which of its own CI
workflows temper runs as its test gates and its tiers after landing, how
it reads their reports, and how often and how long it tries them. Its
form is read here, and the checks it adds to the judgement of `.temper/`
(`temper-dir.md`, 8) are section 5's. How the forge keeps the file as a
repository's own revision, guards a change of it and runs a repository's
gates and tiers by it is `../domain/forge/temper-dir.md`, sections 3.1,
4 and 5, and `../domain/landing-settings.md`, 1.4.

## 1. In one page

- **What it holds** (2): kind 5's entry for its repository, its gates
  and its tiers, and the members of kind 4 that say how each is tried,
  for its own gates and tiers alone. No other setting moves into it.
- **A gate and a tier** (3, 4) take kind 5's members in kind 5's names
  and forms, and `gate_retries`, `gate_timeout_ms` and `tier_retries` in
  kind 4's. A member left out takes its default, never a setting's
  value; one of kind 4's left out takes the project's.
- **In order:** gates and tiers are arrays kept in the file's order,
  since proofs and trains name a gate by its position.
- **Each repository's own** (`temper-dir.md`, 6): read from the
  repository whose workflows it names, at that repository's landing
  branch, judged in every repository, the home or not.
- **The checks** (5): its form and format, then kind 5's and kind 4's
  checks of each gate and tier, then that each workflow is in the tree,
  that each tier's branch exists, and that an owner can sign a change of
  it; each fault `FILE:LINE: why`.
- **Written out** (6): a repository's gates and tiers write out as a file
  that reads back to them, for Ask temper to propose.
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
  the repository runs no gate and no tier, whatever kind 5 holds for it.
- **An unknown key is a fault,** at any depth, naming its line, as in
  `ways.toml` (`temper-dir.md`, 3.1): ``.temper/ci.toml:9: unknown key
  `retries` ``. A key a later design adds reads from the build that adds
  it, and an older build refuses it (`configuration/file-formats.md`, 4).
- **A value of another type** is a fault naming its key and what it must
  be: ``.temper/ci.toml:7: `blocking`: true or false``.
- **A key a gate or tier needs and lacks** is a fault at its table's
  header line: ``.temper/ci.toml:4: `[[gates]]` has no `workflow` ``.

## 3. A gate

Kind 5's gate (`../domain/landing-settings.md`, 1.1;
`configuration/engine.md`, section 2) and kind 4's members that try it
(`configuration/engine.md`, section 3):

| Key | Its value | Absent |
|---|---|---|
| `name` | text: letters, digits, `-` and `_`, its status context's last segment | a fault |
| `workflow` | text: a workflow's file name, as `gate.yml` | a fault |
| `blocking` | true or false | a fault |
| `ignored` | an array of texts, each a path whose changes the gate's key leaves out | none |
| `base` | true or false: the gate reads the base | false |
| `report` | a table: `artifact`, text; `format`, `"junit"` or `"lines"`; and, each optional, `fuzzy`, `matched` and `rest`, texts | none |
| `gate_retries` | a whole number from 0 to 255: how many times a runner's fault is dispatched again per key | kind 4's |
| `gate_timeout_ms` | a whole number from 60,000 to 86,400,000: how long its run may be in flight before it holds its landing | kind 4's |

## 4. A tier

Kind 5's tier (`../domain/after-landing-runs.md`, section 1;
`configuration/engine.md`, section 2) and kind 4's member that tries it:

| Key | Its value | Absent |
|---|---|---|
| `name` | text, as a gate's | a fault |
| `workflow` | text, as a gate's | a fault |
| `artifact` | text: the artifact its run uploads | a fault |
| `format` | `"junit"` or `"lines"` | a fault |
| `ignored` | as a gate's | none |
| `branch` | text: a branch of the repository by its name on the forge, or `"goal"`, the goals' own branches | the repository's landing branch |
| `span_ms` | a whole number of milliseconds, the least time between two of its runs' starts on one branch; 0 is none | none |
| `description` | text: what the tier checks, 1 to 120 bytes of UTF-8 with no control character | none |
| `tier_retries` | a whole number from 0 to 255 | kind 4's |

## 5. What the judgement adds

The file's checks join the judgement of `.temper/` (`temper-dir.md`, 8)
wherever the tree holds `ci.toml`, in this order, each fault
`FILE:LINE: why`:

1. **Its form and format** (2 to 4; `temper-dir.md`, 7). A format the
   build doesn't read, or a form that doesn't read, judges nothing
   further.
2. **Kind 5's and kind 4's checks** of each gate and tier, in the file's
   order, as a value of either kind is judged when proposed
   (`../domain/landing-settings.md`, 1.1), with the deployment's bounds:
   the counts (`forge.gates`, `forge.tiers.tiers`), names unique across
   the repository's gates and tiers, the workflow's and the paths' forms,
   the report's artifact and labels, the description, the branch's bound
   and `gate_timeout_ms`'s range. A fault is at the line of the gate's or
   tier's table, its words the field and the rule kind 5's or kind 4's
   refusal names: ``.temper/ci.toml:12: gates.name: given twice``. The
   settings carrier's bound on a whole kind 5 value is no check of the
   file's.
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
5. **An owner can sign** a change of it (`../domain/forge/temper-dir.md`,
   5): where none can, the file is refused whole, at no line:
   ``.temper/ci.toml: the playground's forge has no accounts, so no owner
   can sign a change of it; its gates and tiers stay the project's
   settings``, or ``.temper/ci.toml: no owner of the project has an
   account on forge HOST, so no owner can sign a change of it; its gates
   and tiers stay the project's settings``.

Checks 3 and 4 are the forge's reads at the judged tree (`temper-dir.md`,
8): the workflow directory's listing at its commit, and each branch a
tier names, read as the judgement's other reads are, whole or no read.

## 6. One reader, and written out

- **One reader** in `temper-protocol-temper-dir` reads the text to the
  file's gates and tiers in order, each with its line, for every caller:
  the judgement, the forge's start (`../domain/landing-settings.md`,
  1.4) and the clients' file-held rows. The forge turns what it read
  into kind 5's entry for the repository and the tries that override
  kind 4's, and judges them (5, 2).
- **Written out:** a repository's gates and tiers and the tries a file
  would set write out as a file with no `format`, a `[[gates]]` table per
  gate and a `[[tiers]]` table per tier in order, each key of 3 and 4 in
  the tables' order, a member at its default left out and `report` an
  inline table. What is written reads back to the same gates, tiers and
  tries. Ask temper proposes a repository's file from its kind 5 entry
  so (`../domain/landing-settings.md`, 1.4).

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
- **No setting moves:** kinds 4 and 5 keep every member, and a
  repository without the file runs by them as before.

## 9. Testing

Focused, in the reader's crate, with fuzzy where it says; the checks of
section 5 that need the deployment's bounds, the tree and the forge are
the forge's (`../domain/forge/temper-dir.md`, 7).

- **Every form fault** of section 2: a table of texts, each with its
  words and line.
- **The fixture** of 7 reads to its pinned values.
- **Written out and read back:** fixed cases, and fuzzy: any gates and
  tiers within the bounds write out to a text that reads back to them.

## 10. Later

- **Kind 5 and kind 4's tries leave the store** once every deployment
  temper reads from carries its files (`../draft/temper-dir-settings.md`,
  section 9). The draft's other files are designed where each belongs:
  `areas-file.md`; `way-file.md`, 6, for `combine`; and
  `../domain/agent/project-charters.md`, 3, for the triager's words.
