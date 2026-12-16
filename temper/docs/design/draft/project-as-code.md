# A project's settings are its code

Draft, 2026-12-06, from a chat with the user that day. A project's
settings all move into its home repository's `.temper/` and change by a
landing, as its ways and what reaches a person already do
([ways-temper-dir.md](ways-temper-dir.md); [autonomy-dial.md](autonomy-dial.md), 2).
temper's store keeps the deployment's settings and each person's own.
So the rule a person learns is short: how a project works is its code,
and the rest is the deployment's. On the way, the question route goes,
since nobody has a use for `none` (the user, 2026-12-06). Reasons:
[project-as-code.notes.md](project-as-code.notes.md).

It revises:

- `../protocol/configuration/settings-kinds.md`, 1: kinds 2, 4, 5 and 6
  retire, as 7, 8 and 10 did;
- `../domain/landing-settings.md`, 1.1, 1.4 and 2;
- `../domain/forge/change/gates.md`, 2 and 3: a project's landing rules
  are read from the file;
- `../domain/forge/change/questions.md`, 1, `../domain/forge/change/README.md`, 1,
  `../domain/agent/tools-change.md`, 1 and `../domain/agent/tools-start.md`, 2:
  no route;
- `../domain/forge/temper-dir.md`, 3 and 5: guards from the base, the
  sign-off in the file, and the stock when nothing reads;
- `../protocol/way-file.md`, 4.1, and `../protocol/ways-toml.md`, 1, and `../domain/ways/values.md`, 1:
  no `questions`;
- `../protocol/ci-file.md`: the one home of gates and tiers;
- `../protocol/hooks.md`, 2.3: the hooks' ceiling in the file;
- [ways-temper-dir.md](ways-temper-dir.md), 1 and 6: the layout gains
  `landing.toml`, and the floor leaves the store;
- `../domain/agent/ask-temper.md`, 1 and 2: what Ask temper reads and
  proposes;
- `../client/pages/settings-workflow.md`, 1, `../client/pages/settings-proposals.md`, 1
  and `../client/pages/settings.md`, 1;
- `../client/ctl/tools-reads.md`, 1 and `../client/ctl/tools-acts.md`, 1;
- `../protocol/configuration/stock-settings.md`, 1.

It wins where they differ. temper/forge carries it out, with temper/ui
for the pages and Ask temper (section 10).

## 1. In one page

- **Four homes, one rule** (section 2): a project's settings are its
  `.temper/`; the deployment's are temper's store; a person's own are
  the store's too, theirs alone; the machine's are `temper.toml`. No
  project setting is stored.
- **Questions always go up** (section 3): every change made by a task
  relays its agents' questions to its requester. What an agent may
  decide for a person is `[reaches]`'s and the dial's, as it already is.
  Kind 6, `[defaults].questions`, a recipe's `questions` and the tools'
  `questions` go.
- **The project's landing is a file** (section 4): `.temper/landing.toml`
  holds the project's landing rules, kind 2's, and how it lands, kind
  4's, the owners' sign-off among them. `.temper/ci.toml` alone holds
  gates and tiers, kind 5's. Kinds 2, 4 and 5 retire.
- **Guarded from the base** (section 5): every guard comes from the
  `.temper/` in force on the home's landing branch, never from a
  change's own head. A change that loosens a rule, or turns the sign-off
  off, meets the rule and the sign-off it would loosen. The stock's
  sign-off is on.
- **Never stuck on a broken `.temper/`** (section 6): the last good
  revision holds; where none reads, the project runs by the stock, as
  if it had no `.temper/`, and the owners are told.
- **No restart to take a landing** (section 7): what holds no work in
  flight is taken at once, and gates, tiers and a train's shape at each
  repository's next train. Until that's built, temper says that a
  restart is needed, and where.
- **Ask temper proposes the deployment's settings alone** (section 8):
  a project's change it writes in words for a chat in its own copy,
  which lands it.

## 2. Where each value lives

