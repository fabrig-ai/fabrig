# A landing's settings

How a project's landing is set: its way and its repositories' gates and
tiers, the files that hold them in a repository's `.temper/` (1.4 and
1.5), once temper's settings kinds 4 and 5, now retired
(`../protocol/configuration/settings-kinds.md`, 1), and the operator's hold that
lets a deployment set them before anything lands. Moved out of
`landing.md`, section 13, on 2026-11-16, when the document's
`application.landing` became these kinds (`../draft/config.md`, 6.5;
`../protocol/configuration/moved.md`).

## 1. Settings

### 1.1 Kinds

Two kinds of temper's held a project's landing, and both are retired
(`../protocol/configuration/settings-kinds.md`, 1): no value of either
is read, and the forge refuses a new one. Their members are the files'
now: kind 4's are the home's `.temper/landing.toml`'s `[landing]` (1.5),
and kind 5's each repository's `.temper/ci.toml`'s gates and tiers
(1.4). The table and the members below say what each is:

| Kind | Scope | Numbers | Value |
|---|---|---|---|
| 4, a project's landing | each project | 1 | retired; once the members below |
| 5, a project's gates | each project | 1 | retired; once `repositories`, each one of the project's repositories at most once: the repository (its forge and id); `gates`, its test gates, each a name, the workflow's file, its ignored paths, whether it blocks, and whether it reads the base (`base`, no when absent), and its `report`, if any: an artifact and its format, and, each optional, a test name prefix (`fuzzy`) and the labels of the tests it matches and of the rest (`matched`, `rest`) (`landing-proof.md`, 2.3; `landing-search-by-test.md`, 2, *Its labels*), each proving the trains into its main (`landing-proof.md`, 2.1); `tiers`, each a name, the workflow's file, its ignored paths, the artifact and its format, the branch it follows (`after-landing-runs.md`, section 1), its span and its description: a repository's `ci.toml` holds each (`../protocol/ci-file.md`) |

Kind 5 was a repository's gates, numbered by the repository's adoption
packed in 32 bits beside its forge's number. A repository's id is the
forge's own, 32 bits (skein's `forge/vocabulary.md`, 1.1), so it doesn't
pack, and kind 5 is the project's: one value holding each of its
repositories (2026-11-16).

A project's landing's members, kind 4's once and `[landing]`'s now
(`../protocol/landing-file.md`, 4), each with its default and the
section it serves:

| Member | Default | Serves |
|---|---|---|
| `by`: `queue` or `turn` | `queue` | `landing.md`, section 1 |
| `batch`: the most changes a landing into a repository's main forms with, from 1 to the deployment's `landing_members` | 1 | `landing.md`, 4.1, `landing-turn.md`, section 2 |
| `combine`: how a train combines its members (`landing-prepare.md`, 1.2), `merge` or `squash`, `main` for the trains into a repository's main and `other` for those into any other branch; a member's share may name its own, and the home's `ways.toml` `[defaults] combine` sets it, never `[landing]` (`landing-share.md`, 4; `../protocol/ways-toml.md`, 1) | `merge`; `squash` | `landing-prepare.md`, 1.2, and `landing-turn.md`, 1 |
| `prepare`, `key`: paths in the home, or none; `home_revision`; `prepare_timeout` | temper's own prepare and key | `landing-prepare.md`, 1.3, `landing-proof.md`, 1.1 |
| `landing_attempts`: how many of a goal closer's changes for one step may end cancelled or failed before it asks, 1 to 255 | 3 | `forge/branches-closer.md`, 1 |
| `flakes`: whether the project's checks can flake, `none` or `rerun N`, N from 0 to the deployment's `checkout.rerun_processes` | `rerun` at that figure | `forge/judgement.md`, 4 |
| `dependencies_join` | yes | `landing.md`, 4.1 |
| `pins`: each a downstream and an upstream repository; `pins_follow_main` | none; no | `landing.md`, 4.1, `landing-prepare.md`, 1.3 |
| `gate_retries`; `gate_timeout` | 2; one hour | `landing-proof.md`, 2.4; `landing-proof.md`, 2.1 |
| `wait`: `cleared` or `landed`, whether a change into a branch a tier follows lives to cleared or ends at landed | `cleared` | `after-landing.md`, section 6 |
| `tier_retries`; `verification_bound`; `suspects`: `bisect` or `tell_all`; `red_pauses` | 2; two hours; `bisect`; no | `after-landing-runs.md`, 2, `after-landing.md`, 5.2, 6, 7 |
| `findings`: on or off; `triager` and `chooser`, a task or a role; `tester_charter`; `areas`, each a repository and an area | off; the person's chat; the chat; none | `findings.md`, 2, 6, 8 |
| `repairs`: `repair_goals`, `repair_attempts` and `repair_deadline`; what a repair starts is its way's; refused without `wait: landed` | none; when set 2, 2, 24 hours | `red-repairs.md`, section 7 |
| `questions_on_forge` | off | `forge/issues.md`, 1 |
| `temper_dir_sign_off`: when on, a change into a landing branch touching `.temper/`, hooks included, also waits for one owner's approval on every forge, including the playground. The approval is asked for in Needs you or given by a linked owner on the forge | on | `forge/temper-dir.md`, 5 |
| `copy_idle_ask_seconds`: how long an agent's copy waits with no turn and no words before it asks its person once whether to keep it, whole seconds from 3,600 to 31,536,000 | 259,200 (the user, 2026-11-27) | `copies/README.md`, 5 |

