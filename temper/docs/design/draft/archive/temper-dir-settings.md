# What describes the repository moves into `.temper/`

Draft, 2026-11-30, from a session with the user that day. Several of a project's settings say how its own repository is checked and its work is sorted, not who may do what or how much it may spend: which CI workflows are its gates and tiers, what counts as an area. This draft moves those into the repository's `.temper/`, beside its ways, charters and hooks, as the user put it: "they'd remain internal state that temper keeps, and updates when .temper/ changes, like everything else in .temper/ I guess, but they wouldn't be user-facing knobs, those would be in .temper/"; and, on writing it: "the move to .temper/-based settings as needed". It extends [../ways.md](../ways.md), sections 5.1 to 5.3, and [../ways-temper-dir.md](../ways-temper-dir.md), and its plan is [temper-dir-settings.execution.md](temper-dir-settings.execution.md).

## 1. In one page

- **One rule** (section 2): what describes the repository, or how its own work runs, is a file in `.temper/`, changed by a landing; who, how much and whether at all stay settings, the owners'.
- **Kept as ways are** (section 3): read whole from one commit, checked before it lands, kept as a repository revision, the last good one holding. People write the file; temper keeps the resolved copy and stamps the work that used it.
- **By repository, while the settings stay** (3.3): a repository whose `.temper/` holds a file runs by it alone, and the settings entry it replaces is refused for it, naming the file. One without it runs by the settings, as today. Nothing rewrites a file or a setting by itself.
- **An owner signs every change of the checks** (3.4): a change touching `.temper/ci.toml` waits for an owner's approval, whatever the project's sign-off says, so no landing by an agent alone removes or loosens a gate or a tier.
- **What moves** (section 4): the gates' and tiers' definitions and their retries and times, to `.temper/ci.toml`; the areas' names and words, to `.temper/areas.toml`; the project's `combine`, to `ways.toml`; the triager's words, to `.temper/charters/triager.md`.
- **What stays** (section 5): the floor's rules and path sets, the classes, adoption, the policy, every owner, `wait`, `flakes`, repairs with their goal's shape, caps, budget and deadline, and every deployment's cap.
- **For fabrig** (section 7): its gates and tiers, written out from project 2's settings, are the first `ci.toml`.

## 2. The rule

- **To `.temper/`:** a value a person would change in the same landing as the code it describes, or review beside it: a workflow's name and the artifact it reports in, what an area covers in words, how many times a tier tries again. Each is the repository's, and reviewing it is reviewing the repository.
- **Stays a setting:** a value that says who acts, how much is spent, or whether something happens at all, where a landing by an agent must not loosen it: people and roles, money and caps, models, the floor's rules, a project's identity and adoption, and what reaches a person. These are the owners', changed by them alone (`../../protocol/configuration/settings.md`).
- **The same split as ways** (`../ways.md`, 5.1): a file holds the project's defaults and its method, and the floor holds what must hold whatever any landing says. A gate is both: its definition is the repository's, and whether it may be removed or loosened is the owners', so a change of it waits for one (3.4).

## 3. How temper keeps it

### 3.1 Read

- **As ways are read** (`../ways-temper-dir.md`, section 5; `../../domain/forge/temper-dir.md`, sections 2 and 3): every file under `.temper/` at one tip of the landing branch, whole or not at all, at adoption, at each move whose diff touches `.temper/` or can't be told, at a home's change and at each start. What a read gave is validated, kept with its commit as a revision no person sets but by landing, and the last good revision holds where a read fails or doesn't validate, the project's record saying so with the commit it couldn't take.
- **`ci.toml` from its own repository:** a project's method files sit in its home alone (`../../protocol/temper-dir.md`, section 6), and `areas.toml` with them. `ci.toml` is read from each owned repository's own `.temper/`, at its own landing branch, since the workflows it names are that repository's. Its revision is a record of its own per owned repository, beside the home's, by the same rules.
- **Absent, unread and refused are three things:** a good read that found no `ci.toml` is its verified absence, and the repository runs by kind 5; before a repository's first good read, it runs by kind 5 too, as it does today; a read that fails or is refused keeps the last good revision, file or absence.

### 3.2 Used

