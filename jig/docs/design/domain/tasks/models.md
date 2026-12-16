# A task's models

An agent task's LLM choice, what its runs' LLMs are, and the LLM account
its runs keep: two of a task's fields (`README.md`, section 3), kept here
since they are a concept of their own; and the phases of its charter's
models, which give each member its choice leaves, run by run.

## 1. Its LLM choice

An agent task's **LLM choice** is what its runs' LLMs are: four
**members**, the first runs' main and sub-agents and its `later`'s, each
named or left, and an optional account.

- *main:* left, or a configured model, an effort among those the model
  declares (`../../protocol/configuration-engine.md`, section 1) and a
  speed (below); its runs use
  it, and their check holds its most costly completion, at that speed's
  prices (../authority-checks.md, 1.3);
- *sub-agents:* left, or the models its runs' sub-agents may use, each
  with an effort and a speed, among which smith chooses within a run
  (smith's `domain/run.md`, 5.3); a list named empty names none, so a
  sub-agent runs on its run's main;
- *account:* optionally, one LLM account its creator wants in
  particular, within the account's uses (../accounts-uses.md, 1.3);
- *later:* optionally, a main and sub-agents of its own, each left or
  named as the first's are, which every run whose reasons hold no
  `first` takes (`messages.md`, 6), the first members going to the runs
  of its first activation (7). It names no account: the task's
  preference covers both. A `later` naming neither member is no
  `later`.

**What a choice names is its own; what it leaves is its charter's,** at
each run's check, for that run's phase (7). A main it names is never
moved and waits for an account of its LLM provider, saying why; sub-agents
it names are its runs', an empty list naming none. A choice naming no
member and no account is no choice, kept as none, so that a task given
none and one whose choice names nothing are one task. A choice stored
before members could be left names every member, and reads so
(`../../protocol/store/records.md`, 1).

**A choice refused whole names a model:**

- *On a charter that resumes* (`messages.md`, 6), a task takes no `later`:
  a batch or an amendment giving one there is refused as `Llm` with the
  fault `Charter`, naming the `later`'s main, else its first sub-agent,
  else the first of the charter's order; a run of a task whose charter
  has come to resume since takes its first members (7).
- *On an executor that runs no model,* a procedure's, a person's or a
  job's, a choice is refused as `Llm` with the fault `Procedure`, naming
  its first named model: its main, else its first sub-agent, else its
  `later`'s main, else that's first sub-agent. One naming no model but an
  account is refused as `Account` with `Provider`, naming the account,
  since no LLM provider runs that executor; one naming neither, only an
  empty list, is no choice.

## 2. Efforts

**An effort belongs to its model and is identified by its declared name,**
not its place in a list. A positional input names the effort in the
catalogue that interprets the request. Admission must find that name in
the bound charter's model too: the newest version for creation, the
task's version for a replacement choice. An explicit choice of a model
without efforts names no effort; this is not permission to choose the
first level when levels are added. A new positional choice may omit the
effort only if neither the catalogue model nor the bound model declares
levels. These rules apply independently to each named main and
sub-agent, the first members' and the `later`'s. A member left is
different: it takes its charter's at each run, with the effort its
charter's list selects (4, 7). The task keeps the
admitted names of its named members with its choice
(`../../protocol/store/records.md`, 1).
Its run, its saved state and its document read those names, even if a
level has since left the catalogue. An authority-only amendment does
not readmit the effort under today's declaration. A replacement choice
is compared by meaning: the same position can name a different effort,
and the same effort can arrive at a different position. A prepared run
keeps its own selection until it ends (../engine/settings.md, 4).

## 3. Speeds

A model's **speed** in a choice, its main's, each sub-agent's and
its `later`'s alike, is one of the faster speeds the model declares,
by its own name and never an `also` (../engine/settings-catalogue.md,
1), or `standard`, or none. A name or `standard` is taken as it is;
none takes the speed the charter's resolution gives the model: the
charter's speed for it in the run's phase's lists (6), its order's
first, then its sub-agents', else in the other phase's, else the
model's default speed, else the provider's standard speed
(../engine/executors.md, 1). It is kept by
its name, at most 32 bytes, never by its position among the model's
speeds, so that a reordered list moves no choice. It is checked as an
effort is, against the speeds its model declares in the charter
version the check reads (../engine/settings.md, 3): at a batch, the
newest; at an amendment, the task's; at a move, the newest, a task
whose named speed the newest version's model doesn't declare staying
on its revision (../engine/settings.md, 4); and on a restore, the
task's. `standard` and none always pass. A speed its model doesn't
declare is refused as `Llm` with the fault `Speed`, naming the model;
a client words it with the model's speeds, which `me` carries
(`../../client/domain/contract/documents.md`, 1). A faster speed costs
more, and only a choice, a charter or a model's default asks for one:
nothing else in the core chooses it.

## 4. Given or not

Its creator gives it, or a template does
(`../../protocol/configuration-templates.md`, 1), each model it names
within the task's authority (../authority.md, section 3). A task given
none keeps none, leaving every member to its charter: each of its runs'
checks takes its models from its charter's phase that run takes
(6, 7), within its authority, its main the first of that phase's order
it can use (../accounts-uses.md, 1.3); each takes the effort its
charter's list selects for it, or else
its model's default (`effort`, `../../protocol/configuration-engine.md`, section 1),
or none where it declares none, which leaves its LLM provider's default,
and the speed its charter's resolution gives the model in that list. A
member a choice leaves is taken the same way, member by member (7). Its
document shows what its next run would take
(`../../client/domain/contract/documents.md`, 1).

**Checked member by member.** A named member, the `later`'s as the
first's, is checked within the task's authority at its batch or
amendment, within the models its charter offers
(../engine/settings-catalogue.md, 1) and their declared efforts and
speeds at each run's check, and again on a restore. A main it leaves is
checked per phase (7).

**Kept whole.** A task keeps the choice it was given, and only an
amendment changes it, whole, its `later` with it (`changes.md`): one
giving a choice without `later` leaves the task none, and one naming no
member and no account clears the task's, leaving every member to its
charter; an amendment giving no choice keeps it.
Configuration templates choose models, efforts and speeds, each member
optional as a task's are; they never name an account. Runtime requests
supply the optional account preference.

## 5. Its account

A task's **account** is the LLM account its runs use for its main model's LLM
provider, chosen at its first run's check and kept from run to run,
so that a conversation stays on one account's cache and replay, until
a change of its payer or of that LLM provider chooses again
(../accounts-uses.md, 1.3), as its first run to take a `later`, its
choice's or its charter's (7), on another LLM provider does. The accounts its sub-agents use are each run's,
recorded in its claim (../engine/executors.md, 1, step 3). This kept number is separate
from the creator's optional preference. Only a successful claim changes it,
in the same decision as its reservation and phase; a refused claim leaves
it unchanged, and clearing the optional preference alone retains it.

## 6. A charter's phases

A charter's models are three lists (../engine/settings-catalogue.md, 1;
`../../protocol/configuration-engine.md`, section 1): its **order**, its
main model then its alternatives, with **the rest** after them where it
takes it, which a run's main falls back through; its **sub-agents**
(`subagents`), absent or a list, the models its runs' sub-agents may
use; and its **later** (`later`), absent or an order and a sub-agents
list of its own, which the rest follows too. A **phase** is one order
and its sub-agents, which a run takes (not a task's phase of
`lifecycle.md`).

