Contract: temper's parts on jig's channel between its engine and a worker, their payload version, limits and a git identity's value; workers of other builds depend on it. Their form is [`worker-wire-v1.schema`](../../../crates/temper-protocol-worker-wire/schema/worker-wire-v1.schema).

# temper's parts on jig's channel

What temper carries on the
channel between its engine and a worker: its parts inside jig's records,
under its wire's version (`wires.md`), and a git identity's value inside a credential
grant. The channel is jig's (jig's `protocol/channel/README.md`), and this
document does not repeat it. It covers where temper's parts cross, the
payload version, each part field by field, a git identity's value, the
translation between the parts and the roots, the limits, and how they are
tested. What is open is listed in [`unbuilt.md`](unbuilt.md).

## 1. In one page

- **jig's records, temper's bytes.** temper's parts ride in jig's records
  as the application's bytes, which jig's components never read (jig's
  `protocol/channel/README.md`). temper's protocol layer encodes them before
  a record goes down or up, and decodes them before a root sees the
  record, so each root routes typed values only.
- **Its parts and one value:**
  - **down,** in an assignment: the workspace items, with each
    repository's optional saved-work branch;
  - **up,** beside a run's answer: landed heads and replay conflicts,
    repository and documents saves, files left in to-hand, and a failed
    preparation's repository and reason;
  - **down,** with a resumed run's answered calls: each delivery's
    evidence, smith's record of the delivery's reply (section 2);
  - **beside a grant:** a git identity's value, one secret in jig's
    credential grant (section 6);
  - **up, in the hello:** the bases the worker keeps, each by its
    remote and head (`../domain/worker/README.md`);
  - **up and down, an ask and its answer** (jig's
    `domain/hosts/README.md`): a run's goal's reds, asked as its checks
    start, and a check's results, reported as it ends, `Ask` and
    `Answer` (`../domain/forge/README.md`); and whether the
    dependency an early producer started from at a head has landed,
    asked when its delivery or save finds that head unreachable
    (`../domain/worker/checkout/README.md`);
    and a push's admission, asked before each push of a repository
    whose item asks it (`../domain/worker/checkout/README.md`;
    `../domain/forge/README.md`).
- **One record codec,** `temper-protocol-worker-wire`, generated from a
  schema, its version `wire::VERSION` (section 3). The engine and worker
  use one adapter, `temper_service_core::worker_parts`, between its typed
  records and the hand-written `temper-domain-parts` values. The shared
  workspace does not carry the copy compatibility flags of wire `Items`.
- **One vocabulary for the workspace and terminal reports.** The engine
  builds a shared `Workspace` from its internal `ForgeWorkspace`; the
  worker takes a `Workspace` and reports `Work` and `Preparation`. The
  engine reduces the decoded reports to its own `Parts`. Both directions
  name a repository by the deployment's tag.
- **Checkout addresses bind on send.** The engine domain names the forge,
  owner and repository for each repository or documents checkout. The
  engine's protocol layer makes the remote from that forge's `git` base
  and fills its optional Git program from the live forge table. The wire
  carries only that resolved pair (section 4); workers need no forge
  configuration.
- **The adapter handles typed records, not routing.** Each service still
  selects the named parts and applies its byte admission rules. The
  composed system world skips jig's wire round trip (section 7).
- **Bounded by temper's limits,** which give jig's channel the largest
  item, left and saved work, preparation and identity value, and by
  smith's, which give it the largest evidence, each within the ceiling
  jig's schema sets (section 8).

## 2. Where temper's parts cross

```
engine's root      Assignment { workspace: ForgeWorkspace, confined, … }          Link::Up { up, parts: Parts }
  ▲                                                                       ▲
engine's routing   binds checkout references; Workspace → Items          Left, Saved, Preparation → Work, Preparation → Parts
  ▲ jig's Part { token, bytes }                                           ▲
jig-protocol-engine-workers  ◄──── the worker's link, jig's channel ────►  jig-protocol-worker-link
  ▼ jig's Part { token, bytes }                                           ▼
worker's routing   Items → Workspace                                      Work, Preparation → Left, Saved, Preparation
  ▼                                                                       ▼
worker's root      Event::Assign { assignment, items }                  Request::Answer { answer, work, preparation }
```

