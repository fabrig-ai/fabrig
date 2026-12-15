# A task's models

An agent task's LLM choice, what its runs' LLMs are, and the LLM account
its runs keep: two of a task's fields (`README.md`, section 3), kept here
since they are a concept of their own.

## 1. Its LLM choice

An agent task's **LLM choice** is what its runs' LLMs are:

- *main:* a configured model, an effort among those the model
  declares (`../../protocol/configuration-engine.md`, section 1) and a
  speed (below); its runs use
  it, and their check holds its most costly completion, at that speed's
  prices (../authority-checks.md, 1.3);
- *sub-agents:* the models its runs' sub-agents may use, each with an
  effort and a speed, among which smith chooses within a run (smith's
  `domain/run.md`, 5.3);
- *account:* optionally, one LLM account its creator wants in
  particular, within the account's uses (../accounts-uses.md, 1.3);
- *later:* optionally, a second main model with its effort and speed and the
  sub-agents' models with theirs, which every run whose reasons hold no
  `first` takes (`messages.md`, 6), the first choice going to the runs of its first
  activation. It names no account: the task's preference covers both.
  Without it, every run takes the one choice. A task whose charter resumes
  takes none (`messages.md`, 6): a batch or an amendment giving one there is refused as
  `Llm` with the fault `Charter`, naming its main model, and a run of a task
  whose charter has come to resume since takes the first choice.

## 2. Efforts

**An effort belongs to its model and is identified by its declared name,**
not its place in a list. A positional input names the effort in the
catalogue that interprets the request. Admission must find that name in
the bound charter's model too: the newest version for creation, the
task's version for a replacement choice. An explicit choice of a model
without efforts names no effort; this is not permission to choose the
first level when levels are added. A new positional choice may omit the
effort only if neither the catalogue model nor the bound model declares
levels. These rules apply independently to the main and each sub-agent
in the first and later choices. A task given no LLM choice is different:
it continues to take its charter's defaults (below). The task keeps the
admitted names with its choice (`../../protocol/store/records.md`, 1).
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
charter's speed for it, else the model's default speed, else the
provider's standard speed (../engine/executors.md, 1). It is kept by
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
(`../../protocol/configuration-templates.md`, 1), each model within the task's
authority (../authority.md, section 3). A task given none keeps none: each
of its runs' checks takes its models from its charter, within its
authority, the first it can use its main and the others its sub-agents'
(../accounts-uses.md, 1.3); each takes the effort its charter selects, or else
its model's default (`effort`, `../../protocol/configuration-engine.md`, section 1),
or none where it declares none, which leaves its LLM provider's default,
and the speed its charter's resolution gives the model. Its document shows what its next run would take
(`../../client/domain/contract/documents.md`, 1). A batch or an amendment that
leaves such a task with an authority allowing none of its charter's
models is refused, naming the charter's first.
A `later` is checked as the first choice is, model by model: within the
task's authority at its batch or amendment, within its charter's models
and their declared efforts and speeds at each run's check, and again on a restore.
A task keeps the choice it was given, and only an amendment changes it,
whole, its `later` with it: one giving a choice without `later` leaves the
task none (`changes.md`).
Configuration templates choose models, efforts and speeds; they never name an
account. Runtime requests supply the optional account preference.

## 5. Its account

A task's **account** is the LLM account its runs use for its main model's LLM
provider, chosen at its first run's check and kept from run to run,
so that a conversation stays on one account's cache and replay, until
a change of its payer or of that LLM provider chooses again
(../accounts-uses.md, 1.3), as its first run to take a `later` on another LLM
provider does. The accounts its sub-agents use are each run's,
recorded in its claim (../engine/executors.md, 1, step 3). This kept number is separate
from the creator's optional preference. Only a successful claim changes it,
in the same decision as its reservation and phase; a refused claim leaves
it unchanged, and clearing the optional preference alone retains it.

## 6. Open questions

None beyond `README.md`, section 8.