- **A run's phase.** A run whose reasons hold `first` (`messages.md`, 6)
  takes the **first phase**: its charter's order and sub-agents. So does
  a run that continues a kept park, or a retry, whose reasons keep
  `first`. Any other run takes the **later phase** where its charter has
  a `later` and its runs don't resume; without a `later`, every run takes
  the first phase. The charter is the run's revision's version
  (../engine/settings.md, 3), so a task moved to a revision whose charter
  gains or loses a `later` takes it from its next run.
- **A charter that resumes keeps its `later` and doesn't take it:** every
  run of it takes the first phase, as a task's own `later` isn't taken
  there (1). No settings check refuses a charter for holding both, so
  that an overlay naming `resume`, or a release whose charter gains a
  `later` under a deployment's `resume`, stops no start and refuses no
  change; and no check of a task reads its later phase (7).
- **A phase's sub-agents.** The first phase's are the charter's
  `subagents`; the later phase's are the `later`'s `subagents`, else the
  charter's, so a charter naming its sub-agents once has them on every
  run. A list is exactly those models, whatever the order holds, a model
  in both at its own effort and speed in each; the rest doesn't extend
  it, and an empty one gives none, so a sub-agent runs on its run's main
  (smith's `domain/run.md`, 5.3). With no list, a phase's sub-agents are
  its order's models but its main, as a charter with one list had them.
- **A phase's named part** is its order's named models and its
  sub-agents list, each record as its list gives it: what a run of that
  phase carries of its models (8), and what an application's judging of
  a charter counts for that phase's runs (temper's
  `temper/docs/design/domain/agent/room.md`, 4.3). A model of the rest,
  or one only the other phase names, is beyond it.