- **Gates and tiers at a start, from the revision stored before it:** the forge builds a repository's gates and tiers when it restores its settings, as kind 5 is taken today (`../../domain/landing-settings.md`, 1.1), from the revision the store held at that start, never from a read made after it. A read that changes `ci.toml` while the engine runs is stored and waits for the next start; the project's record names the revision waiting. Proofs and trains in flight across that start meet the new list as they meet a kind 5 change taken at a start today.
- **A tier the new list lacks:** its record is kept, read-only, and its uncleared findings stay with their holder, the tier named as no longer run, for the triager to drop or hand.
- **Areas, `combine` and the triager's words** at the next decision that reads them, from the revision current then.
- **Work names the revision it used:** a gate's run, a tier's run and a landing record it, as a change records its recipe's (`../ways-temper-dir.md`, section 5). A gate receipt is keyed by its gate's definition as today, so a gate whose definition moves is run again.

### 3.3 By repository, while the settings stay

- **A file present runs alone** for what it holds, as hooks do (`../hooks.md`, section 4): a repository whose active revision holds `ci.toml` takes its gates and tiers from it, and kind 5's entry for that repository is ignored; a project whose home holds `areas.toml` takes its areas' names and words from it. A member the file leaves out takes its default, never the setting's value.
- **The entry refused, naming the file:** while a file holds them, a settings apply or proposal of kind 5's entry for that repository, or of kind 14's areas, is refused, `repository R's gates and tiers are in .temper/ci.toml at COMMIT: change them by a landing`, and the settings page shows the file's values as the file's, with its commit.
- **Kind 4 stays the project's:** its retries and times, below, stay settable for every repository; a `ci.toml` that sets one overrides it for its own gates and tiers alone.
- **A file absent:** the settings, as today.
- **Moving is a landing:** Ask temper proposes the file from the current settings, written out, as a change of the repository's (`../ways.md`, section 11); an owner may write it by hand. Nothing rewrites a file or clears a setting by itself.
- **The settings entries go later** (section 9), once every deployment temper reads from carries its files.

### 3.4 Guarded

- **As every file of `.temper/` is** (`../ways-temper-dir.md`, section 6): checked by code before it lands, on the tree that lands, its check section 6's.
- **`ci.toml` always waits for an owner:** a change whose diff touches `.temper/ci.toml`, as its old path or its new one, a rename or a deletion included, waits for one approval by a person holding the project's owner role, counted as the project's sign-off counts one (`../../domain/forge/temper-dir.md`, section 5), whatever `temper_dir_sign_off` says. A repository where no owner can sign, a playground's forge or one where none of the project's owners has an account, can't take one: the check refuses `ci.toml` there, naming why, and its gates and tiers stay kind 5's.
- **A change judged by the revision before it:** a change that edits `ci.toml` is gated by the active revision's gates, never its own.
- **The workflows themselves** are the repository's files, under the forge's workflow directory, as today: a change can edit a gate's workflow, and a rule by path naming that directory is how owners ask for a person there, as today (Later, section 9).

## 4. What moves

### 4.1 Gates and tiers, to `.temper/ci.toml`

Kind 5's entry for a repository (`../../protocol/configuration/engine.md`, sections 2 and 3; `../../domain/after-landing-runs.md`, section 1), and kind 4's members that say how its runs are tried, in their own names and units:

```toml
# .temper/ci.toml: which of this repository's workflows temper runs, and how it reads them
format = 1

[[gates]]
name = "gate"
workflow = "gate.yml"                   # under the forge's workflow directory
blocking = true
report = { artifact = "failed-tests", format = "lines" }
gate_retries = 2                        # kind 4's, for a runner's fault
gate_timeout_ms = 3600000               # kind 4's

[[tiers]]
name = "after"
workflow = "tier-main.yml"
branch = "main"                         # the landing branch, if left out
span_ms = 3600000                       # at most one start an hour
artifact = "junit"
format = "junit"
tier_retries = 2                        # kind 4's
```

