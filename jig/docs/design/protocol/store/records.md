# Records

The families' current versions are the component's 3, the core's 6,
the tasks' 13, the people's 17, the notes' 1, the accounts' 2, the
settings' 3 and the secrets' 1. The tasks family's durable
`MessageKind` holds `FinishRequested { revision }` for a cancel grace
and `NothingAwaited` for a result-ended task with nothing pending
(`../../domain/tasks/lifecycle.md`, 2), and it stores the successful `NoChange`
result and its own result-notice kind, with the producer's bounded
explanation. A live task keeps its reasons and, with its claim, the kinds
its attempt is offered (`../../domain/tasks/README.md`, section 3, and `../../domain/tasks/messages.md`, section 6), each one
`u32` of bits: bit 0 `first`, then `question`, `question_answered`,
`question_ended`, `question_owed`, `escalation`, `proposal`,
`person_stalled`, `result`, `notice`, `nothing_awaited`, `news`, `timer`,
`words` and `cadence` at bits 1 to 14, in that order, and no other bit set; the
offered kinds of a run under a charter with no parts are all fifteen. A
standing task's agent part keeps its cadence, an anchor and a period, and
its last turn, each an added member whose default is none, and the
durable `MessageKind` holds `Cadence { turn }`, an added variant; the
settings family's template keeps its cadence, an added member whose
default is none (`../../domain/tasks/cadence.md`, section 4). An
LLM choice, the tasks', the people's and a template's in the settings
family alike, keeps its optional `later`, a main model with its effort and
its sub-agents' models with theirs, and no account (`../../domain/tasks/models.md`,
section 1); its main and its sub-agents' list, and its `later`'s, are each
an `option` wrapped around what they were, none for a member left to the
charter, so that a choice stored before reads with every member named,
an empty list kept empty; the tasks family's decided line keeps the
choice it names the same way; each model's speed is kept beside its effort by its name,
at most 32 bytes, `standard` as written, or none, an added field whose
default is none, so that a choice stored before it reads with no speed. The settings family's charter keeps its parts, in order, at
most 8, each its `on` as the same bits and its instructions as text, as
the charter's own are. It stores a job task (`../../domain/tasks/lifecycle.md`, 3.1): its
executor `Job { kind }`, its spec's bytes and deadline beside its words,
its `Job` contract with its result's bound, and its result's bytes; and
the tasks, people and settings families store a job kind among a
delegation's kinds (`../../domain/authority.md`, section 3). The accounts family's source hold includes *moving*
(`../../domain/accounts.md`, section 6). A store at another version of any
family refuses to open under the format check (3).

A `model` setting's value holds no index, so **at open** the store reads the
settings family's `model` changes by key range, after the registry's
commit and the jobs
and before any family's restore, and takes its names as the given defaults'
overlaid with them, so that a stored vocabulary's model a person added isn't read as gone,
less each given model whose name a stored change holds at another number,
a withdrawn one's too: the start leaves that model out
(`../../domain/engine/settings-store.md`, 1), so every row's choice of the
name goes on naming the deployment's own model; and it
takes each later catalogue from the root, before the commit that makes it
(`../../domain/engine/settings-catalogue.md`, 1). A task's LLM choice, its
`later` and its proposals' members' included, is kept by its number, not
its name, and read as it is: a decision that moves a model's number, a
stock model's return, saves each live row whose choice it moves in its
own commit (`../../domain/engine/settings-catalogue.md`, 1), and an ended
row keeps the number it ran with.

Settings (`../../domain/engine/settings.md`) are the core's two
settings families (`keys.md`, 1.4), under a schema of their own, `settings`, whose
version the format row names beside the others' (3), so that their
records change independently of the core's; and each task's record
and claim carries a revision in the tasks family's schema. A registered
family's version stays (`layouts.md`, 1), and the store converts each
value from the layout it was written at. An added field takes a default,
a renamed part its former name (`was`), and a change no plan derives
its owner's written job (`layouts.md`, 6). Formats outside the registry
stay at their current versions; a change to one designs how the
store reaches it in that landing (temper's `draft/archive/store-floor.md`, section 5).
The settings' version defines every record of the settings family,
charter versions and pending proposals' sets among them. As every
family's: each record stored at the top is
versioned; a bytes field that holds a record or pieces of one says so;
the keys' root type is jig's own and explicit. A store of an earlier
version refuses to open under the format check (3).
A deployment made again from the same document,
with no change stored, behaves as it did. Each record of a setting
holds its value whole, a charter's instructions as text; their sizes
follow from the limits that bound each kind (4).

## 1. Codecs

An **admitted task choice** carries its own effort names. Its model number
stays a catalogue number; its effort position identifies a name in that
choice, not a position to look up in tomorrow's catalogue. The task
family keeps one bounded entry per distinct selected model and position
that needs a name, shared across first, later and sub-agent choices. An
omitted effort needs no entry except for a migrated choice allowed to
use its held model's recorded effort (`../../domain/engine/settings-catalogue.md`,
1). The hot definition, ended definition and an amendment's before and
after states keep their own evidence. An absent vocabulary reads the
previous positional form; a partial, contradictory or extraneous vocabulary
is not an old choice. An added field defaults to absence at the same
family version; it is not droppable. A previous reader that cannot keep
the names must refuse rather than relabel a task. This affects admitted
task state, not the identity of a keyed request or the client's wire.