## 7. Members left to its charter

What a task's choice leaves, its charter gives, at each run's check,
for that run's phase (6); a task given no choice leaves all four
members.

- **A run's members.** A run whose reasons hold `first`, or any run of a
  charter that resumes, takes each member its choice names, else its
  charter's first phase's. Any other run, a **later run**, takes each
  member, main and sub-agents apart, from its choice's `later` where
  that names it, else from the choice's own first member where it names
  that, else from its charter's later phase, which is its first phase
  where the charter has no `later`:

  | The choice names | A first run takes | A later run takes |
  |---|---|---|
  | nothing | the charter's first phase | the charter's later phase |
  | a main | that main; the charter's first sub-agents | that main; the charter's later sub-agents |
  | sub-agents only | the charter's first order; those sub-agents | the charter's later order; those sub-agents |
  | a `later` main only | the charter's first phase | that main; the charter's later sub-agents |
  | a main and a `later` main | that main; sub-agents as named, else the charter's first | the `later`'s main; its sub-agents, else the choice's, else the charter's later |

  So a choice naming a main for its first runs alone runs it on every
  run, and one naming only sub-agents keeps its charter's order, and its
  fallback, for its main. The charter is the run's revision's version
  (../engine/settings.md, 3), so a task moved to the newest settings
  takes the newest charter's for what it leaves
  (../engine/settings.md, 4).
- **A main left** is taken at each run's check from its run's phase's
  order, within its authority, by the ladder of ../accounts-uses.md,
  1.3: where its creator named an account, the first of that account's
  LLM provider it allows; else the first of its kept account's LLM
  provider; else the first with an account usable now; else the first
  with an account serving its payer; else the order's first, waiting.
  So a task keeps its account across its phases where its later order
  has a model of that provider: one that ran its first phase on Opus 5.5
  `xhigh` with a Claude account runs its later on Opus 5.5 `high` with
  the same account, and one held to a ChatGPT account runs each phase on
  that phase's first OpenAI model. A phase whose order has no model of
  its creator's account's LLM provider waits for that account, as one
  whose LLM provider has changed does (../accounts-uses.md, 1.3). A
  later run whose main is of another LLM provider chooses its account
  again (5).
- **Sub-agents left** are its run's phase's (6), within its authority,
  each at its list's effort and speed, in order: the phase's list where
  the charter gives one, else the phase's order's models but the run's
  main, whether its choice or its charter gave that main. Each whose LLM
  provider the run's check takes no account for is left out of that
  run's models (../accounts-uses.md, 1.3, *Its sub-agents*); none left
  leaves the run's sub-agents its main.
- **Checked per phase.** At its batch and at an amendment, a main its
  choice leaves is checked for each phase a run of it can take whose
  main falls to the charter: the first where the choice names no main;
  the later where the charter has a `later` and its runs don't resume,
  and the choice names neither a `later` main nor a main. Its authority
  must allow one model of that phase's order, else it is refused as
  `Llm` with the fault `Authority`, naming that order's first. A move to
  the newest revision (../engine/settings.md, 4) checks the same against
  the newest charter, its named members as 4 says, a task failing either
  staying on its revision. A restore reads it as before: a member a
  move or a restore finds named stays checked though its phase has
  become one no run takes.
- **Its document** (`../../client/domain/contract/documents.md`, 1) shows
  what its next run's check would take, phase by phase, each member as
  that run would take it and marked where its charter gave it, since a
  member named can equal its charter's. Once its reasons hold no
  `first` and a later run is taken, it shows the later run's members,
  with no `later`; otherwise the first run's, with the later run's
  beside them as its `later` where a later run's members can differ:
  where its charter has a `later` or its choice does, and its runs don't
  resume. It shows none where its next run's main is left and its phase
  has no model an account serving its payer can run, and no `later`
  where the later run's main is left and likewise, so that a client
  names no model a run can't take.

## 8. What a run carries

- **Its main,** wherever it comes from, its choice or its phase.
- **Its sub-agents within its phase's named part** (6), by name, in the
  order its task's choice or its charter's phase gives them
  (../hosts/charters.md, 3).
- **A sub-agent beyond it,** one its task's choice names from the rest or
  from the other phase alone, is one of its models beyond the named,
  reached at a sub-agent's call, where its charter takes the rest and
  grants sub-agents; otherwise it is left out of that run, as one with
  no account is.

## 9. Later

- **A choice per kind of wake,** if two phases prove too coarse
  (`README.md`, section 8, *Later, for parts*).
- **The rest after a charter's sub-agents list,** if a deployment asks for
  it: today a list is exactly its models.