- **Moved to the deployment's limits:** `hook_timeout_max_seconds`,
  the ceiling on a hook's time, and `live_copies_per_person`, the live
  copies one person may hold, are temper's limits
  `forge.hook_timeout_max_ms` and `forge.live_copies_per_person`, one
  figure for every project (`../protocol/configuration/limit-settings.md`,
  2.3; `../draft/project-as-code.md`, 4.1). `.temper/landing.toml`
  refuses either member, naming the limit, at `hook_timeout_max_seconds`
  with ``moved to the deployment's limit forge.hook_timeout_max_ms
  (temper-limits)``, and likewise for `live_copies_per_person`
  (`../protocol/landing-file.md`, 4). A departure stored in kind 4 before
  it retired reads empty with the rest of its value; the deployment's
  operators carry it to the limits by hand
  (`../protocol/configuration/limit-settings.md`, 2.3, *A stored
  departure is carried by hand*).
- **Gone:** `merge_job`, `close_job` and `check_timeout`, which a
  repository's `.temper/hooks/` and its `config.toml` replace
  (`../protocol/hooks.md`, section 5). `[landing]` names none: a file
  naming one is refused as an unknown key (`../protocol/landing-file.md`,
  2), and no reader, judge or page names them.
- **What is built:** `[landing]`'s `by`, `batch`,
  `landing_attempts`, `sign_off`, `flakes`,
  `gate_retries`, `gate_timeout`, `wait`, `tier_retries`,
  `verification_bound`, `repairs` and `copy_idle_ask_seconds`,
  `ways.toml`'s `combine`, and `ci.toml`'s gates and tiers
  whole. Each field keeps the form, bounds and default
  `../protocol/configuration/engine.md`'s `landing` gives it, where the
  document's `application.landing` held them. A start now refuses that
  member (`../protocol/configuration/moved.md`, section 3). The table's
  other members join `[landing]` as each is built
  (`../protocol/landing-file.md`, 10).