| Part | In jig's record (jig's `protocol/channel/records.md`) | Way | temper's record | The engine's side | The worker's side |
|---|---|---|---|---|---|
| the run's mode and workspace items | the assignment's `workspace.items` | down | `Items` | workspace projected from `Assignment.workspace` and the mode fixed at the claim; checkout references bound for the send | `Workspace` with resolved checkout addresses, the attempt's mode and per-repository save destinations |
| what a run left | an answer's `work.left` | up | `Left` | `Parts.pushed` and `Parts.copy` | `Work.landed` and `Work.replayed` |
| what it saved and could not hand | an answer's `work.saved` | up | `Saved` | `Parts.saved`, `Parts.documents` and `Parts.copy` | `Work.saved`, `documents`, `unhanded` and `unhanded_more` |
| a failed preparation | a failed answer's `unprepared`, `permanent`'s `resource` | up | `Preparation` | `Parts.preparation` | shared `Preparation` |
| a git identity's value | a grant's `value`, from the application's table | down | `Identity` | the identities' table | the worker's identities' table |
| the bases the worker keeps | the hello's `application` | up | `Bases`, each a `Base`: the remote and the head; at most 256, the most recently warmed first | the worker's bases, for its warm jobs' catch-up (`../domain/worker/README.md`) | the checkout's bases (`../domain/worker/README.md`) |
| a delivery's evidence | an assignment's `answered` calls: a delivery answer's `evidence` | down | smith's channel record of the delivery's reply | opaque | the worker's routing |

- **The routing encodes and decodes bytes** with `temper-protocol-worker-wire`;
  the shared adapter maps its typed records (section 7).
- **A delivery's evidence** is the one part not in
  `temper-protocol-worker-wire`: temper's evidence is smith's channel
  record of the delivery's reply (smith's `protocol/channel.md`, section
  3), encoded and decoded with smith's codec by the worker's routing,
  and decoded on the worker against the outcome the engine committed:
  one that does not decode or disagrees refuses the start as invalid
  (`../domain/worker/README.md`). The engine keeps it as bytes.

## 3. The payload version

- **`temper-worker-wire` is a wire** (`wires.md`, section 2): its family,
  in `temper-protocol-worker-wire`, covers every encoding of temper's
  carried on the channel: the workspace items with per-repository
  saved-work branches, the left and saved work, the preparation, a job's
  spec, a git identity's value and the hello's bases. A delivery's evidence is smith's
  record, under `smith-channel`'s version.
- **Checked at the opening.** The services give both channel components
  its `Spoken` statement as they make them, and a worker whose layout
  of it gives the engine no plan is refused with *wires* before any
  part crosses (jig's `protocol/channel/wires.md`, 3).
- **Its version is frozen** (`wires.md`, 3.1), at 12, its schema's
  header's: a change to one of these encodings changes its layout
  alone, with no old text kept, and the engine converts each part
  between its layout and the worker's (`wires.md`, 6).
- **`Items` is `versioned`,** so a worker tells items of another version
  from items that do not decode, and refuses them for their version
  (`wires.md`, section 5).

## 4. Down: the workspace items

The assignment's `workspace` (jig's: the workstream and the items)
carries one `Items` record when the run has workspace content or requires
confinement. With no workspace content a confined run takes mode-only
`Items`: `confined` is true, the repositories are empty and there are no
other workspace items. An unconfined run with no content needs no part.
Only the mode crosses the wire, never the reach. Jobs send it false and
ignore it on receipt. The adapter sets all four compatibility flags
(`read_goals`, `read_offer_wake`, `offer_answers`, `check_offer_way`) if
any repository is a copy. The shared workspace does not keep these flags.

The schema defines field order, variants and bounds. Repository values
map as follows:

| Field | From the engine (`ForgeRepository`) | Shared `Repository` |
|---|---|---|
| `tag` | `tag`, the deployment's tag: the forge's number and the repository's id, packed (`../domain/forge/adoption/README.md`) | `tag`, echoed in what landed |
| `name` | `name` | `name`: the directory, one path component, unique in the workspace |
| `remote` | the reference names `provider.forge`, `owner` and `name`. Routing takes the referenced forge's `git` base, `/`, the owner, `/`, the repository name, `.git` | `address`'s resolved remote, opaque to the checkout; the git component's URL |
| `git` | the referenced forge's git program, including the machine's fake `git` for the playground (configuration/file.md), or none if the forge uses the worker's git | `address`'s resolved program, or none for `workers[].git` |
| `start` | `ForgeStart`, with `PublishWays` projected to a pinned `Commit` | `Start`; `Merged` carries its dependency heads in order, and `Replay` carries the exact old and new bases |
| `access` | `PublishWays` gives `CreateOnly` for its branch; otherwise nonempty prefixes give `Prefixes`, a push branch gives `Writable`, and neither gives `ReadOnly`. On a writable copy, the expected push head is the copy's head and `offer` names the offer branch and its expected head. | `Access`, with separate leases for the writable branch and its offer, if any |
| `identity` | `identity`: the number of the forge's git identity, the credential jig grants the attempt (credentials-git-identities.md, section 1) | `identity`, the grant's number in the application's table |
| `account` | made by the routing, on a GitHub forge: the `account` of the entry in the forge's identity value, as the routing last made it (section 6), whose `account_login` equals `owner`, compared ASCII case-insensitively; none when no entry matches, and none on Forgejo | `account`, by which the worker's routing picks the identity's entry for each git operation on the repository (section 6) |
| `save` | this repository's destination when `run.policy.resume` is set or the item is a copy | `Repository.save`, an optional `SaveDestination` bounded by the branch-name limit |

- **Ids** are the full object id in 32 bytes: a SHA-256 id as it is, a
  SHA-1 id followed by twelve zero bytes.
- **Existing producer work.** `landing` is independent of `expected`. On a
  branch start the worker fetches its tip once per hold, and an unchanged
  head not contained in it is delivered through an actual guarded push
  (`../domain/worker/checkout/README.md`). A missing landing branch fails
  preparation. On a merge start it marks a producer's, which first asks
  whether its branch contains the base: if so it goes on as a branch or a
  saved start does, and if not its tip is not fetched. This field changes
  only fresh assignments; stored heads, receipts, delivery evidence and
  resumed conversations keep their encoding.
- **The task's own delivery.** `delivered` is the head of the task's
  last checked push to its push branch: the engine's item for a
  delegate of a change carries the change's `last_checked` where its
  `last_checked_by` is that task (`../domain/forge/change/README.md`), and every other item none. It is a full object
  id, as the other heads, and independent of `expected` and `landing`:
  it requires nothing of the remote, and the worker takes it as
  evidence only where its prepare fetched the push branch at that head
  and starts on it (`../domain/worker/checkout/README.md`). `Writable` gains it last, its default
  none, with no version move (`wires.md`, 3.1): to a worker whose layout
  lacks it, an item whose `delivered` is none goes down as it was, and
  one that names a head is refused at the engine as untranslated, and
  waits for a worker that reads it (`wires.md`, section 5). Only an assignment
  carries it, never a message to a running attempt, so the change is not
  breaking.
- **A named pin.** `pin` is the commit prepare points
  `refs/temper/landing` at in place of the head the delivery replaces
  (`../domain/worker/checkout/README.md`). A repair can pin the base in
  its landing receipt; a copy pins its base, and a finish job pins the
  base for its check. An item naming a pin needs no `landing`. The pin is
  a full object id independent of `expected` and `delivered`. `Writable`
  gains it last, its default none, with no version move (`wires.md`,
  3.1): to a worker whose layout lacks it, an item whose `pin` is none
  goes down as it was, and one that names a commit is refused at the
  engine as untranslated, and waits for a worker that reads it
  (`wires.md`, section 5). Only an assignment carries it, so the change
  is not breaking.
- **Admission asked.** `admit`, on `Repository`, asks the worker to
  have each push to the repository admitted by the engine first
  (`../domain/worker/checkout/README.md`). It is set for writable,
  prefix and create-only access, not for read-only access. A finish job
  with an expected head uses the writer lease it already holds instead
  of asking again. `Repository` gains it last, its
  default false, with no version move (`wires.md`, 3.1): to a worker
  whose layout lacks it, an item that asks is refused at the engine as
  untranslated, and the work waits for a worker that reads it
  (`wires.md`, section 5), as a close's `JobSpec.refusal` does.
- **Saving.** A repository's `SaveDestination` is a branch, not a
  request to save. The engine sets jig's `RunAssignment.save`, the hub's
  request to save unfinished workspace work before release, when
  `run.policy.resume` is set (even on the first attempt) or the documents
  item is writable. The worker keeps repository destinations only when
  jig requests saving and the access is writable or prefixes. The worker
  requests a terminal save if a destination remains or documents are
  writable. A mode-only part opens no checkout and requests no save.
  Merge starts can save both parents, but not unresolved conflict markers
  (`../domain/worker/README.md`).