| Home | Holds | Changed by | Ask temper |
|---|---|---|---|
| The project: its home repository's `.temper/` | its ways, the chat's recipe with its model and effort, its charters, what reaches a person, path sets and rules by path, hooks, gates and tiers, its landing rules and how it lands, the sign-off, its standing roles ([roles-as-code.md](roles-as-code.md)) | a landing, judged by the guards in force (section 5) | explains, writes the request, hands it to a chat in its own copy |
| The deployment: temper's store | accounts, forges, the models the picker offers, workers, members and their roles, limits and the agents' figures, the hooks' ceiling and the live copies a person may hold (4.1), the deployment's landing rules (kind 1), the forge's charters (kind 3), charters' words (kind 9) | a proposal of settings an owner accepts, or the owner's own act on Deployment | proposes |
| A person: temper's store | their dial per project, what Ask temper remembers about them | the person | remembers, or names the page |
| The machine: `temper.toml` | what a start needs before its store opens, and the machine's own places ([config.md](config.md), 3) | its operator, by hand, then a restart | names the line |

- **The rule:** a value that says how a project's work runs is its
  `.temper/`'s, reviewed as code. A value that says who may act, what
  the deployment runs on or what it may spend is the store's. A
  project's members and their roles are people, not method: they stay
  the store's, on Deployment's Members (`../client/pages/settings.md`, 1).
  A cap on what one job or one person holds is the store's too (4.1);
  how often work retries or repairs is the project's method, bounded by
  the deployment's figures.
- **The deployment's floor stays stored:** kind 1's rules hold over
  every project's own and no landing reaches them. A deployment with
  one owner needs none, and the stock gives none.
- **A person never learns the homes:** Ask temper places a request in
  one (section 8), and asks which when a request could be either: "for
  this project, or for every project?"

## 3. Questions always go up

- **One route:** a change made by a task relays its agents' questions to
  its requester, as `up` does today (`../domain/forge/change/questions.md`, 1),
  and its producing, repairs and resolutions are delegated with the
  Message family kept. The bound, `forge.change_policy.questions`, and
  its hold stay.
- **Why `none` goes:** a change made with `none` keeps its agents from
  asking, so they decide in a person's place with nothing reaching
  anyone. What an agent may decide for a person is already
  `[reaches]`'s, its classes, sets and the dial
  (`../domain/forge/attention.md`, 6), judged at each question; `none`
  was a second, coarser switch over the same choice.
- **Nothing chooses it:** kind 6 retires (4.3); `.temper/ways.toml`'s
  `[defaults].questions`, a change recipe's `questions` and a grant's
  `questions` leave the way file (`../protocol/way-file.md`, 4.1, and `../protocol/ways-toml.md`, 1, and `../protocol/way-reader.md`, 1.2
  ); the `change` tool's and the start's `questions` leave their
  schemas at the host tools' next contract version.
- **A file or a call that still names one:** `questions = "up"`, or a
  call's `"up"`, is read and ignored, with one warning naming that
  questions always go up, until dev.fabrig.ai runs a build that reads
  the new form (`CODING.md`, 1); then it is an unknown member. `"none"`
  is refused at once, naming the same.
- **Running work keeps its route:** a change made with `none` keeps it
  until it ends (`../domain/ways/README.md`, 9).
- **A change no task requested** (the user, 2026-12-07): today one a
  person or the deployment requested relays nothing, as the code does
  and no design says (`temper-engine-domain-procedures`,
  `registration.rs`), so its agents decide in a person's place, as
  `none` let them.
  - *A person's change* asks that person: its agents' questions reach
    them by the card goal 37099 gives a chat's person, judged by
    `[reaches]` as any question is, and wait under the same bound and
    hold.
  - *The deployment's change,* a base repair among them, has no one to
    ask: its agents decide and say so in their reports, which reach the
    owners as its result does.
  - Neither is a setting. It follows goal 37099, whose card it takes.