- **Taken at once, a train keeping its own** (`../draft/project-as-code.md`,
  7). The forge builds each project's landing from its home's
  `landing.toml` and its repositories' `ci.toml` as it
  restores its settings, and builds it again in the decision that
  takes a revision of a repository's `.temper/` (1.4 and 1.5); where
  neither file holds, the project lands by the stock's
  (`../protocol/configuration/stock-settings.md`, 1).
  Every reader takes the landing in force at its use, so nothing of a
  project's landing waits for a start, and no page says a restart is
  needed for it.
  - **What holds no work in flight acts at once:** `landing_attempts`,
    `flakes`, `verification_bound`, `suspects`, `red_pauses`,
    `findings` and its members, `repairs`, `questions_on_forge`,
    `copy_idle_ask_seconds` and `temper_dir_sign_off`, and a
    repository's tiers with their `tier_retries`: tiers go by name
    (`after-landing-runs.md`, section 1), so a tier's run in flight goes
    on under its name, its next run takes the new definition, and a
    tier the new list lacks ends as 1.4 says.
  - **A change keeps what it was registered with:** `by` and `wait` are
    read as a change is registered and kept to its end, as running work
    keeps its way (`ways/README.md`, 9); changes registered after take
    the new.
  - **The rest shapes a train and is read as one forms:** `batch`, and
    `prepare`, `key`, `pins` and `dependencies_join` as each is built,
    and the repository's gates with their tries and timeouts, which the
    landing keeps to its end (`landing-turn.md`, 2). Gates are
    positional in a landing's proofs (`landing-proof.md`, 2.1), so a
    landing never meets another list: the next landing into the
    repository's main forms with the list in force then.
  - **The home's `landing.toml`** (1.5): its `[landing]` is taken in
    the decision that takes the home's revision, each member at the time
    above; its rules are taken at once, as 1.5 has them. A start takes
    the revision the store holds.
  - **No restart is said for a landing:** nothing of a project's landing
    waits for a start, so no repository waits for one to take its
    `.temper/`. The forge's `restart` read and the "restart temper to
    take" lines on Deployment go, and `temper ctl status`, which printed
    only them, goes too. A stored file a start's bounds
    refused is said on its repository's rows (1.4); the next start
    under the same bounds refuses it too.
- **Judged in the files,** each fault naming its key and line: what a
  start checked of the document's member, a bound, a path's form, a
  gate's or a tier's name, `batch` past `landing_members`, `flakes`' N
  past the deployment's `checkout.rerun_processes`
  (`../protocol/landing-file.md`, 5; `../protocol/ci-file.md`). `turn`
  without the limits its prepare job needs
  (`../protocol/configuration/engine.md`, *Prepare under `turn`*) is
  judged by the start that takes the home's revision (1.5). A project
  with neither file lands by the stock's, the defaults above.
- **Named** in `[landing]` by the members' names above,
  `temper_dir_sign_off` as `sign_off`, `flakes` as `"none"` or
  `{ rerun = N }` (`../protocol/landing-file.md`, 4). The names
  `project-landing` and `project-gates`, which named kinds 4 and 5 in a
  settings file and a run's `settings`, `see` and `propose_settings`,
  are no form's now (`../protocol/configuration/settings-kinds.md`, 1).
- **Read by a branch's path** (`forge/change/branch-path.md`): the project's `by`,
  and each repository's gates and tiers with the branch each tier
  follows, as the forge holds them, so that a path draws "prepare",
  "prove" and "turn" under `turn` and a tier's stops where it has one.
- **`turn` is refused** for a project with a repository where temper
  cannot fast-forward main to a candidate (`landing-turn.md`, section 1: on GitHub, no
  `Always` bypass of a rule requiring a pull request, or a required
  merge queue; or an installation that cannot write statuses or
  dispatch workflows), naming the repository and the setting that
  would let it land.
- **A gate's name** is letters, digits, `-` and `_`, unique in its
  repository, and its status context's last segment.
- **The stock's deployment ceiling** admits what landings and tiers are
  granted (kinds 3, 4, 6, 7, 9, 12, 15, 16 and 17, and the forge's
  procedures `landing` and `tier`), since a project's ceiling may not
  pass the deployment's; each grant grows every row that carries
  authority, so none is added that a release at close can spare.

### 1.2 What adoption says