- **Other save and resume values.** smith's `Charter.resume` selects
  conversation continuity; `Grants.save` allows the unchecked `save`
  tool for the main agent, only with the delivery grant, not a terminal
  save. The engine's internal saved-start tags select which repositories
  start from their saved work; there is no tag-list field in `Workspace`.
- **One checkout address pairs the remote and the program.** For
  documents the reference names the home repository, not the local
  documents directory. The codec writes only resolved addresses and
  reads the remote and program back as a pair. The identity and account
  fields select the credential independently; its value travels in the
  grant (section 6).
- **A forge's git program is local.** It is a path on the engine's
  machine, so a forge that names one serves workers on that machine
  alone, as a fake forge's listener is loopback's (setup/playground/README.md):
  standalone's worker or the cluster's workers. Forges serving a worker
  on another host must omit the program so the worker uses its own git
  (configuration/file.md).
- **Checked at the worker's entrance:** names, remotes, programs and
  branches within its limits, a program that is not an absolute path,
  and a repository named twice are refused as an
  invalid start that names the item (`../domain/worker/README.md`), as are
  items that do not decode (`channel.md`, section 7).

## 5. Up: what a run left

What a run left, what it saved and why its workspace could not be
prepared go beside its answer, in jig's answer record: `left` and
`saved` in the answer's work (ended, parked or failed), and the
preparation in a failed answer whose preparation is permanent. A
refusal carries none. Repository reports use deployment tags.

The schema defines the records and variant order. Their contents are:

- **`Left.landed`:** each repository a run's pushes landed in, by tag,
  ascending, with the last commit landed there, the head a pull request
  is to show. `checked` is false when that commit came by an unchecked
  save, true otherwise (`temper-worker-wire` 7; a `Landed` of 6 reads as
  checked, and going down to 6 drops it).
- **`Left.replayed`:** each replay that conflicted and kept the old copy,
  with its repository tag and conflict paths. The adapter reserves room
  for all report tags before fitting paths in report order. Each report
  keeps a prefix of whole paths; a tag still crosses if none of its
  paths fit.
- **`Saved.repositories`:** each repository's save outcome, in assignment
  order, with its tag and whether it started from saved work. A separate
  `Saved.documents` can report the documents save independently.
  An `explained` landing carries the push reason and the diagnostic tail
  with its byte cut count. The `workflows` push reason means GitHub
  refused a push touching workflows because the App lacked permission.
- **`Saved.unhanded`:** entries left in to-hand, each with its name and
  why it was not handed. A `refused` entry carries the refusal's words;
  `unhanded_more` counts further entries not listed. A documents outcome,
  unhanded entries or a nonzero overflow count can produce a `Saved` part
  even when the worker reports no repository save.
- **`Preparation`:** a permanent failure to prepare, naming the
  repository by tag. A transient failure has no resource part; jig's
  class says it.
- **By tag, never by place.** The engine's routing holds no state, and an
  answer may reach an engine that restarted since it made the
  assignment, so a part must name its repositories itself. The worker's
  root keeps each run's items, tags and starts included, until the
  engine has its answer, and names each repository in `Saved` and
  `Preparation` by tag. Only `Saved` reports whether it started from
  saved work: a saved start or a merge onto its save branch counts.
  `PushFailure.repository` is a workspace position, not a tag.
- **Into the engine's `Parts`:** `Parts::from_work` reduces the decoded
  reports in `temper-engine-domain-boundary`:
  - `pushed`: each `Landed`, with its tag, commit and check status;
  - `saved`: no `Saved` part preserves the previous saved-start tags.
    A present `Saved` always decodes to a present repository list in
    `Work.saved`, even if empty. An empty list clears the previous tags
    unless the part carries a documents outcome, unhanded entries or a
    nonzero overflow count; those report-only saves preserve the tags.
    A nonempty list replaces the tags with those of rows that landed or
    started from saved work;
  - `documents`: the independent documents save outcome;
  - `copy`: every repository save outcome, even when its tag is not
    retained in `saved`, plus replay conflicts, unhanded entries and their
    overflow count. A documents outcome alone does not make `copy` present;
  - `preparation`: from `missing`, the repository's tag and what the
    forge lacks; from `refused`, its tag and that the forge refused the
    identity; from `conflicted`, its tag and the head that did not merge
    into a base with heads merged in (`../domain/worker/checkout/README.md`).
    The root reports them as a fact of the attempt
    (`../domain/README.md`), and gives a conflict to the change
    whose producer the run is (`../domain/forge/change/README.md`).

