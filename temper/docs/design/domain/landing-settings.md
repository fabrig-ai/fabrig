# A landing's settings

How a project's landing is set: its way and its repositories' gates and
tiers, temper's settings kinds 4 and 5, the files that hold them in a
repository's `.temper/` (1.4 and 1.5), and the operator's hold that
lets a deployment set them before anything lands. Moved out of
`landing.md`, section 13, on 2026-11-16, when the document's
`application.landing` became these kinds (`../draft/config.md`, 6.5;
`../protocol/configuration/moved.md`).

## 1. Settings

### 1.1 Kinds

Two kinds of temper's join `../protocol/configuration/settings-kinds.md`, 1, each
the forge's, judged in the change's decision:

| Kind | Scope | Numbers | Value |
|---|---|---|---|
| 4, a project's landing | each project | 1 | the members below |
| 5, a project's gates | each project | 1 | `repositories`, each one of the project's repositories at most once: the repository (its forge and id); `gates`, its test gates, each a name, the workflow's file, its ignored paths, whether it blocks, and whether it reads the base (`base`, no when absent), and its `report`, if any: an artifact and its format, and, each optional, a test name prefix (`fuzzy`) and the labels of the tests it matches and of the rest (`matched`, `rest`) (`landing-proof.md`, 2.3; `landing-search-by-test.md`, 2, *Its labels*), each proving the trains into its main (`landing-proof.md`, 2.1); `tiers`, each a name, the workflow's file, its ignored paths, the artifact and its format, the branch it follows (`after-landing-runs.md`, section 1), its span and its description |

Kind 5 was a repository's gates, numbered by the repository's adoption
packed in 32 bits beside its forge's number. A repository's id is the
forge's own, 32 bits (skein's `forge/vocabulary.md`, 1.1), so it doesn't
pack, and kind 5 is the project's: one value holding each of its
repositories (2026-11-16).

Kind 4's members, each with its default and the section it serves:

| Member | Default | Serves |
|---|---|---|
| `by`: `queue` or `turn` | `queue` | `landing.md`, section 1 |
| `batch`: the most changes a landing into a repository's main forms with, from 1 to the deployment's `landing_members` | 1 | `landing.md`, 4.1, `landing-turn.md`, section 2 |
| `combine`: how a train combines its members (`landing-prepare.md`, 1.2), `merge` or `squash`, `main` for the trains into a repository's main and `other` for those into any other branch; a member's share may name its own, and the home's `ways.toml` `[defaults] combine` replaces it while it holds one (`landing-share.md`, 4) | `merge`; `squash` | `landing-prepare.md`, 1.2, and `landing-turn.md`, 1 |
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
  2.3; `../draft/project-as-code.md`, 4.1). Kind 4's record keeps both
  members, in the store's text and the client wire's, until kind 4
  retires, read by no one. A change or a proposal setting either to
  anything but its old default, 3,600 or 16, is refused naming the
  limit, at `hook_timeout_max_seconds` with ``moved to the deployment's
  limit forge.hook_timeout_max_ms (temper-limits)``, and likewise for
  `live_copies_per_person`; a settings file naming either is refused
  with the same words. A departure stored before is kept and opens with
  the store, read by no one; the deployment's operators carry it to the
  limits by hand (`../protocol/configuration/limit-settings.md`, 2.3,
  *A stored departure is carried by hand*), and the project's next
  landing settings, written with neither member, return both to those
  values.