- **Under `turn`,** for each repository: its gates, each workflow
  checked to exist at the landing branch's tip and to name
  `workflow_dispatch` alone among its triggers, and, with a report, to
  declare `temper_tests`, or said otherwise in words; whether the forge marks a pull request merged once its base
  holds its head (Forgejo's "autodetect manual merge"), which lands a
  merged member's pull request (`landing.md`, section 10); where one of the project's
  trains squashes, whether the forge lets a pull request be recorded
  merged by hand (Forgejo's "allow manual merge"), which a squashed
  member's record needs (`landing-turn.md`, section 1); and whether the branch's rules
  admit the landing's pull request with the gates' statuses on the
  candidate.

### 1.3 Held by the operator

A deployment's operator may start its engine with every landing held,
so that the settings a landing reads can be set before anything lands
under the stock's. dev.fabrig.ai's redeploy that moves its landing into
kinds 4 and 5 does (`../draft/config.execution.md`, N5).

- **A file says it:** `landing-held` in the data directory, any content,
  read at each start. When it is there, the engine says once on stderr
  `landing held: <path>; remove it and restart to land`. For that whole
  run the forge holds every landing: no train forms, no queue merge is
  made and no landing task is made, into any branch. A goal's branch
  and the goal closer's land step are held too. Everything else runs:
  changes are made, produced, reviewed and checked, and settings
  change.
- **A change ready to land waits.** Its panel says `landing held until
  the engine starts without landing-held`, where a waiting change says
  why it waits (`forge/change/panel.md`, 1). Nothing it waits for is
  lost: at the next start without the file it lands as it would have,
  under the settings in force then.
- **Removed, it ends at the next start,** never while the engine runs.
  The hold belongs to the start alone; the settings it lets the owners
  set first are taken as 1.1 says.
- **A test** gives the fact in its world's construction, as the box's
  `under_box` is given.

### 1.4 Held by a repository's file

From `../draft/archive/temper-dir-settings.md`, sections 3.2, 3.3 and 4.1
(`../draft/archive/temper-dir-settings.execution.md`, S1): a repository whose
own `.temper/ci.toml` holds its gates and tiers (`../protocol/ci-file.md`)
runs by the file alone, and one with none has no test gates or tiers
(`../draft/project-as-code.md`, 4.2). Kind 5, which held them before,
is retired (1.1).

- **By repository, at a start and at each revision:** as the forge
  restores its settings, and in the decision that takes a revision of
  the repository's own `.temper/` (`forge/temper-dir.md`, 3.1), each of a
  project's writable repositories takes its gates and tiers from its own
  revision as the store holds it then: where its last good revision
  holds `ci.toml`, from the file; where none does, none. A revision
  taken while the engine runs is in force at once (1.1): a landing in
  flight keeps the gates it formed with to its end, across a restart
  too, and the next landing into the repository's main forms with the
  new (`landing-turn.md`, 2).
- **A file the start can't take:** a stored file that faults under this
  start's bounds, a limit lowered since it was read, isn't taken: the
  repository has no gates or tiers for that start, and the start says once on
  stderr ``OWNER/NAME: .temper/ci.toml at COMMIT12 is not taken at this
  start: FAULT``, and its rows say so until another revision is taken
  (`forge/temper-dir-stock.md`, 6). The read after the start judges the
  tree under the new bounds, the last good revision holding.
- **The project's tries:** a gate's `gate_retries` and `gate_timeout_ms` and a
  tier's `tier_retries` that the file sets override the project's for
  that gate or tier alone; left out, the project's: its home's
  `landing.toml`'s where that holds (1.5), else the stock's.
- **In force:** the forge keeps in memory, per repository, the revision
  whose file its gates and tiers in force came from, its number and
  commit, or none. The stored revision differs from it
  only where this start's bounds refused the stored file (above), and
  the repository's rows say so (below).
- **Work names the revision it used:** a gate's dispatch, its landing's
  `LandingFollow` (family 23); a tier's run, `TierRun` (family 28); and
  a landing's log entry, `LoggedLanding` (family 30), each record, as
  `checks`, the number and commit of the revision whose file their
  repository's gates and tiers came from, absent where none did, as on
  every record written before (`../protocol/store.md`, 2):
  for a dispatch and a log entry, the revision its landing formed with
  (`landing-turn.md`, 2); for a tier's run, the one in force as it
  started. A receipt is keyed by its gate's
  definition as today (`landing-proof.md`, 1.1), so a gate whose
  definition moves is run again, and one whose tries alone move is not.
- **A tier the new list lacks** is no longer run, its record and
  findings kept (`after-landing-runs.md`, section 1).
- **Seen:** each repository's rows, on the settings page
  (`../client/pages/settings-workflow.md`): where its gates
  and tiers come from in force, the file at its commit, or none;
  the file's gates and tiers as the file's; a stored revision this
  start's bounds refused; and its last refusal. Ask temper's `see settings gates`
  names the file too. Nothing says a revision waits for a start: none does
  (1.1, *No restart is said for a landing*).
- **Changing is a landing:** a repository's file is written by its
  people, or by a chat in the project's copy, and landed as a change of
  that repository's, which an owner signs (`forge/temper-dir.md`, 5).
  Nothing rewrites a file or clears a setting by itself.

### 1.5 Held by the home's `landing.toml`

From `../draft/project-as-code.md`, 4.1 and 4.3: a project whose
home's last good revision (`forge/temper-dir.md`, 3) holds
`.temper/landing.toml` (`../protocol/landing-file.md`) lands by the
file; one whose home holds none lands by the stock's rule 1 and landing
(`../protocol/configuration/stock-settings.md`, 1), as does a file's
part it leaves out. Kinds 2 and 4, which held them before, are retired
(1.1).

- **Each part when it is taken:**
  - *The rules* (`forge/change/gates.md`, 3): the forge
    holds the file's rules as the project's, or the stock's rule 1
    where the file names none or the home holds none, from the decision
    that takes a revision whose rules differ from those it holds, and
    steps each live change of the project's repositories then, so that
    a landed rule holds from a live change's next step. At a start,
    from the revision as the store holds it.
  - *`[landing]`* (1.1): at each start, from the revision
    as the store holds it then, and in the decision that takes a
    revision of the home, each member at the time 1.1 gives it: a train
    or a change keeps what it formed or registered with. `copy_idle_ask_seconds`,
    which a copy reads at each use (`copies/README.md`, 5),
    is read from the revision in force at each use. `sign_off` is no
    such member: it is a guard, read from the home's last good revision
    at each step and stepping live changes as the rules do
    (`forge/guards.md`, 3 and 4). Where that revision holds no file,
    the stock's sign-off, on, holds.
  - *What the file doesn't hold:* `combine`, from `ways.toml`'s
    `[defaults]` where it holds one, else the stock's
    (`landing-share.md`, 4; `../protocol/ways-toml.md`, 1), and the
    hooks' ceiling and `live_copies_per_person`, the deployment's limits
    (`../protocol/configuration/limit-settings.md`, 2.3).
  - *`ci.toml`'s tries* that a repository's file leaves out are
    `[landing]`'s (1.4).
- **A file the start can't take:** a stored file that faults under the
  start's figures (`../protocol/landing-file.md`, 5), a limit lowered
  since it was read, or whose `turn` the start refuses (1.1), isn't
  taken: the project lands by the stock's rule 1 and landing for that
  start, its rules too until a revision is taken, and the start says
  once on stderr ``OWNER/NAME: .temper/landing.toml at COMMIT12 is not
  taken at this start: FAULT``, the home's name. The read after the
  start judges the tree under the new figures, the last good revision
  holding.
- **In force:** the forge keeps in memory, per project, the revision
  whose `[landing]` is in force, taken at a start and at each revision,
  its number and commit, none where the stock's; the rules and the sign-off follow
  the revision taken.
- **Kinds 2 and 4 refused, naming the file:** an item setting either is
  refused whatever the home holds, ``a project's landing is in
  .temper/landing.toml: change it by a landing``
  (`../protocol/configuration/settings-kinds.md`, 1). A removal or a
  reset is good.
- **Shown in force:** Ask temper's `see settings landing`
  (`agent/ask-temper.md`, 1) shows the landing the forge lands the
  project by, and, where the `[landing]` in force came from the file,
  `from .temper/landing.toml at COMMIT12`, the revision in force's
  commit, or that it is the stock's.
- **No write-out:** nothing writes kinds 2 and 4 out as a file. A
  project's first `landing.toml` is written by its people from the
  values they hold and landed as any change of the home. fabrig's was
  written by dev.fabrig.ai's operators from its stored kinds 2 and 4,
  and landed with their retirement (the owner, 2026-12-07).
- **Moving is a landing,** as 1.4 has it: nothing rewrites a file or
  clears a setting by itself.

## 2. Open questions

None.