## 6. A git identity's value

One secret of jig's credential grant (jig's `protocol/channel/README.md`,
section 7), from the application's table:

```
record Identity { kind: Kind  login: text  name: text  email: text }
enum   Kind     { forgejo: Token, github: Entries }
record Token    { token: secret }
record Entries  { entries: list Entry }
record Entry    { account: u64  account_login: text  token: secret }
```

- **Versioned twice:** by `temper-worker-wire`'s frozen version
  (section 3), and by its kind, so a worker tells Forgejo's value from
  GitHub's before it reads a token.
- **Forgejo's** is one token, the forge's `GitToken` record, with the
  bot's login, the `User` record's (credentials.md, 2.1, and credentials-git-identities.md, 1).
- **GitHub's** is a list of entries, one per installation with a
  token, at most `forges.installations` (configuration/limit-settings.md),
  in the order of their installations' ids: the installation's account
  id and login, and its token. The tokens are those the GitHub forge
  mints, held in memory only and never stored; the login is
  `x-access-token`. No entry carries its expiry: the grant's validity,
  the earliest of them, bounds the value whole (credentials-git-identities.md, section
  1).
- **Its other fields** are the login, and the author's name and email:
  on Forgejo the forge's record's bot (../domain/forge/adoption/README.md); on GitHub the
  login above and the author the App's bot (../domain/forge/adoption/README.md),
  `<slug>[bot]` and `<id>+<slug>[bot]@users.noreply.github.com`,
  `<slug>` the `AppSlug` record's and `<id>` the `User` record's. The login holds no `:` and no
  control byte; the name and the email are not empty and hold no NUL,
  newline, `<` or `>`.
- **Generations.** Each change of value is a new generation, strictly
  increasing per number: a Forgejo forge's `GitToken` replaced; on
  GitHub, each change of its entries, a token minted or renewed, or an
  installation deleted, suspended or no longer accepted (../domain/forge/adoption/README.md).
  Generation 1 at each start, on GitHub at the forge's first
  `Connected` (credentials-git-identities.md, section 1).
- **On the engine:** the routing encodes the value at start and at each
  new generation into the identities' table, as one secret held by
  number and generation, the two newest kept (credentials-git-identities.md, section
  1); `jig-protocol-engine-workers` fills it in as a grant's `value`,
  through the routing, converting it to the channel's worker's layout
  of `temper-worker-wire` at each send by its `Grant` root's Keep plan
  (`wires.md`, 6), so the table holds the engine's own layout alone.
- **On the worker:** `jig-protocol-worker-link` takes the value out with
  its table, the application's, its number and generation; the routing
  decodes it and keeps it in the worker's identities' table, at most the
  two newest generations of each, so that a push in flight across a
  change ends on the value it began with. With each operation that names
  the identity, the routing hands the git component one token, its login
  and the author: Forgejo's token, or on
  GitHub the entry whose `account` is the repository's item's `account`
  (section 4). With no such entry the operation fails `Refused` without
  running git, named "temper's App is not installed on the account
  owning <name>", `<name>` the item's (section 4); a base's
  operation names no item, and says "this repository". A
  value that does not decode, or breaks a field's rule, is dropped and
  counted; an operation that needs it fails `Broken`.
- **Shown nowhere.** The record's `Debug` shows each token's length only
  (skein-lib's `Secret`, the schema's `secret`); the login and the author
  are not secret. No root, fact, store record or log holds the value.
- **Its size** must fit jig's bound on a grant's value (section 8), which
  the start checks for the largest identity a kept forge can have, its
  login and author at their bounds (configuration/file.md); a
  GitHub forge's grows with `forges.installations`. A GitHub entry's token is bounded
  by the forge component's `token_bytes` (configuration/limit-settings.md),
  not by Forgejo's token's bound, so that the list fits jig's bound.

## 7. Translation

`temper_service_core::worker_parts` is the shared adapter between
`temper_domain_parts` values and generated `temper_protocol_worker_wire::v1`
records. It uses generated translation pairs from
`temper_service_core::generated::worker_wire` for matching shapes and
handles part-level choices around them. The record crate does not depend
on the domain vocabulary; the schema, layouts and record codecs are unchanged.

