# Findings in `temper ctl`

Provisional, 2026-11-19, from `../../draft/after-landing-repairs.md`,
section 6, and `../../domain/findings.md`, section 9. A person or their
scripts read a project's findings, one finding whole, and the reds after
landing blamed on a goal (`../../domain/red-findings.md`, section 10).
The tools are records of the one table (`tools.md`, section 1), reads
with no key, their text and JSON as `results.md` says. The finding acts,
`finding file`, `hand`, `route`, `backlog` and `drop`, are `tools-acts.md`,
section 1's; `finding escalate` and `finding repair --answered` are
section 5's.

## 1. In one page

| Tool | What it answers | jig's |
|---|---|---|
| `finding list --project PROJECT [--state new\|routed\|claimed\|backlog\|dropped] [--mine] [--goal TASK \| --milestone TASK]` | the project's areas and triager, then its findings newest first, a line each; with a filter, those it keeps (2) | the forge's subject `findings`, read once (`../forge/records.md`) |
| `finding show FINDING` | one finding whole, its blame and its clearing among it (3) | the forge's read `Finding` |
| `goal show TASK` | a goal: its task's document, as `task show` prints it, then its reds after landing (4) | `task{n}`, and the forge's subject `findings` filtered by the goal, read once |

The group `goal`'s line: "Goals: start one from a project template, or
read one and its reds after landing".

## 2. `finding list`

- **Its filters:** `--state` and `--mine` are the subject's `triage`
  filter, a state and the reader's alone (`../../domain/areas.md`,
  sections 4 and 5); `--goal TASK` and `--milestone TASK` its `goal`
  and `milestone` filters, the findings blamed on that goal or on a goal
  of that milestone, in every state, cleared or not
  (`../../domain/red-findings.md`, section 10). `--goal` and
  `--milestone` take neither each other nor `--state` or `--mine`: a
  usage error, exit 1, naming the flags.
- **Its text:** the project's areas, a line each, `NAME owner OWNER,
  held by HOLDER: WORDS`, `NAME no owner: WORDS` for an area with none,
  whose findings fall to the triager (`../../domain/areas.md`, section
  4), headed, where the document has `areas_from`, by
  `areas from .temper/areas.toml at COMMIT12` (`../forge/records.md`,
  7), and its triager's line, then its findings
  newest first, a line each: `P/N`, state, kind, severity, area or `-`,
  holder, its holding's state, title, ` · ` between them, the state
  `unheard`, `blocked`, `owed`, `deferred until WHAT` (`the answer to
  question Q`, `task T ends` or `Unix-epoch ns AT`), `settled`, `delivery
  unknown` for a finding an earlier build filed, or `-` where no task
  holds it (`../../domain/finding-holdings.md`, 9); a cleared finding's line then
  ends ` · cleared by TIER run N`, and an uncleared one whose tier is no
  longer run (`../../domain/after-landing-runs.md`, section 1)
  ` · tier TIER, no longer run`. `[cut]` follows where the document
  was cut.
- **Its JSON,** the record `findings`: as before, each row with its
  `goal` and `reason`, null where it has none, `cleared`, `{tier,
  run, at}` or null, and `no_longer_run`, the tier's name or null; each
  area's `owner` null where it has none, and `areas_from`, `{number,
  commit}` or null; each row's `delivery`, after its `holder`, null
  where no task holds it, `{"state":"unknown"}`, or `{state, task,
  generation, since, raised}`, `state` one of `unheard`, `blocked`,
  `owed`, `deferred` and `settled`, `owed` adding `attempt` and `at`,
  `deferred` adding `until`, `{answer}`, `{task}` or `{at}`, and
  `words`.

## 3. `finding show`

- **Its text:** its line, its filer, when; then, where a task holds it,
  `holding: task T, generation G, ` and its state: `unheard since AT`
  or `blocked since AT`, either ending `, raised to the project's
  owners` once raised, `owed: heard by attempt A at AT`, `deferred until
  WHAT, because WORDS`, or `settled`; `holding: delivery unknown` for a
  finding an earlier build filed; none where no task holds it
  (`../../domain/finding-holdings.md`, 9); then the last hand-off's why,
  its goal and a drop's reason, as before; then, where it has a blame,
  `blame: STRENGTH`, `owned`, `suspected` or `none`, and a line for each
  landing it names, oldest first, indented two spaces: `landing COMMIT:
  `, the commit's first twelve hex digits, then each goal, `goal G`,
  then ` in milestone M` and `, person P` where it has them, `; `
  between goals, or `no goal`; then, where cleared, `cleared: TIER run N
  at TIME`, UTC to the minute, or, where its tier is no longer run,
  `tier TIER, no longer run`; then its proof and what proves it
  (`../../domain/finding-proofs.md`): `proof: PROOF`, with `, because
  WHY` where a why is kept; where it has a claim, `claim: #N by change T,
  pull request #M` (`, no pull request` with none), then `, on BRANCH`
  or `, integrated at COMMIT at TIME`, COMMIT its first twelve hex
  digits, and, where it names one, a line `test: OWNER/NAME TEST`;
  where a person is asked, `asked: party P since TIME` or `asked: the
  project's owners since TIME`, with `, raised to the project's owners`
  once raised and `, because WHY` where the ask keeps one; where
  proved, `proved: by SOURCE run N, test TEST, at TIME`, `proved: by K
  trials at COMMIT, CPU S s, at TIME` or `proved: by party P at TIME`;
  for a flake with a rate, `rate: F failed of O runs`, with `, frozen`
  once frozen, and with trials, `trials: P of C passed`, then ` at
  COMMIT` once pinned, `, CPU S s`, and the last failed trial's log
  below it, each line indented two spaces;
  then its body; then, where the read carries one, a blank line and its
  outlook's lines, as the forge composes them for its holder
  (`../../domain/red-findings.md`, section 4, *Read by its holder*).

  ```
  blame: owned
    landing 1a2b3c4d5e6f: goal 820 in milestone 812, person 4
  cleared: nightly run 412 at 2026-11-19T09:40Z
  ```