- **One mismatch goes with it:** the stock's `questions = "up"`
  (`../protocol/ways-toml.md`, 1) is never read today, so a repository
  with no `ways.toml`, or one naming no `questions`, takes kind 6, whose
  stock is none. fabrig's own `.temper/` names none, so its changes take
  whatever kind 6 dev.fabrig.ai stores, but where its goal charter
  passes `"up"`.

## 4. The project's landing as files

### 4.1 `.temper/landing.toml`

The home repository's, one per project, beside `ways.toml` and a file
of its own (the user, 2026-12-07): `ways.toml`'s `[defaults]` are what a
way may lower, and these hold every merge, work of no way included.
Left out, the stock's, which it reads as written out:

```toml
# .temper/landing.toml, the stock's written out
format = 1

[[rules]]                       # kind 2's rule 1, the stock's for every project
pattern = { segments = ["branch"], last = "open", value = "" }   # every branch of each repository
enforce = true
ci = true
up_to_date = true
gates = [{ number = 1, blocking = true, freshness = "clean" }]   # the stock's review

[landing]                       # kind 4's members, by their names, each left out its default
by = "queue"
sign_off = true                 # kind 4's temper_dir_sign_off (section 5)
```

- **`[[rules]]`:** the project's landing rules, a `LandingRule` member
  for member as kind 2 holds it (`../domain/forge/change/gates.md`, 2
  and 3), its `pattern` beginning at `branch` or at `forge` as kind 2's
  may (`../protocol/configuration/settings-kinds.md`, 1), at most
  `forge.landing_rules`. They cover every merge into a matching branch
  of any of the project's repositories, work of no way included, and
  add to the deployment's, never replacing them, as kind 2's do. A
  file naming no rule takes the stock's rule 1.
- **`[landing]`:** kind 4's members by their names, defaults and bounds
  (`../domain/landing-settings.md`, 1.1), `temper_dir_sign_off` as
  `sign_off`. `combine` stays in `ways.toml`'s `[defaults]`, where it is
  read today (`../protocol/ways-toml.md`, 1), and is a fault here. A
  value past one of the deployment's figures, `landing_members` or
  `checkout.rerun_processes`, is a fault of the file, refused at the
  check before landing (`../domain/forge/temper-dir.md`, 4), never cut
  to the figure.
- **Two caps leave the project for the deployment's limits** (the
  user, 2026-12-06): kind 4's `hook_timeout_max_seconds` and
  `live_copies_per_person` spend a worker's time and a person's share of
  workers, so they become names of temper's limits, kind 22
  (`../protocol/configuration/limit-settings.md`, 2.3), one figure for
  every project:

  | Name | Unit | Stock | Applies |
  |---|---|---|---|
  | `forge.hook_timeout_max_ms` | milliseconds | 3,600,000, kind 4's 3,600 seconds | at once, a ceiling read at each job's start (`limit-settings.md`, 5.2) |
  | `forge.live_copies_per_person` | count | 16 | at once, read at each copy's start |

  The hooks' ceiling stays where a change can't reach it, as
  `../protocol/hooks.md`, 2.3 keeps it; a worker's items carry it in
  whole seconds as today (`../protocol/wires.md`). No code carries a
  stored value over: where a project's kind 4 value departs from the
  stock, the deployment's owners set the override by hand at the
  redeploy (4.3). Until kind 4 retires, it refuses a value of either
  other than the stock, and `[landing]` naming either is a fault, both
  in the same words: ``moved to the deployment's limit forge.NAME
  (temper-limits)``.
- **A table set at its defaults:** `repairs = {}` turns repairs on at
  their defaults when set, 2 goals, 2 attempts and 24 hours, as kind 4's
  `"repairs": {}` does; `repairs` left out is none.
- **`ci.toml` over `[landing]`:** a gate's `gate_retries` and
  `gate_timeout_ms` and a tier's `tier_retries` in `ci.toml` win for
  that gate or tier, as they win over kind 4's today
  (`../domain/landing-settings.md`, 1.4).