| Path | Sending side | Receiving side |
|---|---|---|
| workspace | The engine boundary projects each checkout with its forge reference. `temper_engine_service_vocabulary::translate` binds the remote, git program and account for each send. The run and job assignment routes call `worker_parts::items`, which refuses an unbound address. An unconfined run without workspace content has no `Items` part. | `temper_worker_service::worker_route` calls `worker_parts::workspace` on decoded `Items`, yielding resolved addresses only. The worker refuses an unresolved address at typed admission too. No part means an empty, unconfined workspace; jobs ignore the decoded mode. |
| terminal reports | `temper_worker_service::worker_route` calls `worker_parts::{work, preparation}` on the shared reports, then sends records under the tokens the ending names. | `temper_engine_service_vocabulary::translate::parts` calls `worker_parts::{decode_work, decode_preparation}` and gives the shared reports to `temper_engine_domain_boundary::Parts::from_work` for reduction. |
| identity | The engine encodes the forge's identity value (section 6). | The worker validates the value before keeping it in its identities' table. |

- **The same hand-off on a socket and in the box:** the sender copies the
  mode fixed at assembly (`../domain/README.md`). The
  worker retains it on the attempt before discarding an empty workspace;
  mode alone causes no checkout, saving or workspace grants.
- **Repositories are built in order.** An address lookup or remote bound
  failure takes precedence over invalid access or too many merged heads.
  These checks precede testing room for the row, including the first
  excess row; later rows are not visited. Both sides use
  `worker_parts::qualified_name`: the final `owner/name.git` of the
  remote must match the item name and give a nonempty owner and a UTF-8
  `owner/name` of at most 256 bytes. That name is not a wire field.
- **Bytes only through the generated codecs.** The services select part
  tokens, encode measured records, and decode against the receiver's
  limits. Whole-record checks stay in the routing, not in the adapter.
- **The engine domain fits the charter before placement.** If the fixed
  part or the cut brief cannot fit, jig settles the claim as a permanent,
  unpriced failure with the engine's reason. There is no assignment or
  worker answer. The sender binds the selected display routes and endpoint
  names, encodes the fitted charter, and checks its byte allowance. A
  disagreement there is an engine invariant failure, not a worker refusal.
- **An assignment whose workspace items or enclosing record cannot encode**
  returns a terminal invalid-start refusal with its task and attempt through
  the worker's upward route (jig's `protocol/channel/records.md`, 2). No
  workspace or process is prepared for that assignment; the engine releases
  its reservation and cancellation can settle without a worker holding the
  attempt.
- **A missing or bad named terminal part** is counted by engine routing,
  which forwards the answer with `Parts::none()`. This is distinct from a
  decoded set that fails `Parts::within`: the engine drops those parts
  and marks the terminal invalid. An untranslatable saved tag has its
  own invalid-saved path.
- **Run items that do not decode** reach the worker root as a refusal;
  the root refuses the start as invalid, naming the workspace items. A
  different version is a version refusal (section 3).
- **The composed system world** passes workspace payloads through the
  services without jig's wire round trip. For terminal reports it calls
  the typed record translators, bypassing token selection and byte decode.

## 8. Limits

- **temper's largest parts, given to jig's worker wire's sizes** (jig's
  `protocol/channel/README.md`, section 10), each the generated codec's worst
  case under the side's limits:

  | jig's size | temper's largest | From |
  |---|---|---|
  | `items` | `Items` | the engine: the checkout's `repositories` and the forge's `name_bytes`, the longest remote (below) and 4,096 bytes per program; the worker: the checkout's `repositories` and `name_bytes`, and 4,096 bytes per program, Linux's `PATH_MAX` |
  | `left` | `Left` | the checkout's `repositories`, `conflicts` and `path_bytes`, capped by jig's 65,536-byte `work.left` envelope |
  | `saved` | `Saved` | the checkout's `repositories`, `conflicts` and `path_bytes`, plus the schema bounds for diagnostics and unhanded entries |
  | `resource` | `Preparation` | fixed |
  | `ask` | `Ask` | a check's results at the schema's ceilings on both sides: 256 keys of 512 bytes each way and 16 flakes of a 512-byte key and a 2,048-byte log. The worker sends an ask and the engine takes it, so the engine's size is the worker's, not one from its forge's limits; the engine's decode still refuses a report past `forge.branch_reds` and `forge.red_key_bytes` (`../domain/forge/README.md`) |
  | `answer` | `Answer` | the engine: `forge.branch_reds` reds of `forge.red_key_bytes` with a 32-byte head; the worker: the schema's ceilings, 256 reds of 512 bytes (`../domain/forge/README.md`) |
  | `evidence` | smith's delivery reply | smith's channel limits, as the hub's `delivery_evidence_bytes` takes them |
  | `grant` | max(credential value bound, program source name bound 32, generated `Identity::encoded_bound`), which grows with `forges.installations` on a GitHub forge | jig's accounts (jig's `protocol/README.md`); an identity's login and author at their bounds, `records.value_bytes` and `forges.installations`, checked to fit jig's grant bound at start (configuration/file.md) |
  | `credentials` | the number of git identities, one per kept forge | `forge.forges` (configuration/limit-settings.md) |