- **A gate:** kind 5's members, `name`, `workflow`, `ignored`, `blocking`, `base` and `report` with `artifact`, `format` and the optional `fuzzy`, `matched` and `rest`; and kind 4's `gate_retries` and `gate_timeout_ms`, the project's where left out.
- **A tier:** kind 5's members, `name`, `workflow`, `ignored`, `artifact`, `format`, `branch`, `span_ms` and `description`; and kind 4's `tier_retries`, the project's where left out.
- **In order, by name:** gates and tiers are arrays, kept in the file's order, since proofs and trains name gates by position. Names are unique across a repository's gates and tiers, as kind 5's are, and are what a finding, a receipt and a page name.
- **Bounds and checks are kind 5's and kind 4's,** unchanged (`../../protocol/configuration/engine.md`, section 2; `../../domain/landing-settings.md`, 1.1): the counts, the paths, the artifacts' and labels' bounds, and what a dispatch needs of a workflow.
- **Kept internal:** each tier's record, its runs' numbers and branches, its findings, its receipts and keys; the dispatch's inputs, `temper_commit`, `temper_key` and `temper_tests`, which a workflow reads and no file sets.

### 4.2 Areas, to `.temper/areas.toml`

Kind 14's areas (`../../domain/areas.md`, section 2), their owners left out:

```toml
# .temper/areas.toml: how this project's findings are sorted
format = 1

[[areas]]
name = "store"
words = "skein's and temper's store: layouts, families, upgrades of stored values"

[[areas]]
name = "ci"
words = "the gate, the tiers and their workflows; runners and caches"
```

- **An area:** its `name` and `words`, as kind 14's, in the file's order, which is kind 14's order: a standing role filing picks the first area it holds, as today (`../../domain/areas.md`, section 5).
- **Its owner stays a setting:** kind 14's `areas[].owner`, keyed by the area's name. An area the file holds with no owner set is owned as an area with none is, by the triager, else the project's owners (`../../domain/areas.md`, section 4); an owner set for a name the file lacks is shown as such on the settings page, and owns nothing.
- **A standing role's words for its area** (`../../domain/agent/standing.md`, section 5) are proposed as a change of the file, where the project's home holds one, not as a proposal of settings.
- **Kept internal:** each finding's area and its why, its holder, the routing's record.

### 4.3 `combine`, to `ways.toml`

Kind 4's `combine.main` and `combine.other` become `ways.toml`'s `[defaults] combine = { main = "merge", other = "squash" }`, the project's default that a way's `share.combine` narrows (`../ways.md`, 5.2, *sharing a landing*).

### 4.4 The triager's words, to `.temper/charters/triager.md`

- **The project's words for charter 14,** in a charter file's form (`../../protocol/temper-dir.md`, 3.3): its instructions and its parts, words alone, its settings charter 14 by the file's name. They are the sorts [../triager-acts.md](../triager-acts.md), section 7 gives the stock, as the project wants them: what it calls routine, what it always asks.
- **Read at each of the triager's wakes,** from the revision current then, so a standing role's words follow the landing that changed them. Its period, budget and person stay its own, in the store, and what its acts may do without a person stays the classes', kind 8 (section 5).
- **This takes up** the place [../ways.md](../ways.md), 7.2 keeps free for a standing role's kind, for the triager alone: other kinds follow when the user takes them up.

### 4.5 Already in `.temper/`

Moved before this draft, and kept as they are: the merge and close jobs and the delivery check's time, to hooks ([../hooks.md](../hooks.md)), with kind 4's `merge_job`, `close_job` and `check_timeout_ms` the fallback for a repository without them; how questions travel, kind 6, to `[defaults] questions`; the ways a project offers, kind 7, to `offer` and `[default]`; what reaches the requester of a way's work, to `[defaults.reaches]` and a way's `[reaches]` ([../ways.md](../ways.md), 5.3).

## 5. What stays