- **Gone:** `merge_job`, `close_job` and `check_timeout`, which a
  repository's `.temper/hooks/` and its `config.toml` replace
  (`../protocol/hooks.md`, section 5). Kind 4's record,
  `ProjectLanding`, holds none of them, in the store's text or the
  client wire's, and names none as a tombstone: the build dev.fabrig.ai
  runs lays the record out alike, and a value stored at a layout that
  held them reads without them (skein's `data/codec/layouts.md`, 2).
  No reader, judge or page names them. A settings file naming one is
  refused as an unknown member, naming it, at every format
  (`../protocol/configuration/file-formats.md`, 9), and an agent's
  proposal, which takes no format, is refused the same.
- **What is built:** kind 4's `by`, `batch`, `combine`,
  `landing_attempts`, `flakes`,
  `gate_retries`, `gate_timeout`, `wait`, `tier_retries`,
  `verification_bound` and `repairs`, and kind 5
  whole. Each field keeps the form, bounds and default
  `../protocol/configuration/engine.md`'s `landing` gives it, where the
  document's `application.landing` held them. A start now refuses that
  member (`../protocol/configuration/moved.md`, section 3). The table's
  other members join kind 4's record as each is built, each an added
  field with its default (`AGENTS.md`, 2).
- **Taken at once, a train keeping its own** (`../draft/project-as-code.md`,
  7). The forge builds each project's landing from kinds 4 and 5 as it
  restores its settings, and builds it again in the decision that
  stores a kind 4 or 5 value or takes a revision of a repository's
  `.temper/` (1.4); a repository whose own revision holds
  `.temper/ci.toml` takes its gates and tiers from the file instead.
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
  - **The home's `landing.toml` alike** (1.5): its `[landing]` holds kind
    4's members and is taken as kind 4 is, in the decision that takes
    the home's revision, each member at the time above; its rules are
    taken at once, as 1.5 has them. A start takes the revision the store
    holds, as it takes kinds 4 and 5.
  - **No restart is said for a landing:** nothing of a project's landing
    waits for a start, so no repository waits for one to take its
    `.temper/`. The forge's `restart` read and the "restart temper to
    take" lines on Deployment and in `temper ctl status` go (1.4 had
    them while a revision waited). A stored file a start's bounds
    refused is said on its repository's rows (1.4); the next start
    under the same bounds refuses it too.
  - The settings-fields page and each kind's line say it: kind 4's
    "Landing: at once; a train's shape at its next train.", kind 5's
    "Gates at each repository's next train; tiers at once.".
- **Judged when proposed,** by the forge with the root's facts, each
  refusal naming its field. It refuses what a start checked of the
  document's member: a bound, a path's form, a gate's or a tier's name,
  a repository given twice, `batch` past `landing_members`, `flakes`'
  N past the deployment's `checkout.rerun_processes`. It also
  refuses `turn` without the limits its prepare job needs
  (`../protocol/configuration/engine.md`, *Prepare under `turn`*), and a
  repository that isn't the project's. A removal or a reset is always
  good: the project lands by the defaults above.
- **Kind 5 fits jig's settings carrier.** Each of its fields keeps its
  own bound, from the deployment's `forge` limits, but their product can
  pass what one application setting value carries (jig's
  `ApplicationValue`, `client-v26-part1.schema`, 1,114,240 bytes): four
  repositories of 64 gates and 32 tiers, each with four ignored paths
  of 1,024 bytes, already do. So the judge also refuses a kind 5 value
  whose encoding passes that carrier, naming `repositories` and the
  bound, read from the carrier's generated limit rather than restated.
  Every count's own maximum stays; only the whole is capped, and the
  default profiles fit far within it (2026-11-16).
