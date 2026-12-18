Contract: the keys of jig's store, their encoding, owner tags and families' prefixes; every store holds its rows under them, so old stores, checkpoints and the previous and next releases of jig read them.

# The store: keys

`jig-protocol-store` writes and reads every key: `keys.rs` (the owner
tags, the families' prefixes and their census names, `KEYSPACES`),
`keys/own.rs` (the component's own rows), and `keys/core.rs`,
`keys/settings.rs`, `keys/tasks.rs`, `keys/people.rs`, `keys/notes.rs`
and `keys/accounts.rs` (jig's children's), each over the typed keys of
the domain's children. `intervals.rs` maps the domain's ranges to
intervals. The values under these keys are [`records.md`](records.md)'s.

## The encoding

- **Bytes sort as the domain's keys do.** Every key is written with
  skein-kv's `KeyWriter` (skein's kv store,
  [`skein/docs/design/data/README.md`](../../../../../skein/docs/design/data/README.md)),
  so that byte order equals the order Rust derives for the typed key: a
  variant's index as a tag byte, then its fields in order; numbers
  big-endian at fixed width, narrower ones widened to a `u64`; a byte
  string escaped and terminated, so a shorter one sorts before its
  extensions. A `u16` or `u32` written as raw tag bytes (a layout's
  family number and id, an output log's process) is big-endian too.
- **Keys never hold payload:** numbers, small fixed identities, and
  names within their limits.
- **Newest first by complement.** An index read newest first keeps its
  time or number as its bitwise complement (`Newest` in
  `jig-domain-tasks`), so ascending bytes are descending times.
- **Written out, not generated.** skein's codec generator writes values,
  whose length-prefixed bytes do not sort, so each family's key has an
  encoder and a decoder of its own beside its codec. A key that decodes
  to no known variant, or leaves bytes over, is no key of that family.

## Owner tags

The first byte of every key names its owner:

| Tag | Owner | Then |
|---|---|---|
| 0 | the component's own rows | the row's tag (below) |
| 1 | jig | the child's tag: 0 the core, 1 tasks, 2 people, 3 notes, 4 accounts; then the family's tag and key |
| 2 | the application | its own key bytes, which it encodes by the same rule, so that bytes sort as its keys do |

- **The application's bytes stay under its tag.** The component takes
  the application's keys, intervals and reads relative to tag 2 and
  prefixes them itself, so no application key lies outside it.
- **A child's keys are one interval,** and each family one interval
  within it, since the encoding follows the keys' nesting. Within each
  child, the families a restart loads come first and history after
  them, so each child's live part is one interval.

## The component's rows

| Prefix | Census name | Key after it | Row |
|---|---|---|---|
| `00 00` | `component.format` | none | the format row ([`records.md`](records.md)) |
| `00 01` | `component.transcripts` | task | a task's transcript: its committed length and current window's start ([`transcripts.md`](transcripts.md)) |
| `00 02` | `component.attempts` | task, attempt | an attempt's first turn in its transcript |
| `00 03` | — | — | reserved: an older build's layouts row, never read |
| `00 04` | `component.wires` | none | the wires row |
| `00 05` | `component.openings` | worker name (bytes) | a worker's opening ([`opening.md`](opening.md)) |
| `00 06` | `component.registry-layouts` | family (bytes), family number (`u16`), id (`u16`) | a layout of a value type ([`layouts.md`](layouts.md)) |
| `00 07` | `component.registry-texts` | SHA-256 digest (32 bytes) | a schema text a layout names |
| `00 08` | `component.jobs` | owner byte (0 skein, 1 smith, 2 jig, 3 the application), job name (bytes) | a job done |
| `00 09` | `component.logs` | log number (`u64`, big-endian) | skein-kv's extent row of a payload log ([`logs.md`](logs.md)) |
| `00 0a` | `component.histories` | task | a task's history log's place |
| `00 0b` | `component.turn-logs` | task | a task's turns log's place |
| `00 0c` | `component.log-attempts` | task, attempt | an attempt's first turn in the turns log |
| `00 0d` | `component.floor` | none | the floor row ([`records.md`](records.md)) |
| `00 0e` | `component.registry-orders` | family (bytes), family number (`u16`) | a value type's order of layouts ([`layouts.md`](layouts.md)) |
| `00 0f` | `component.output-places` | task, attempt, process (`u32`) | a process's place in its task's output log ([`logs.md`](logs.md)) |
| `01 04 03` | `component.installation` | none | the installation's identifier, kept by the store's first commit; each later start's draw is ignored |

The installation's identifier sits in the accounts child's range, after
the domain's accounts tags 0 to 2, but it is the component's row: it is
read at open and handed up as the store opens, never by the restart's
ranges.

## jig's families

Each prefix is jig's tag, the child's and the family's; the key after it
is the typed key's fields in order. Census names are those `KEYSPACES`
gives.

| Prefix | Census name | Key after it |
|---|---|---|
| `01 00 00` | `core.deployment` | none: one row |
| `01 00 01` | `core.projections` | 0 goal; 1 goal, task; 2 goal, task, position; 3 goal, task, revision; 4 goal (its words); 5 goal, task (a plan task's words) |
| `01 00 02` | `core.run-proofs` | task |
| `01 00 03` | `core.calls` | task, attempt, completion, position |
| `01 00 04` | `core.turns` | task, attempt, turn |
| `01 00 05` | `core.terminals` | task, attempt |
| `01 00 06` | `core.proposal-decisions` | proposer (0 a task, 1 a party; then its number), proposal |
| `01 00 07` | `core.escalation-decisions` | task, revision |
| `01 00 08` | `core.settings` | 0 a default and 1 a change, each by its setting; 2 a held revision; 3 charter, revision; 4 proposer, proposal; 5 the extent; 6 project, revision (a project's held charter sets) |
| `01 00 09` | `core.settings-history` | revision |
| `01 00 0a` | `core.parts` | task, attempt, number |
| `01 01 00` | `tasks.live` | task: a live task's hot part |
| `01 01 01` | `tasks.stubs` | task |
| `01 01 02` | `tasks.ledgers` | funder |
| `01 01 03` | `tasks.writers` | slot |
| `01 01 04` | `tasks.pools` | slot |
| `01 01 05` | `tasks.person-proposals` | proposal |
| `01 01 06` | `tasks.ended` | task |
| `01 01 07` | `tasks.closed-ledgers` | funder |
| `01 01 08` | `tasks.decided-proposals` | proposal |
| `01 01 09` | `tasks.history` | task, revision |
| `01 01 0a` | `tasks.milestones` | none: retired, no writer puts it |
| `01 01 0b` | `tasks.activity` | task, position |
| `01 01 0c` | `tasks.updates` | party, newest at, newest task, object |
| `01 01 0d` | `tasks.results` | party, position |
| `01 01 11` | `tasks.ended-delegates` | requester, task |
| `01 01 12` | `tasks.delegates` | requester, task |
| `01 01 13` | `tasks.ended-by-party` | party, label, newest ended at, task |
| `01 01 14` | `tasks.ended-by-project` | project, label, newest ended at, task |
| `01 01 15` | `tasks.placed-holds` | hold |
| `01 01 16` | `tasks.attempts` | task, attempt |
| `01 01 17` | `tasks.holds` | task, position |
| `01 01 18` | `tasks.live-cold` | task: a live task's cold part |
| `01 01 1e` | `tasks.summaries` | task |
| `01 01 1f` | `tasks.retention` | stage, since (wall nanoseconds), number |
| `01 01 20` | — | work root |
| `01 01 21` | `tasks.ended-work-by-project` | project, newest ended at, task |
| `01 01 22` | `tasks.ended-tracked-by-project` | project, newest ended at, task |
| `01 01 23` | `tasks.timeline` | task, newest at, source, number |
| `01 02 00` | `people.people` | party |
| `01 02 01` | `people.read-results` | party |
| `01 02 02` | `people.read-conversations` | party, task |
| `01 02 03` | `people.sign-ins` | sign-in |
| `01 02 04` | `people.roles` | project |
| `01 02 05` | `people.policies` | project |
| `01 02 06` | `people.answers` | person, the request's key bytes |
| `01 02 07` | `people.ended-reads` | task, party |
| `01 02 08` | `people.acted` | connector, the act's key bytes |
| `01 02 09` | `people.deletions` | project |
| `01 02 0a` | `people.public` | project |
| `01 02 0b` | `people.deleted` | project |
| `01 03 00` | `notes.entries` | name |
| `01 03 01` | `notes.lines` | scope (0 the deployment; 1 project; 2 project, goal; 3 project, connector, pattern; 4 party), name |
| `01 04 00` | `accounts.next` | none: one row |
| `01 04 01` | `accounts.accounts` | account |
| `01 04 02` | `accounts.sources` | account, source |
| `01 04 04` | `accounts.issued` | issued name's number |
| `01 04 05` | `accounts.facts` | account |

- **Logged ranges.** A task's terminals, its proposal decisions as a
  task's proposer, its escalation decisions, its ended record, its
  history, milestones and activity, and its attempts and holds are kept
  in its history log, not the map ([`logs.md`](logs.md)); their keys
  still name them, the task's number the first field after the prefix.
  A party's proposals' decisions, past periods and decided proposals
  stay in the map.
- **What has no family:** children that keep nothing durable (the views,
  the fleet, authority, briefs); what a run reports as it goes, since
  each committed turn holds what it said and did; a program's login on a
  host; a sign-in under way. An account's secret values are in the
  secrets' store ([`secrets.md`](secrets.md)).

## Ranges to intervals

The domain asks for ranges as predicates over its keys; the store reads
intervals:

- **each range maps to a short, fixed, ordered list of intervals,** and a
  page that exhausts one interval with room left goes on into the next in
  the same step, since skein-kv answers loads at once;
- **families loaded together are adjacent,** so each child's restart is
  one interval;
- **each mapping is checked** against the range's predicate over
  generated keys: every key the predicate admits lies in an interval,
  every key in an interval is admitted, and a restart's key's place, the
  domain's over its typed key and the component's over its bytes, names
  the interval that holds it.