| Setting | Members | Why |
|---|---|---|
| The landing rules, kinds 1 and 2 | all | the floor: what must hold whatever a landing says |
| The classes, kind 8 | all | what reaches a person from work of no way and from standing roles, the triager's repairs among them; the floor's path sets and waits |
| The project's landing, kind 4 | `by`, `batch`, `landing_attempts`, `hook_timeout_max_seconds`, `temper_dir_sign_off`, `copy_idle_ask_seconds`, `live_copies_per_person` | the landing's engine and caps, the owners' sign-off, the people's copies |
| | `wait`, `verification_bound_ms` | how far the project trusts its landing branch: whether goals end at landing, and how long a landing waits for its tiers |
| | `flakes` | the project's, across its repositories: whether a check that passes again counts, for delivery checks and the landing gate alike (`../../domain/forge/judgement.md`, section 4) |
| | `repairs`, its `goal` whole among them | whether work starts without a person, its charter, model and priority, how much of it, and its money |
| | `merge_job`, `close_job`, `check_timeout_ms` | the fallback for a repository without hooks (4.5) |
| | the members designed and not built (`../../domain/landing-settings.md`, 1.1) | placed by the design that builds each |
| Areas, kind 14 | `owner` | people and roles |
| The triager, kind 15 | `owner` | which task triages |
| Follows and dependencies, kinds 12 and 13 | all | relations between projects and their owners |
| The forge's charters, kind 3, and charter words, kind 9 | all | the deployment's |
| The policy and adoption | all | authority, money and identity |

## 6. The landing check

`ci.toml` and `areas.toml` join the files temper's check of `.temper/` judges (`../../protocol/temper-dir.md`, section 8; `../../domain/forge/temper-dir.md`, section 4), each fault `FILE:LINE: why`:

- **`ci.toml`:** its form and `format`; every check kind 5's and kind 4's members have when proposed (`../../domain/landing-settings.md`, 1.1), names and bounds among them; each `workflow` a file under the forge's workflow directory in the tree that lands; a tier's `branch` a branch the repository has, or `goal`; and the repository one where an owner can sign (3.4).
- **`areas.toml`:** its form and `format`; at most 16 areas, as kind 14 holds; each name well formed and unique; each `words` within kind 14's bounds.
- **`ways.toml`'s `[defaults] combine`:** its methods among the forge's, as kind 4's are checked.
- **`.temper/charters/triager.md`:** as any charter file.

## 7. fabrig and dev.fabrig.ai

- **fabrig's `ci.toml`:** project 2's gates and tiers on dev.fabrig.ai, from its kind 5 and kind 4 as they stand when the file is written, read with `temper ctl settings show` and given in the words of the plan's last goal, a change of fabrig's. It lands as code, through its goal, with the user's approval as an owner (3.4).
- **No `areas.toml` yet:** project 2 sets no areas, so the file waits for one.
- **The triager's words:** charter 14's stock text serves until fabrig wants its own.
- **dev.fabrig.ai** takes the gates and tiers from the file at the first start after it lands whose build reads it, at a redeploy the user approves; its kind 5 entry stays as written, ignored, until the settings entries go (section 9).

## 8. Upgrades

- **Files:** `ci.toml` and `areas.toml` are new, at format 1, and a build before them neither reads nor judges them (`../../protocol/temper-dir.md`, section 1), so their landing before the redeploy changes nothing. `ways.toml`'s `[defaults] combine` is a member a format 1 file gains, refused by name by a build before it, so the last good revision holds there (`../ways-temper-dir.md`, section 8): fabrig's `ways.toml` gains it only after dev.fabrig.ai runs a build that reads it.
- **Store:** a repository's revision is a new family beside the project's; a gate's, tier's and landing's record gains the revision it used, absent on every record written before, read as the settings'. Each is a field or family appended by the upgrades rule (`../../protocol/wires.md`, section 6; jig's `protocol/store/layouts.md`). Going back a build means the previous store generation, as for any new family.
- **Settings:** no kind or member moves or goes in this draft (3.3), so every stored value reads as today.
- **Clients:** the settings page's file-held rows and the project's waiting revision are new fields; a client at the older layout is refused by name and reloads or upgrades (`../../protocol/wires.md`, section 9).

## 9. Later

- **The settings entries go:** kind 5, kind 4's `combine`, `gate_retries`, `gate_timeout_ms` and `tier_retries`, and kind 14's `name` and `words` leave the store once every deployment temper reads from carries its files, each by an upgrade that writes its file's change for a person to land first.
- **A floor rule naming a workflow gate,** and the workflows a gate runs guarded with it, so that an owner can require a gate and its workflow whatever a landing says, without a rule by path.
- **Gates and tiers taken live,** at the revision's read rather than the next start.
- **The project's words** (kind 10) and a follow's check, as files.
- **Other standing roles' words** in `.temper/charters/` (4.4).