- **Named** `project-landing` and `project-gates`, with the `project`,
  in a settings file and a run's `settings`, `see` and
  `propose_settings`. Their values are JSON with the names and forms of
  `../protocol/configuration/engine.md`'s `landing` members. Kind 4's is
  an object of its fields, as `{"by": "turn", "batch": 4}`, `flakes` as `"none"` or `{"rerun": N}`. Kind 5's is `{"repositories": [{"forge": F,
  "repository": R, "gates": [...], "tiers": [...]}]}`, each gate and
  tier as that section writes one.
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
runs by the file alone, while kinds 4 and 5 stay.

- **By repository, at a start and at each revision:** as the forge
  restores its settings, and in the decision that takes a revision of
  the repository's own `.temper/` (`forge/temper-dir.md`, 3.1), each of a
  project's writable repositories takes its gates and tiers from its own
  revision as the store holds it then: where its last good revision
  holds `ci.toml`, from the file alone, and kind 5's entry for it is
  ignored; unread or absent, from kind 5's entry, as before. A revision
  taken while the engine runs is in force at once (1.1): a landing in
  flight keeps the gates it formed with to its end, across a restart
  too, and the next landing into the repository's main forms with the
  new (`landing-turn.md`, 2).
- **A file the start can't take:** a stored file that faults under this
  start's bounds, a limit lowered since it was read, isn't taken: the
  repository runs by kind 5 for that start, and the start says once on
  stderr ``OWNER/NAME: .temper/ci.toml at COMMIT12 is not taken at this
  start: FAULT``, and its rows say so until the next start
  (`forge/temper-dir-stock.md`, 6). The read after the start judges the
  tree under the new bounds, the last good revision holding.
- **Kind 4's tries:** a gate's `gate_retries` and `gate_timeout_ms` and a
  tier's `tier_retries` that the file sets override the project's for
  that gate or tier alone; left out, the project's: its home's
  `landing.toml`'s where that holds (1.5), else kind 4's. The project's
  other members, and its tries for every repository without a file,
  stay the project's.
- **In force:** the forge keeps in memory, per repository, where its
  gates and tiers in force came from: kind 5, or the file at its
  revision's number and commit. The stored revision differs from it
  only where this start's bounds refused the stored file (above), and
  the repository's rows say so (below).
- **Kind 5's entry refused, naming the file:** while a repository's last
  good revision holds `ci.toml`, a kind 5 value whose entry for that
  repository is added, or differs from the one stored, is refused,
  ``repository OWNER/NAME's gates and tiers are in .temper/ci.toml at
  COMMIT12: change them by a landing``, COMMIT12 the revision's commit's
  first twelve hex digits. An entry kept as stored, or one removed, is
  good, and a removal or a reset of the whole kind is always good (1.1).
  It is judged where kind 5 is, at an apply and at a proposal's
  acceptance.
- **Work names the revision it used:** a gate's dispatch, its landing's
  `LandingFollow` (family 23); a tier's run, `TierRun` (family 28); and
  a landing's log entry, `LoggedLanding` (family 30), each record, as
  `checks`, the number and commit of the revision whose file their
  repository's gates and tiers came from, absent where they came from
  kind 5, as on every record written before (`../protocol/store.md`, 2):
  for a dispatch and a log entry, the revision its landing formed with
  (`landing-turn.md`, 2); for a tier's run, the one in force as it
  started. A receipt is keyed by its gate's
  definition as today (`landing-proof.md`, 1.1), so a gate whose
  definition moves is run again, and one whose tries alone move is not.
- **A tier the new list lacks** is no longer run, its record and
  findings kept (`after-landing-runs.md`, section 1).
- **Seen:** each repository's rows, on the settings page
  (`../client/pages/settings-workflow.md`) and in `temper ctl settings
  show project-gates` (`../client/ctl/tools-reads.md`): where its gates
  and tiers come from in force, the file at its commit or the settings;
  the file's gates and tiers as the file's; a stored revision this
  start's bounds refused; and its last refusal. Ask temper's `see settings gates`
  names the file too, and writes a repository's kind 5 entry out as a
  file (below).
- **A restart said where it's needed** (`../draft/project-as-code.md`,
  7, its last item): until a landing is taken without one, the
  deployment's owners are told which repositories wait for a start.
  - *What waits:* a writable repository whose stored revision is good
    and holds another file than this start took: `ci.toml` at a revision
    other than the one taken, or no file where this start took one. These
    are the rows How work runs says wait or were removed. A stored
    revision this start refused to take (*A file the start can't take*,
    above) gives none, since the next start would refuse it too; neither
    does a repository no longer writable, whose file no start takes, nor
    a stored kind 4 or 5 change, whose own lines say "at the next start"
    (1.1). A file of `.temper/` the forge comes to take only at a start
    gives its repository a row by the same rule.
  - *The line:* each waiting repository gives one, ``restart temper to
    take NAME's .temper/ at C12: its landing and gates wait for the next
    start``, NAME the repository as its How work runs row names it and
    C12 its waiting revision's commit's first twelve hex digits, the
    draft's words whichever of the two that revision moves. It goes at
    the start that takes the stored revision.
  - *Where:* the forge's `restart` read answers the rows, to the
    deployment's owner alone (`../client/forge/records-deployment.md`,
    1); Deployment's head (`../client/pages/settings.md`, 1) and `temper
    ctl status` (`../client/ctl/tools-reads.md`, 1) print them. How work
    runs' rows stay as they are.
- **Moving is a landing:** Ask temper proposes a repository's file from
  its kind 5 entry and kind 4's tries, written out
  (`../protocol/ci-file.md`, 6), as a change of that repository's, which
  an owner signs (`forge/temper-dir.md`, 5); an owner may write it by
  hand. Nothing rewrites a file or clears a setting by itself.

### 1.5 Held by the home's `landing.toml`

From `../draft/project-as-code.md`, 4.1 and 4.3, step 1: a project whose
home's last good revision (`forge/temper-dir.md`, 3) holds
`.temper/landing.toml` (`../protocol/landing-file.md`) lands by the
file, while kinds 2 and 4 stay.

- **Each part when its kind is taken today:**
  - *The rules,* as kind 2's are (`forge/change/gates.md`, 3): the forge
    holds the file's rules as the project's, in place of kind 2's and
    the stock's rule 1 under them, from the decision that takes a
    revision whose file's rules differ from those it holds, and steps
    each live change of the project's repositories then, as a committed
    kind 2 change does, so that a landed rule holds from a live change's
    next step. A revision taken without the file gives kind 2's back
    the same way. At a start, from the revision as the store holds it.
  - *`[landing]`,* as kind 4 is (1.1): at each start, from the revision
    as the store holds it then, kept until the next start; a revision
    taken while the engine runs waits for it. `copy_idle_ask_seconds`,
    which a copy reads from kind 4 at each use (`copies/README.md`, 5),
    is read from the revision in force at each use.
  - *What the file doesn't hold* is read where it is today: `combine`
    from `ways.toml`'s `[defaults]` where it holds one, else kind 4
    (`landing-share.md`, 4), and the hooks' ceiling and
    `live_copies_per_person` from kind 4, until the deployment's limits
    hold them (`../draft/project-as-code.md`, 4.1).
  - *`ci.toml`'s tries* that a repository's file leaves out are
    `[landing]`'s (1.4).
- **A file the start can't take:** a stored file that faults under the
  start's figures (`../protocol/landing-file.md`, 5), a limit lowered
  since it was read, or whose `turn` the start refuses as it would kind
  4's (1.1), isn't taken: the project lands by kinds 2 and 4 for that
  start, its rules too until a revision is taken, and the start says
  once on stderr ``OWNER/NAME: .temper/landing.toml at COMMIT12 is not
  taken at this start: FAULT``, the home's name. The read after the
  start judges the tree under the new figures, the last good revision
  holding.
- **In force:** the forge keeps in memory, per project, the revision
  whose `[landing]` this start took, its number and commit, none where
  kind 4's; the rules follow the revision taken.
- **Kinds 2 and 4 refused, naming the file:** while the home's last
  good revision holds `landing.toml`, an item of the project's kind 2
  that adds a rule or sets one otherwise than it stands, and a kind 4
  value differing from the stored one in a member the file holds, every
  one but `combine` and the two caps, are refused, ``a project's
  landing is in .temper/landing.toml at COMMIT12: change it by a
  landing``, COMMIT12 the revision's commit's first twelve hex digits.
  A value kept as it stands, a removal or a reset is good. It is judged
  where kind 5's is while a repository's file holds (1.4), at an apply
  and at a proposal's acceptance.
- **Shown in force:** Ask temper's `see settings landing`
  (`agent/ask-temper.md`, 1) shows the landing the forge lands the
  project by, and, where this start's `[landing]` came from the file,
  `from .temper/landing.toml at COMMIT12`, the revision in force's
  commit.
- **No write-out:** nothing writes kinds 2 and 4 out as a file. A
  project's first `landing.toml` is written by its people from the
  values they hold and landed as any change of the home; for
  dev.fabrig.ai its owner and operators carry it at the redeploy (the
  owner, 2026-12-07).
- **Moving is a landing,** as 1.4 has it: nothing rewrites a file or
  clears a setting by itself.

## 2. Open questions

None.