At link, before applying release defaults or accepting settings edits,
the core freezes a live positional choice's meaning **once**, using the
stored pre-release catalogue, not the release being installed. Use the
old reader's name there; if its position no longer exists there but does
in the held model, take that held name. If neither identifies a name,
refuse the live row as an effort fault. Where the old reader ran at the
held record's own effort because the identified name was absent there,
retain that explicit fallback; accept an omitted old effort if the held
model declared none, or if the pre-release model declared none as the old
reader allowed. An old ordinal in two different orders cannot prove the
creator's original name: this migration preserves its demonstrable
interpretation at cutover, not a guessed creation catalogue. Save the
changed live rows with link, atomically before a catalogue edit can
become durable; a second open never rebinds them. Old immutable history
is not rewritten. If an old ended definition has no reliable name for a
positional effort, it does not report a choice translated through today's
catalogue.

- **One schema per family,** generated by skein's generator (skein's
  `data/codec/README.md`), used by the component only: the core's records, each
  child's, the component's own. Translation between the domain's records
  and the generated ones is generated from `schema/<family>.maps` into
  `jig-protocol-store-records`'s `src/generated/`, with `openings` into
  `jig-protocol-store`'s `src/generated/openings.rs`. It is exhaustive
  both ways: a domain change to a durable field fails the build of the
  generator's output, which names the map's line. A record marked
  `by hand` keeps its hand-written translation, called by the generated
  code with the family's context. Registry and secrets keep no maps
  file and translate by hand. The maps' form is skein's
  `data/codec/maps.md`, sections 2 to 4.
- **A failed run's immutable activity** keeps its failure class and an
  optional invalid-result kind, independently of the task's current retry
  context (`../../domain/engine/executors-transcripts.md`, 1).
- **A task's ending authority** is carried in the tasks and people
  families, and a template's in the settings family: `EndedBy`'s
  `closer`, a record of the procedure's connector (`u16`) and code
  (`u32`), beside `result`, `requester` and `standing`; and a live task's closer, its
  number, and its parked result, `parked_result: option TaskResult = none` on the live
  record's changing part (`parts.md`, 2), in the tasks family (`../../domain/tasks/lifecycle-endings.md`, 3). Each family
  carries them in its registered layout (`layouts.md`, 1), a row stored
  before reading as none.