- **Its JSON,** the record `finding`: as before, its row's `delivery`
  as `finding list --json` prints it, with `blame`,
  `{strength, landings: [{commit, goals: [{goal, milestone, person}]}]}`
  or null, `commit` its whole hex, its row's `cleared`, and `outlook`,
  its lines as one string, or null where the read carries none; and its
  row's `proof` and `proof_why`, `claim`, `{number, change, pull,
  integrated, test}`, `ask`, `{claim, asked, since, raised, why}`, and
  `proved`, `{claim, at, evidence}`, `evidence` one of `{run: {source,
  run, test}}`, `{trials: {count, commit, cpu_ms}}` and `{person:
  {party}}`, each null where it has none.

## 4. `goal show`

- **What it prints:** the task's document as `task show TASK` prints
  it (`tools-reads.md`, section 1), then `reds after landing:` and the
  findings blamed on it, the uncleared first, each group newest first,
  a line each, indented two spaces: `P/N TITLE · WHERE`, WHERE where it
  stands in `../../domain/red-findings.md`, section 10's words, from the
  client domain's `findings::stands`; with none, `reds after landing:
  none` on one line; `[cut]` last where the document was cut.

  ```
  reds after landing:
    2/14 3 tests fail in nightly since S7 landed · being repaired by goal 830
    2/9 1 test fails in nightly since S7 landed · cleared by nightly run 412
  ```

- **What it reads:** the task's document, then, in its project, the
  forge's subject `findings` with the filter `goal`, TASK, read once as
  `finding list` reads it: watched, its first delivery printed, then
  unwatched. A task that is not a goal has no reds and prints `none`.
  It is not a watched read: `--since` and `--until` are usage errors
  (`tools-waiting.md`, section 1).
- **Its JSON,** the record `goal_show`: `task`, as `task show --json`
  prints it; `reds`, the rows in the text's order, each as `finding
  list --json` prints a row less its `delivery`, with `stands`, `{kind, goal, reason, tier,
  run}`, `kind` one of `cleared`, `waiting`, `repairing`, `backlog` or
  `dropped` and the rest present where its kind has them; and `cut`.

## 5. `finding escalate` and `finding repair --answered`

Acts, with a key, as `tools-acts.md`, section 1's finding acts are,
each sending `TriageFinding` with its act (`../forge/records.md`,
section 7):

- **`finding escalate FINDING... --question TEXT --choice TEXT
  --choice TEXT [--choice TEXT]... [--context TEXT] --noun TEXT
  [--phrase TEXT] [--repair N] --because class|decision --key KEY`:**
  an escalation of the findings, FINDING as `P/N`, all of one project,
  1 to 16 (`../../domain/escalations.md`, section 2): the choices in
  their order, the recommended first; `--repair N` the choice, from 1,
  that starts a repair. Each member's bound is refused before sending,
  a usage error, exit 1, naming the flag. It prints `escalation E made
  for P/N, P/M`.
- **`finding repair FINDING... TEXT [--answered E] --key KEY`:** as
  before, `--answered E` naming the escalation whose answer chose the
  repair (`../../domain/red-repairs.md`, 4.1).
- **A refusal** prints its words, exit 2, as the other acts' do.

## 6. Its tests

In the tools' step harness (`temper/crates/temper-client-tools`), from
fixtures, each failing first: each tool parses and prints back, its
help's golden files and its group's reference page
(`temper/docs/help/reference/`); `finding escalate` sending its members
and printing the escalation, refused past each bound before sending;
`finding repair --answered` sending the escalation; `finding show`
printing an outlook after the body and its JSON's `outlook`; `finding list --goal` and
`--milestone` sending the subject with that filter, refused with each
other, `--state` or `--mine`; a cleared row's ending; `finding show`
printing an owned blame naming its goal, milestone and person, a
suspected one of two landings, one with no goal, and none; `goal show`
printing the document, then its reds uncleared first, each of the five
places a red stands, `none` and `[cut]`; and their JSON. The engine's
side is the root's world's (`../../domain/red-findings.md`, section 11).

## 7. Open questions

- **A goal's reds in one state,** `--goal` with `--state`. Default:
  refused; a goal's reds are few, and `goal show` says where each
  stands.