- **`[[defaults.rules]]` stays** in `ways.toml`, the rules by path a
  way's change takes at its start (`../domain/ways/values.md`, 1). The
  two stay apart (the user, 2026-12-07): folding rules by path into rules
  by branch is a design of its own (`project-as-code.md`, section 11).

### 4.2 `.temper/ci.toml`, the one home of gates and tiers

- **Kind 5 retires:** a repository's gates and tiers are its `ci.toml`'s
  (`../protocol/ci-file.md`), and one with none has no test gates or
  tiers, as kind 5's stock gives none today.
- **Written out** (`../protocol/ci-file.md`, 6) goes with kind 5:
  fabrig's `ci.toml` already holds its gates and tiers, and the hand-off
  (4.3) needs no other.

### 4.3 Retiring kinds 2, 4, 5 and 6

- **As kinds 7, 8 and 10** (`../protocol/configuration/settings-kinds.md`, 1):
  each stays declared to jig at its number, scope and bound; the stock
  gives none a value; nothing reads one; the forge refuses a new value,
  ``a project's landing is in .temper/landing.toml: change it by a
  landing``, ``gates and tiers are in OWNER/NAME's .temper/ci.toml``,
  or ``questions always go up``; a removal or a reset is good.
- **Until they retire,** a build reads `landing.toml` where the home's
  revision in force holds it, and kinds 2 and 4 where it doesn't, the
  stock in force (section 6) counting as a home with no file, and
  refuses a kind 2 or 4 value that differs from the stored one while the
  file holds, naming the file. Ask temper's `see settings landing` and
  `temper ctl settings show project-landing` read the landing in force,
  the file or the kinds as stored; nothing writes the stored kinds out
  as a file.
- **dev.fabrig.ai's store opens on every build of this draft,** the one
  step of the move no person can take by hand (the user, 2026-12-07):
  - each of kinds 2, 4, 5 and 6 stays declared to jig at its number,
    scope and bound, since jig keeps a stored item of a declared kind
    and has no job to erase one of a kind dropped
    (`../protocol/configuration/settings-kinds.md`, 1);
  - `ProjectLanding`, `ProjectGates` and `ProjectQuestions` keep their
    places as `SettingValue`'s variants, a variant having no tombstone,
    and every field of each goes by its tombstone, in the store's text
    and the client wire's, so that a stored value decodes empty, read by
    no one; `LandingRule` stays whole, since kind 1 holds the same
    record;
  - `Route` keeps `none`, `retired` and `up`, since a change's
    `Questions` holds its route to its end (section 3);
  - kind 4 keeps `hook_timeout_max_seconds` and `live_copies_per_person`
    until it retires (4.1);
  - a field a goal adds to a stored record takes its default (`CODING.md`,
    1), and no goal of this draft writes a store job.
  - *Check:* the store test opens a store at the layout of the build
    dev.fabrig.ai runs, as `temper/tests/codecs/deployed/` keeps it,
    holding a value of each retired kind, and each decodes empty. That
    directory names the build dev.fabrig.ai runs before the retirement
    lands.
- **The rest is by hand, at the redeploy** (the user, 2026-12-07):
  dev.fabrig.ai is the one deployment to move, and its owners carry
  settings and files themselves. No code writes a stored value out as a
  file, sets a limit's override from a stored value, or rewrites a file
  or a setting by itself.
  1. fabrig lands `.temper/landing.toml`, written by hand from
     dev.fabrig.ai's stored kinds 2 and 4 as its owners read them on
     2026-12-07, with or before the landing that retires the kinds:

     ```toml
     format = 1

     [[rules]]                       # kind 2's rule 1
     pattern = { segments = ["branch"], last = "exact", value = "main" }
     enforce = true
     ci = true
     up_to_date = true
     gates = []
     approvals = []

     [[rules]]                       # kind 2's rule 2
     pattern = { segments = ["branch"], last = "open", value = "temper" }
     enforce = true
     ci = false
     up_to_date = false
     gates = []
     approvals = []

     [landing]                       # kind 4 at revision 158
     by = "turn"
     batch = 4
     sign_off = false                # the stock's is on: written, or the sign-off turns on
     flakes = "none"
     wait = "landed"
     repairs = {}                    # on, at 2, 2 and 24 hours (4.1)
     ```

     A member at its default is left out, `copy_idle_ask_seconds`' 259,200
     among them. The file names its rules, so the stock's rule 1 and its
     review hold on none of fabrig's branches, as kind 2's rule 1 keeps
     them off today. fabrig's `ci.toml` already holds its gates and
     tiers.
  2. The owners set no limit for fabrig: its two caps stand at the
     stock, 3,600 seconds and 16 (4.1).
  3. dev.fabrig.ai redeploys to the build that retires the kinds, and
     its store opens.