- **Within jig's ceilings.** Each must fit the ceiling jig's schema gives
  its field; `temper-box serve` refuses a start whose limits pass one, naming
  the limit. With the default two repositories, jig's 16 MiB `saved`
  ceiling is above the generated `Saved` bound even at temper's conflict
  count and path byte ceilings. The `Saved` bound includes the documents
  item's own `Landing`, up to 16 unhanded entries (each with a name of at
  most 128 bytes and refusal words of at most 512 bytes), and the overflow
  count. `Landing`'s push diagnostic has a 512-byte tail bound and a cut
  count. The adapter limits whole replay paths to the outer `Left`
  envelope; the receiver still applies its own list and byte bounds.
  Raising the checkout's conflict capacity meets the links' rooms first,
  and the start names every bound to raise with it at once
  (`configuration/limit-settings.md`).
- **Workspace bounds.** The worker wire's `CEILINGS` allow 64
  repositories, 1,024 bytes for each name, remote and save destination,
  and 4,096 bytes for each optional git program. Each repository pays
  for its own save option, and the work's documents' item
  (`../domain/documents/README.md`, 3) for its own. Each family's
  `encoded_bound` and `decoded_bound` at these ceilings are the generated
  figures in `temper/crates/temper-protocol-worker-wire/bounds/worker_wire.bounds`,
  which its drift test holds; this page quotes none, so a field added
  moves no figure here. `Items::decoded_bound` uses
  `List::<Repository>::price(64)` for the list's storage, so its heap
  bound follows the target's type layout. These are codec bounds, not
  process memory measurements. Each side derives smaller bounds from
  its own limits, with `repository_save_some` taking `Bounds.name_bytes`.
- **Credential capacity.** The engine uses max(`accounts.token`, jig's 4,096-byte
  key ceiling) when a configured provider offers keys. The worker has no
  provider declarations and reserves that key ceiling unconditionally.
  Tables and frames use those same bounds. Startup checks the engine's bound against the worker's
  table, and the worker's against smith's credential body; a source
  name must fit smith's program body too. No wire length is
  counted by hand. Channel sizes use each side's own limits.
- **The engine's within the worker's.** Each side computes its sizes from
  its own limits, and jig's terms compare them at the opening (jig's
  `protocol/channel/README.md`, 4.1). In one process both are known at start,
  so `temper-box serve` refuses limits under which the engine could send an
  item larger than the worker takes, rather than a link that never
  opens.
  A worker started alone takes a GitHub value's entries and an entry's
  token at the defaults of `forges.installations` and
  `forge_component.token_bytes`, and the worker in the engine's process
  takes the engine's; an engine whose limits pass a worker's is refused
  at the opening.
- **The remote fits the worker's names.** The longest remote the routing
  can make, a `git` base, two `/`, an owner and a name of the forge's
  `name_bytes` and `.git`, must be within the checkout's `name_bytes`,
  and so must the forge's names and branches. The start holds the
  machine's places to it, the longest of `machine`'s remotes' bases and
  github.com's (configuration/file.md), and refuses one that
  passes, naming the limit; a Forgejo connected as its admin, whose base
  the person gives, is refused at its connect when its remote could pass
  it, naming its base. A forge's git program, resolved, is at most 4,096
  bytes: the machine's at start, naming its path, and a connect's by the
  client wire's bound on it (`../client/engine.md`).
- **Memory:** the routing holds a part only while it encodes or decodes
  it, within the codec's worst case; the identities' tables hold one
  value per identity and generation, at most two generations on a worker.