- **A delegate's `wake` mark and a forced result**
  (`../../domain/tasks/messages.md`, 3), in the tasks family, each an
  added member with its default: the live task's record keeps its
  requester's mark, `wake_mark: bool = false`, and a delegate's result
  kept in its requester's inbox, read or not, keeps `forced: bool =
  false`, so a restore finds both as their decisions left them.
- **A task's record keeps a field for every executor** in the tasks
  family's layout. Its hand-written translation reads the stored executor,
  builds that executor's part from the fields the part keeps, and writes
  the fields a part lacks at the value such a task holds there
  (`../../domain/tasks/record.md`, 3).
- **Standing task forms** (`../../domain/tasks/standing.md`, section 7) keep
  `TaskRecord.activation_open: bool` and `TaskRecord.session: Option<Session>`, with `Session { first: u64,
  reasons: u32, last: u64 }`: the first attempt, the choosing reason bits
  and the last wall time in nanoseconds. The tasks family's activity keeps
  `stood { attempt: u64, words: bytes }`, at most 512 bytes, and
  `session_ended { attempt: u64, end: SessionEnd }`. `SessionEnd` is
  `quiet`, `bound`, `unoffered`, `fresh`, `closed` or `rules`. The settings
  family's `Model.cache_life_ms: u32` is the prompt cache life in
  milliseconds, zero for none.
- **Change results** keep an explicit title beside their words in the
  tasks family. Both fields independently fit the result-byte limit.

- **Each record carries its family's version,** as every generated record
  does (skein's `data/codec/README.md`, section 5), which is what an upgrade will
  need. In the map, a registered family's value carries in its place
  the id of its value type's layout, which the store maps to and from
  the version at its edges (`layouts.md`, 4).
- **The registered families** (`layouts.md`, 1): the core, tasks,
  people, notes, accounts and settings families keep their versions from
  their registration on, and change their layouts by defaults, former
  names and written jobs, with no patch; the component's, the secrets'
  and the openings' families stay at their current versions, outside the
  registry (temper's `draft/archive/store-floor.md`, section 5).
- **A collection the domain bounds by its bytes in all is one piece**
  (skein's `data/codec/README.md`, 3), its limit the domain's sum: a verdict's
  fields by the result's bytes, an amendment's lists, an authority's and
  a policy's by the amendment's and the policy's bytes. Only a
  collection the domain bounds by a count of its own is a counted list.
  So a family's limits, made from the domain's (4), are never past
  its ceilings for a count the domain does not have, and a record's
  worst case is the sum, not a count times its largest item.
- **The tasks family's pieces,** each bounded by the domain's sum and
  its items' framing at the domain's count of them: an authority's
  grants, and its note resources, by the authority's bytes
  (`tasks.authority_bytes`, every grant's and scope's segments
  together); a resource's name (a holding's, a writer's, a pool's, a
  hold's source) and an approval's part, their path by the name's bytes
  (`tasks.hold_bytes`); a saved resource's path by the authority's
  bytes; a spec's parameters by the spec's bytes (`tasks.spec_bytes`,
  its words and byte parameters together); a verdict's field rules, and
  a verdict result's and a verdict message's fields, by the result's
  bytes (`tasks.result_bytes`), framed for at most `VERDICT_FIELDS`
  items (`../../domain/tasks/README.md`, section 6), never for as many items as
  the result has bytes; and a batch's creations, a proposal's and a
  verdict's follow-ups, and a recurring template's tasks, by the batch's
  bytes (`tasks.batch_bytes`; `../../domain/tasks/README.md`, 4 and 6), framed
  for as many tasks as those bytes hold. What the domain counts stays a
  counted list at its count: a task's delegates, dependencies and
  holdings, its inbox's items and its questions' lines, a contract's
  choices.
- **No batch inside a batch.** A proposed creation carries its recurring
  template, if it has one, and that template's tasks count in the
  batch's bytes, so the template is within its creation's piece, never
  a batch of its own for each creation; a template's tasks cannot recur.
  So the largest tasks row holds two batches at most, a recurring task's
  template and its pending proposal's, each one piece by the batch's
  bytes, and grows with those bytes, not with the square of the batch's
  count.
- **Account preferences are separate from claims.** People's retained asks
  keep a choice's optional account number, including through amendments and
  proposed batches. Tasks keep that preference and their last claimed account
  separately; the run proof keeps every provider/account/source binding.
- **Authority models retain their selector** (`../../domain/authority.md`,
  section 3). Literal ALL is distinct from a named set, including an
  explicit empty set and a set of all 64 configured models. The people
  family keeps one bounded name context per policy row or retained
  ask. Tagged authority masks reference that context, including nested Create members, Amend, compound operations,
  proposals and ChangePolicy roles. A retained ask's names are unique and sorted by their
  bytes (policy snapshot contexts follow configuration order), at most 64, each at most 4,096 UTF-8 bytes; these retained names
  are priced separately from an authority's other bounded payload.
  Omission is distinct too: Create defaults to the creator's models,
  Amend keeps the target's, an edited role keeps its models and a new
  role takes the project's ceiling. Explicit selectors replace models
  under that ceiling; literal ALL never stands for a frozen named set.
- **Retained request identity survives removal.** A retained ask keeps
  its original canonical selector, never remapped for equality. An exact
  retry returns its retained answer before current model-availability
  admission; another selector on that key is KeyConflict. A new key
  naming an unknown model is refused. Restoring effective policy maps
  names to the current configuration, dropping removed names without an
  error; only literal ALL gains a newly configured model. Answers and
  pending proposals retain their identity and outcome. A policy row
  holds no ceiling: each start restores it under configuration's.
  The tasks family's rows retain only names their own named
  selectors reference, in canonical byte order, with masks reindexed to
  that context. Literal ALL and unrelated variants retain no names.
  Live/ended authorities, pending or decided proposals, recurring members
  and amendment history remap effective masks on load. These are effective
  snapshots; the original keyed ask remains people's.
- **The codec translates; the domains decide.** What a mask or a
  template's choice, its `later` choice too, becomes when its model moves or leaves the
  catalogue, including the index that says it left, and the fixed words
  a bound is sized from, are the owning domain's functions, which the
  codec calls and whose tests pin them.
- **Added dependencies keep when and by whom.** The tasks family's
  rows keep each live task's dependency with whether it was
  named when the task was made or added by an amendment, and for an
  added one its wall and its maker, a party or a task
  (`../../domain/tasks/changes.md`), and those its procedure marked
  started from (`../../domain/connectors-procedures.md`, 1.1); a hold for a circle of waits, with
  the circle's tasks, cut at their limit, and when the held task began
  to wait for holds (`../../domain/tasks/holds.md`, 7); and, for a task that left
  its queues and came back, when its wait bound counts from
  (`../../domain/tasks/holds.md`, 2). The tasks family's activity also keeps a
  parked run's `Kept` line, its attempt and pending dependencies
  (`../../domain/tasks/lifecycle-endings.md`, 1; `../../domain/engine/executors.md`), and the
  `Met` notice, the dependency and whether it was removed
  (`../../domain/tasks/messages.md`, 1). The index of holders,
  waiters and dependents is not stored: the restart rebuilds it from
  the live tasks, and judges their waits whole (`../../domain/engine/restart.md`
  ). People's retained answers keep the refusals for added
  dependencies as the client's contract has them
  (`../../client/domain/contract/answers.md`, section 1).
- **Question credits share the inbox's list.** The tasks family's
  schema stores `QuestionCredit { number, answerer, asked, line }`:
  the question's number, its answering party and logical addressed
  party (each a `Party`), and the position of its question activity line
  in the asker's record. Words and time are read from that line, never
  copied into the credit. `TaskInterests.inbox` packs credits first and
  unread words after them in one bounded `InboxItem` list, each item a
  `Credit` or a `Word`; decoding separates them into questions and
  unread words. The task record also keeps `asked_requester`, the
  durable latch set by admitting its first question-form message to its
  current requester, never cleared (`../../domain/tasks/lifecycle-endings.md`, 1).
  It keeps no `question_woken`: a parked task's open questions are
  judged at each park (`../../domain/tasks/stuck.md`, 5), so the field
  is a tombstone in the tasks family's schema
  (`skein/docs/design/data/codec/README.md`, 3), and a record that
  holds one reads with it dropped. A question's holding, its heard fact,
  reminder and deferral, rides on its position and on its asker's
  offer, and a pass-up's context on the offer, each a `droppable`
  option read as none (`../../domain/tasks/deferrals.md`, 7).
- **Unrecorded words are kept with the inbox.** The tasks family keeps a
  task's unrecorded words (`../../domain/tasks/messages.md`, 2), each a
  whole `Word` as the inbox keeps one, oldest first, and `words_woken`, a
  `u64`, 0 for none, never lowered, in the task's record
  (`../../domain/tasks/lifecycle.md`, 2). An added `InboxItem` variant
  holds the words; `words_woken` is an added field with default 0: no
  version moves and no patch is written (`layouts.md`). Since
  unrecorded words count in the inbox's bound, the encoded inbox's worst
  case does not grow: inbox words and unrecorded words together are
  within the inbox's messages and bytes. The watermark adds one `u64`
  to the record; each decoded `InboxItem` includes the variant's
  discriminant, eight more inline bytes per slot on a 64-bit target.
- **A passed word keeps its mark.** The tasks family's `Word` keeps
  `passed`, an option of `Passed { task, requester }`: the number of
  the task the message was addressed to, and whether it is held for its
  holding task's requesting person rather than read by that task
  (`../../domain/tasks/messages.md`, 5). It is an added `droppable`
  member with default none: a store an earlier build wrote holds no
  mark, and a build before it drops one, the word kept.
- **Kept answers beside them.** The answers a task keeps unrecorded
  (`../../domain/tasks/messages.md`, 2) are stored in
  `TaskInterests.unrecorded_answers`, a list of whole `Word`s, oldest
  first, bounded as the inbox's list is: an added `droppable` member
  whose default is the empty list, so no version moves and no patch is
  written (`layouts.md`, 5.6). Encoding puts each unrecorded `Word` of
  the `answer` kind there and every other in the inbox's list, and
  decoding merges the two into the task's one list of unrecorded
  messages, in their numbers' order. A record an earlier build wrote
  reads with none; a build without the member drops them as it reads a
  later record, its runs hearing no kept answer, and `words_woken`
  stays as it was written. Not an `InboxItem::unrecorded`: a build
  without the rule reads every one of those as words, shows it as
  words, gives its run `words` and lists it in the task's document. As
  kept answers count in the inbox's bound, what a record holds is no
  larger; the schema's ceiling grows by the list's.
- **A parked task's `news` wait keeps its *since*.** The tasks family's
  `TaskRun` keeps `news_wait`, an option of `NewsWait { since,
  quiet_wakes }`: when the task's `news` wait began, a `u64` of wall
  time as `phase_since` is kept, and the quiet wakes it has been kept
  across, a `u32` (`../../domain/engine/waits.md`, 3). Each park writes
  it and a release clears it. It is an added field whose default is
  none, so no version moves and no patch is written (`layouts.md`), and
  a record written before it reads with none: its wait is since its
  park. Whether a live run is quiet so far is not stored.
- **Fixed-rule values** built in memory from each family's current schema,
  not stored codec bytes (skein's `data/codec/golden.md`, section 1);
  hand-written tests may build generated records by their public fields
  or use fixed-rule values from the schema's text. A fuzz target per family's
  decoder uses the full fixed-rule values; bounds at their limit and one
  past it.
- **What jig's records hold, said** (skein's `data/codec/README.md`, section 3),
  each word part of its family's layout (3): the core's
  `TaskBytes`, `PhaseBytes`, `ChangeBytes` and `EndBytes` hold the tasks
  family's `TaskProblem`, `PhaseRecord`, `ChangeRecord` and `EndRecord`,
  and its `NoteBytes` the notes family's `Row`; people's and tasks'
  packed lists say their `pieces`: each pattern's segments, a resource
  name's path and an adoption's options (`Segment`), a delegation's
  kinds (`Executor`), an authority's note resources (`ResourceScope`),
  grants (`Grant`), requirements, permissions, parameters, numbers and
  a note change's references (`Number64`), dependencies, verdicts, and
  a verdict's, a result's and a verdict message's fields (`FieldRule`,
  `ResultField`). A settled call keeps no name: smith's call name is
  its activation, completion and position, which are its key's
  (`CallKey { task, attempt, completion, position }`, the activation the
  attempt). The protocol layer checks that they agree as the call
  settles, refusing one that does not as a malformed call, and encodes
  the name from the key wherever it is sent again (a replay, the
  in-process hub), so neither the core nor the store holds smith's
  codec or its bytes. Live names (the fleet's, the hub's, relays', the
  worker wire's) stay smith's bytes under `call_name_bytes`, and a
  refused call's reply keeps its opaque address, since neither is kept.
  The held and pieces declarations let the layout plan reach these
  fields (skein's `data/codec/layouts.md`, 2). A settled delivery
  keeps its outcome alone, no evidence: the application that hands
  evidence down at a later assignment keeps it in a family of its own,
  by the call's key, and puts it in the assignment as it makes it
  (`../channel/owners.md`, 1.2), so jig keeps none of another owner's bytes.

A kept part of a turn in flight (`../../domain/engine/executors-transcripts.md`, 1;
`../channel/records.md`, 5) is the core family's value type `part`, the
family's next number and key range, an added part with its version
unmoved (`layouts.md`, 2), until a committed turn or the task's end
retires it:

```
record PartKey { task: u64 attempt: u64 number: u32 }
record PartRecord { key: PartKey turn: u32 thread: u32 call: u32 kind: PartKind body: bytes 33554432 holds smith-transcript Turn }
```

Its body is held as a turn's, so the store converts it with its
holder's layout as it reads it (`layouts.md`, 1 and 4), and a restart
restores the parts with the calls, each within its own room.

A settings revision's items, each with its edit and replaced state, cross as
one aggregate byte field of length-prefixed `RevisionItem` pieces, not a
list priced as its count times its largest item. The field's schema ceiling
is 3,221,225,472 bytes; its receiving byte bound derives from the core's
revision bound, including replaced values, and its item-count bound is twice
the settings capacity. A non-exact piece end is malformed; a byte sum or
item count past its derived bound is refused as Bound. The revision's
largest case accounts for a whole set of edits and a whole set of replaced
settings (decided 2026-11-03).

## 2. The application's records

- **Its own codecs,** generated the same way, in its protocol layer: it
  encodes each record and key before the component sees it, and decodes
  each row the component hands back, before its root sees it.
- **Its store version,** one number the application gives the component
  when it makes it. A registered family's version stays: its layouts
  change through defaults, former names and written jobs (`layouts.md`).

## 3. The format row

- **What it records:** the version of the component's format (its keys'
  encoding, its frames, its own rows), the version of each of jig's
  families (the accounts' and the settings' among them), the application's store version,
  and the deployment's id.
- **Written in the first commit,** with the deployment's header, by the
  component, and the installation's identifier with it (`keys.md`, 1.4), so that a
  crash keeps both rows or neither, and the identifier is durable before
  any sign-in sends it.
- **Checked at open:** a store whose row names another version of
  anything, or another deployment than its header, refuses to open,
  saying which; so does one whose installation's identifier is missing
  or unreadable. The registry's conversion at read does not translate
  a different family version (`layouts.md`, 5).
- **The levels** (temper's `draft/upgrades.md`, 4.2): beside the
  versions, the row names each owner's level, an optional
  number per owner whose records the store keeps: jig's, the
  application's, skein's (its OAuth records in the secrets' store) and
  smith's (its turns' fields, `transcripts.md`, 1). They are fields of the component's
  `Format` in `jig/crates/jig-protocol-store-families/schema/component-v3.schema`. A build whose shell hands no set
  for an owner writes none. A level is its owner's set's `level`, held
  explicitly (`opening-owners.md`, 1): jig's 6, temper's 14, skein's and smith's
  0. No binary moves a level: a registered family changes by
  its registry and its jobs (`layouts.md`; `jobs.md`), and a format
  outside the registry is fixed (temper's `draft/archive/store-floor.md`, section 5). The row is
  the levels and the versions they imply.
- **The row at open** (temper's `protocol/floor.md`):
  - **Written** by the first commit, with the binary's levels, and by
    an upgrade's last commit (`opening.md`, 2), with the same levels;
    by no other commit.
  - **Read first,** by the binary's codec of the component's own rows:
    a row whose version is past the binary's is a later jig's,
    `Ahead { owner: Jig, found: None, wanted }`, its levels unread; one
    at another version, `Format` naming the component; one at the
    binary's version that does not decode, `OlderBuild` with
    `Older::Layout(Component)`.
  - **Compared at open,** per owner, after the component's version and
    with the families' versions, before the header and the deployment
    (`opening.md`, step 2):
    - first, any owner's store level past the binary's: `Ahead { owner,
      found: Some(level), wanted }`, since no build runs one backwards (a
      level is past none); the first in `Owner`'s order, upstream first;
    - then any owner's store level none where the binary's is set:
      `OlderBuild` with `Older::Unleveled`, including another owner's
      none in a row whose jig level is set, and the baseline's: a store
      from before the levels, or not at them (temper's `draft/upgrades.md`, 4.1);
    - then the floor: a store with no floor row, or one whose number is
      below the binary's `FLOOR`, refuses `OlderBuild` with `Older::Floor`,
      before any plan is made, job is found pending, record is decoded
      for a rehearsal (`opening-rehearsal.md`, 1) or registry is read (`layouts.md`,
      5.1). A number past the binary's is not refused by it: the levels
      and layouts decide;
    - then any owner's store level behind the binary's: `OlderBuild`
      with `Older::Behind`, a store from a build whose jobs this
      one no longer keeps (temper's `draft/archive/store-floor.md`, 4.1), the
      first in `Owner`'s order;
    - equal, or both none: the versions must be the binary's, or
      `Format` naming the first family that differs. The levels and
      the versions name the families' texts, and the registry what a
      registered family's values are at.

    Every refusal comes before anything is written but skein-kv's
    recovery (`opening.md`, 1). The families' versions are compared
    before the registry is read (`layouts.md`, 5): a store at another
    version is refused `Format` without its registry's rows read, its
    layouts planned or the set's bounds checked there.
- **The registry,** in rows of their own beside it (`jig-store-registry`,
  the component's): the layouts of the registered families' value
  types, the texts they were made with, and the jobs done
  (`layouts.md`, 3; `jobs.md`, 2). From the registration, the format
  row's versions of the registered families stay as they are: what a
  store's values are at is the registry's. A store that holds values and no registry is refused
  (`layouts.md`, 5.1).
- **The floor,** in a row of its own beside it (`Floor`, the
  component's, in `jig/crates/jig-protocol-store-families/schema/component-v3.schema` at `00 0d`): the oldest store this build's code still
  serves, by number, and the build that wrote the row (temper's
  `draft/archive/store-floor.md`, section 3):

```
# 00 0d: the store's floor
versioned record Floor { number: u32 build: text 64 }
```

  - **The binary's floor** is the store's constant `FLOOR`, 1,
    moved only by a landing that drops a whole older
    form (temper's `draft/archive/store-floor.md`, section 6). The build is the
    name the shell hands the store beside its sets (`opening-owners.md`, 1),
    at most 64 bytes: temper's its build's commit, as its version line
    names it; a shell that hands none has an empty one written.
  - **Its bridge** is the store's constant `FLOOR_BRIDGE` beside it,
    a `&'static str`: the build that wrote floor `FLOOR` on the stores
    it settled, as temper's version line names a build (its commit's
    first 12 hexadecimal digits), `3d1c717d379e` for floor 1.
    The two move together. The older stores' refusals name it
    (`opening.md`, 1.8; `README.md`, section 2), where `<bridge>`
    stands.
  - **Written** by the first commit, with the format row, and by no
    other.
    A reopen leaves the row, and its build, as they are; a landing
    that moves the floor designs how its upgrade writes the new number
    (temper's `draft/archive/store-floor.md`, section 6).
  - **Checked at open,** after the levels (above), and read by the
    census and the rehearsal's decoding as the component's other rows
    are. An empty store is not checked: its first commit writes the
    row.
- **The wires,** in a row of their own beside it (`Wires`, the
  component's): the versions the engine that last started on the store
  speaks to its workers, so that the next binary can say before it
  starts whether they may stay (temper's `draft/upgrades.md`, section 9):
  jig's channel's (`../channel/README.md`, 4.1), smith's charters' and turns'
  (smith's `protocol/README.md`, section 8), and each the application
  names, temper's payload version among them, each a name of at most 32
  bytes and a `u32`, at most 16, handed in by the shell as data
  (`Store::wires`, beside `owner_sets`), so the component names no
  owner's constant. Every start writes it in a commit of its own at its
  switch step (`../../domain/engine/restart.md`), once the store is
  active, after a pending generation's switch, and before anything
  leaves the process: no secret is served (`opening.md`, step 4), no run
  adopted, no connector reaches its system until it is durable. So a
  start that went past its restores leaves its wires, and over a
  upgraded generation that commit is the first past the manifest's
  position (`opening.md`, 2, step 6), which ends going back (`opening-rehearsal.md`, 1). Read by the open,
  never compared: a worker's wire is checked at its link's opening, as
  ever (`../channel/README.md`, 4.1), and the row is for the tool that rehearses
  an upgrade (temper's `draft/upgrades.md`, 3.1), which says it cannot
  tell where a store has none. A store of a build before the row gains
  it at its next start, and no open refuses for it.
- **The workers' openings,** in rows of their own beside it
  (`WorkerOpening`, of a family of its own, `openings`, beside the
  component's in `jig-protocol-store`), one per worker, keyed by its
  name: what the engine last authenticated of each worker's opening
  (`../channel/wires.md`, 3, *The statement handed up whole*), so that
  the tool that rehearses an upgrade can judge, with the engine
  stopped, whether each worker may stay (temper's `draft/archive/redeploys.md`,
  5.1; temper's `protocol/wires.md`, 10.2):

  ```
  record OpenedWire { name: text 32 layout: fixed 32 text: bytes 65536 }
  record OpenedTerm { kind: u16 largest: u32 }
  record OpenedJob { kind: u32 spec: u32 result: u32 deadline: duration }
  versioned record WorkerOpening { worker: text 256 wires: list 8 OpenedWire output: u32 terms: list 64 OpenedTerm jobs: list 256 OpenedJob at: u64 }
  ```

  `at` is the wall time the engine accepted the opening, in nanoseconds
  since the Unix epoch (skein's `Wall`). The terms' bound is the most
  skein's opening admits, if that is fewer. Each wire's `layout` and
  `text` are the worker's credential's (`../channel/wires.md`, 2), so a
  later build derives from them the plans its own opening would. `jobs`
  are the job kinds the worker's hello declared, in its order, with
  their bounds (`../../domain/hosts/hub.md`, 9), the hello's own bound,
  so a later build judges them as its fleet would place a job
  (`../../domain/engine/fleet.md`, 2).
  - **Written** by the root, in a decision of its own, at each opening
    accepted (`Write::Opening`), replacing that worker's row; an opening
    heard before the start's wires are durable is written after them.
  - **Cleared** by the start's wires commit: every start's
    `Write::Wires` deletes every row of them in the same commit, so the
    rows a store keeps are the openings since its last start.
  - **Read** by the rehearsal alone (`opening-rehearsal.md`, 1), from `A` before
    the plan, by the family's current text. A start loads none.

  The family is at version 3, outside the registry; the component's
  version and its other rows are independent of it. A row of version 1,
  which a build before layouts wrote, or of version 2, which a build
  before the job kinds were kept wrote, is never decoded: the rehearsal
  reads its head alone and answers that worker's opening as of an
  earlier build, naming which (temper's `protocol/wires.md`, 10.2), and
  the next start's wires clear it with the rest, so a store holds none
  once it has started on a build that writes version 3. No row is
  converted, since every start clears them: that is how dev.fabrig.ai's
  store, whose rows are of version 1, reaches version 3.
- **No layouts' row.** The store keeps no family's fingerprint: a
  build computes one from the schema text it embeds where it needs it
  (skein's `data/codec/fingerprints.md`, section 1), and the levels and
  versions name the binary's families, the registry each registered
  value's layout. Key `00 03` is never given to another row: a store
  an older build wrote holds its layouts' row there, which no open,
  rehearsal, upgrade or census name reads, and which stays as it is.
  A build that wrote that row reads nothing at open that a store
  without it lacks, so the component's version stays 3 both ways
  (temper's `draft/archive/codec-shape.md`, 6.1).
- **`Older::Layout(family)`** is a component row at the binary's version
  that does not decode, refused before the root starts (`opening.md`,
  1.8). Its words can name each family; for the settings family
  (the others name theirs) (`jig/crates/jig-protocol-store/refusals.md`, 2).

## 4. Sizes

`jig_protocol_store::sizes::settings_value(domain) -> Option<u32>`
returns the settings revision's map-value bound: the core's whole revision
bound, including replaced values, plus 16 framing bytes and the model-name
table. The table has a four-byte count and up to `tasks::MODELS` names,
each a length-prefixed model name and a counted list of length-prefixed
efforts. Applications can derive settings room from their effective
capacities before checking the map, without copying this arithmetic.

`jig_protocol_store::sizes::frame(domain, transcript_bytes) -> Option<u32>`
returns the largest complete current TurnRecord frame for an admitted
ordinary transcript byte bound. It takes the codec's limits with that
field's bound changed, the generated record sizing, and the frame
wrapper the encoder shares. A bound past the codec's ceiling or an
arithmetic overflow is refused, never clamped. Applications deriving
page room combine it with the checked map key-plus-value bound; row,
queue, read-slot and decoder ceilings are separate, and this bound
does not grow them.

The store's `Limits.commits` is its commit edge,
`sizes::Commits { in_flight, writes }`: the commits it queues at once
and the writes in one commit. `sizes::check_commits` computes, from
that edge, the domain's limits and the application's, the largest
encoded key, value and commit, and refuses to start when skein-kv's
limits are smaller (its key, value, operations, commit, page and queued
commits and bytes; skein's `data/kv.md`, section 7), so a commit the root
admitted within that edge is never refused as too large.

- **The largest commit is what it can leave in the map,** not its
  writes times the largest row: each key a commit puts is in the map
  once it is applied, at most skein-kv's budget in all, since a commit
  writes each key once (`commits.md`, section 1) and the fill keeps the map within
  its budget (`growth.md`, 1.2). So the largest commit is the map's budget, plus,
  for each operation the store's `commits.writes` allows, a key and its
  framing.
  A deployment's commit then fits skein-kv's `u32` whenever its map's
  budget does.
- **The largest value is the largest tasks row,** for any limits that
  make no larger retained party answer, settings revision, application
  value or workers' opening (3; its bound is its family's ceilings, eight texts of
  64 KiB, so small limits' tasks rows can be smaller): a task's
  definition, with its recurring template, its pending proposal, each a
  batch by the batch's bytes (1), its inbox of the inbox's messages
  and two, each item at the larger of a message's and a result's bytes
  with a verdict message's fields, its questions' lines and replies, and
  its ending's result and reason. Its bound is the sum of its fields'
  bounds, so it grows with each limit, never with a product of two. A
  profile's value is that bound, its page and chunk that value and the
  largest key, and its page holds besides the largest TurnRecord frame
  its transcript bound admits (`transcripts.md`, 1); `check_commits` names what the
  value needs when a profile's is short.
- **Standard's largest value is a retained party answer.** Its 81
  operation slots each allow the largest act, including the amendment's
  cadence (one option byte and two eight-byte members) and an LLM
  choice's four option tags, one per member its charter may give. The
  value bound is 122,118,012 bytes; with the 2,079-byte key its page
  needs 122,120,091 bytes and its chunk, including 20 framing bytes,
  needs 122,120,111.