## 5. Guarded from the base

- **The guards in force** are the home's `.temper/` at its landing
  branch's last good revision (`../domain/forge/temper-dir.md`, 3): the
  project's rules, the sign-off, the classes and path sets, and the
  rules by path. None comes from a change's own head, nor from a goal's
  branch.
- **A change can't vote under the rules it writes:** a change touching
  `.temper/` is judged by the guards in force, so one that loosens a
  rule, a class or the sign-off meets the rule, the class and the
  sign-off it would loosen. Its own tree is still checked for its form
  before it lands (`../domain/forge/temper-dir.md`, 4), and its hooks
  still run from its own branch (`../protocol/hooks.md`, 3).
- **The sign-off is in the file:** `[landing] sign_off`, the stock's on.
  While on, a change touching `.temper/` waits for one owner's approval
  (`../domain/forge/temper-dir.md`, 5), the one that turns it off among
  them. Off, the rules in force alone guard `.temper/`, the owners'
  choice, made under the sign-off. This replaces "no file of `.temper/`
  names it" (`../domain/forge/temper-dir.md`, 5) and "The floor stays in
  settings" ([ways-temper-dir.md](ways-temper-dir.md), 6), whose reason,
  that no agent's landing loosens a guard unseen, the sign-off and the
  base now hold.
- **When a landing takes effect on live work:** the rules in force are
  read at each step of a live change, as a stored kind 2 is today
  (`../domain/forge/change/gates.md`, 3), so a landed rule holds from a
  live change's next step. Rules by path stay recorded at a change's
  start (`../domain/ways/README.md`, 9).

## 6. When `.temper/` can't be read

- **Today:** the last good revision holds; before the first good one,
  there is none, so a start naming a way waits and everything asks
  (`../domain/forge/temper-dir.md`, 3; [ways-temper-dir.md](ways-temper-dir.md), 5);
  a `ci.toml` that faults under a start's bounds falls to kind 5.
- **After:** the last good revision holds. Where none reads, none good
  yet or one this build no longer takes (a format or a bound it doesn't
  read), the project runs as if it had no `.temper/`: the stock's ways,
  classes, rules, landing and sign-off, which always read (the user,
  2026-12-06). Per repository, a `ci.toml` that doesn't read leaves
  that repository with no gates or tiers, the stock's, and says so.
- **Said where the owners look:** How work runs and `temper ctl
  settings show` name the file, its commit and the fault, ``fabrig's
  .temper/ at C12 isn't read: .temper/landing.toml:4: why; fabrig runs
  by temper's stock until a landing fixes it``, and Needs you carries
  it to the project's owners once, until a revision reads.
- **The fix is a landing,** under the stock's sign-off, on.
- **The stock may be looser** than the project's own rules, an approval
  rule dropped meanwhile. A `.temper/` that doesn't read reaches the
  landing branch only from outside temper or by an upgrade, never
  through temper's check, and the owners are told. The stock runs all
  the same, and no landing is held for it (the user, 2026-12-07): with
  one owner, being told is enough, and the fix waits for that owner
  under the stock's sign-off.

## 7. Taken without a restart

- **Why a restart today:** kinds 4 and 5 and `ci.toml` are taken at the
  next start (`../domain/landing-settings.md`, 1.1 and 1.4), since gates
  and tiers are positional in the proofs and trains in flight
  (`../domain/landing-proof.md`, 2.1) and a train is sized when it forms
  (`../domain/landing-turn.md`, 2). As code, that reads as "I landed it
  and nothing changed".
- **At once,** for what holds no work in flight: the rules, the
  sign-off, `landing_attempts`, `flakes`, `wait` for changes made after,
  `verification_bound`, `suspects`, `red_pauses`, `findings` and its
  members, `repairs`, `questions_on_forge` and `copy_idle_ask_seconds`.
  The classes, `combine` and `copy_idle_ask_seconds` are taken so
  today; the two caps, as limits, are taken at once by kind 22 (4.1).
- **At each repository's next train,** for the rest: `by`, `batch`,
  `prepare`, `key`, `pins`, `dependencies_join`, and the gates and
  tiers with their tries and timeouts. A train or a proof keeps the
  revision it formed with to its end; one formed after the landing
  takes the new. The records already name the revision a gate list
  came from: `checks` on `LandingFollow`, `TierRun` and `LoggedLanding`
  (`../domain/landing-settings.md`, 1.4).
- **Until then, a restart is said where it's needed:** the How work
  runs rows that say a revision "waits for the next start"
  (`../client/pages/settings-workflow.md`, 1) stay, and the deployment's
  owners also see one line on Deployment and in `temper ctl status`:
  ``restart temper to take fabrig's .temper/ at C12: its landing and
  gates wait for the next start``, gone once a start has taken it.

## 8. Ask temper and the pages

- **Ask temper reads every home and proposes the deployment's alone:**
  `see settings landing`, `see settings gates OWNER/NAME` and
  `settings landing-rule N project` read the file in force, naming it
  and its commit; `settings project-questions` goes
  (`../domain/agent/ask-temper.md`, 1). `propose_settings` refuses a
  retired kind with the forge's words (4.3). For a project's change it
  writes the words a chat in the project's own copy would take and
  offers the hand-off ([one-door.md](one-door.md), 3.4).
- **What it says it can configure:** the homes of section 2, in the
  person's words: this project's `.temper/`, which a chat lands; this
  deployment, which it proposes; the person's own; the machine's file.
  `ask.txt`'s *Configuring* carries a line of it, within its bound.
- **How work runs** (`../client/pages/settings-workflow.md`, 1): the
  questions' select goes, and with it the page's one stored setting
  and its `ChangeSettings`; "+ A rule" opens a new chat in the
  project's own copy, as a way's "Change" does, with "Help me change
  the project's landing rules in .temper/landing.toml."; the rows that
  draw gates and tiers from kind 5 draw the file or the stock.
- **A rule's page** (`../client/pages/settings.md`, 1) draws a project's
  rule from the file at its commit; its change is a chat's, not a
  proposal's.
- **A proposal's card** (`../client/pages/settings-proposals.md`, 1)
  names no retired kind; a decided proposal's items of one stay drawn
  as stored.
- **ctl:** `settings show project-landing`, `project-gates` and
  `landing-rule N --project` read the file in force, saying where it
  comes from; `project-questions` is refused as retired; `settings
  apply` and `propose` refuse the retired kinds
  (`../client/ctl/tools-reads.md`, 1; `../client/ctl/tools-acts.md`, 1).
- **Help pages** follow each: `settings`, `landing-rule`, `configure`,
  `settings-fields`, `ctl-settings` and `see`.

## 9. What doesn't change

- The deployment's kinds, 1, 3, 9, 21 and 22, and jig's deployment
  settings; members and roles; a project's repositories and adoption;
  each person's dial.
- Ways, charters, hooks, classes and path sets, as files of `.temper/`.
- The check before landing, by code, of the tree that lands
  (`../domain/forge/temper-dir.md`, 4).
- Running work keeps its way (`../domain/ways/README.md`, 9).
- The question bound, the relay and its holds
  (`../domain/forge/change/questions.md`, 1).

## 10. Parts and their checks

1. **Questions always go up.** The way-file reader and the tools ignore
   `"up"` with a warning and refuse `"none"`; a change made by a task
   relays; kind 6 is refused. *Check:* the reader's focused tests (good,
   the old member, `"none"`); a forge world where a change of a
   repository with no `ways.toml` relays a question to its goal; a
   settings test refusing kind 6.
2. **`landing.toml` read beside kinds 2 and 4** (4.1; 4.3). *Check:*
   the reader's focused tests on the stock written out, on 4.3's file,
   on `repairs = {}`, every member at its bound and one past a
   deployment figure, and `[landing]` naming either cap; a forge world
   where the file's rule holds a merge kind 2 would let through; a
   settings test refusing a differing kind 2 or 4 value while the file
   holds.
3. **The two caps as limits** (4.1). The names table gains
   `forge.hook_timeout_max_ms` and `forge.live_copies_per_person`; the
   jobs and a copy's start read them in place of kind 4's members.
   *Check:* the names table's focused tests; a forge world where a copy
   past the limit is refused naming it, and a raise is taken with no
   restart; a settings test refusing a kind 4 cap other than the stock,
   naming the limit.
4. **Guards from the base, and the sign-off in the file** (section 5).
   *Check:* a forge world where a change lowering a rule, and one turning
   `sign_off` off, each wait under the rules and the sign-off of the
   base, and land once they're met; one where a rule landed on the base
   holds a live change at its next step.
5. **The stock where nothing reads** (section 6). *Check:* a forge world
   whose last good revision a lowered bound refuses at a start: the
   project runs the stock's ways and rule, the fault is said once on
   Needs you, and a landing that fixes it waits for an owner.
6. **A restart said** (section 7, its last item). *Check:* the client's
   gallery state with a revision waiting, on Deployment and in `temper
   ctl status`; none after the start that takes it.
7. **Ask temper and the pages** (section 8). *Check:* `see`'s address
   table reading from a file; `propose_settings` refusing each retired
   kind; the How work runs walk without the select and with "+ A rule"
   opening a chat.
8. **Kinds 2, 4, 5 and 6 retire,** with fabrig's `landing.toml`, written
   by hand, landed with or before them (4.3). *Check:* 4.3's store test
   at dev.fabrig.ai's layout; the forge refuses each, naming the file.
9. **Taken at the next train** (section 7). *Check:* a forge world
   where `ci.toml` lands while a train is in flight: the train ends on
   its own revision's gates, the next forms with the new ones, and no
   restart.
10. **A person's change asks that person** (section 3), after goal 37099
    and part 1. `registration.rs` forces no route for a person's change;
    its questions reach the person by goal 37099's card. *Check:* a
    forge world where a person's change asks and its person's answer
    reaches the agent; one where the deployment's base repair decides
    and its report says so.

## 11. Later

- **Ask temper in context:** "Ask about this" on a goal's, a change's
  or a task's page, opening Ask temper with its subject named, so that
  "what's going on with this goal?" is asked where the goal is.
- **Ask temper's opening:** a third question, "Where are we at?", beside
  "How does temper work?" and "What can I configure here?"
  (`../client/pages/ask-temper.md`, 1).
- **A deployment's Ask temper,** on Deployment, reading no project's
  work, once a deployment has more than one owner.
- **One kind of rule:** `landing.toml`'s `[[rules]]`, by branch and read
  at each step, and `ways.toml`'s `[[defaults.rules]]`, by path, a way's
  change's alone and recorded at its start, folded into one in a design
  of their own (4.1).
- **jig's project settings:** the project's templates, whose deadlines
  and priorities a way's recipe falls back to
  (`../domain/ways/values.md`, 1), and its policy are still stored; by
  `project-as-code.md`, section 2's rule they are the project's, and moving them changes jig's
  settings, so they take a draft of their own.

## 12. Open questions

None. The user settled the last five on 2026-12-07: sections 3 and 6,
4.1's two kinds of rule, section 7's part 9 in this draft, and jig's
project settings in section 11; and that day, the move by hand (4.3).
