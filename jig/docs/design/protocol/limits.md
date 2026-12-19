Contract: the limits an operator or an application sets, by profile and by name, when each change applies, and the checks a start makes of them; every configuration's `limits` member, an application's base and its limits settings depend on it.

# Limits

- **Policy here, numbers in the code.** This document names limits and
  what they bound; the figures are `jig-protocol-config`'s stock, as
  module documentation and constants. Every name an override may take,
  with its unit, when a change of it applies and what it bounds, is a row
  of `jig/crates/jig-protocol-config/src/names.rs` (`names::NAMES`),
  which an application's reference pages print.

## The stock

- **The stock** is one set of every limit jig's children and components
  take, consistent with one another, for a project of fabrig's scale.
  `jig-protocol-config`'s `stock()` gives it.
- **Over a base.** An application reads a document's limits over a base
  of its own: `engine_over` and `worker_over` take it, and `engine` and
  `worker` read over the stock. An application's base is jig's stock
  with its own figures and derivations over it.
- **A document's profile.** `limits.profile` may be absent or
  `standard`, and either reads the base. Any other name refuses the start
  at that member, and the rest of the document is checked against the
  base, so that the refusal adds no bound the operator did not choose.
- **Overrides.** A deployment overrides any limit by its name, in
  `limits.overrides`, an object of names and numbers.
- **`small` is a test's.** Its figures are in the fixtures crate
  `jig-protocol-config-fixtures`'s `small()`, for tests alone. Below,
  "standard" means the stock and "small" means the fixtures' figures.

## Changing limits

- **Limits as settings:** the core's setting `limits` holds overrides of
  jig's limits, each a dotted name of `names::NAMES`, a value and a
  reason. The core keeps it and checks its shape alone. An application
  reads it at its start over its base with `with_overrides(base,
  overrides)`, by the names and checks a document's overrides take, and
  the problems it gives name the setting rather than a document's path.
  A document's `limits` and `memory_bytes` are then optional members:
  absent, `engine_over` and `worker_over` read the base, and
  `Engine.memory` is none. An application whose limits are settings may
  refuse them in its documents.
- **When a change applies.** Each row of `names::NAMES` gives `applies`,
  `names::Applies { AtOnce, Live, NextStart }`. `Live` is a time bound or
  a ceiling every holder reads at each use, which sizes no table, no
  carrier and nothing a link agrees at its opening or its hello states:
  `link.handshake_ms`, `link.hello_ms`, `link.stall_ms`,
  `link.backoff_ms`, `link.ceiling_ms`, `link.proved_ms`,
  `link.busy_ms`, `hub.event_bytes`, `hub.accounts` and
  `hub.turn_queue_bytes`. Every other row is `NextStart`, since the core
  and its children size their tables from their limits at their start.
  `AtOnce`, a raise everything holding a copy takes at once, is for an
  application's names; none of jig's has it.

## Derived in the reader

- **The stream carriers.** Where `clients.exchanges` or
  `clients_http.calls` isn't overridden, it follows the stream bounds
  after the overrides, the least the stream rule below takes.
- **A worker's hub slots.** Where a worker's `hub.slots` isn't
  overridden, it is its `slots`. One overridden below its `slots` is
  refused.
- **A person's words** (`people.words`): by default the deployment's
  message bound, `tasks.message_bytes`, as it stands once the
  configuration's overrides are read, up to the client wire's ceiling on
  a person's words; a configuration that names `people.words` keeps its
  own. A named figure is never above the message bound: the start is
  refused, naming both. It bounds a person's opening words and a spec
  they write, a message, a question's reply, an escalation's rejection
  and a settings proposal's reason, each refused past it in the people
  child's words; `Me`'s `words_bytes` gives it to clients.
- **The accounts driver's listeners** are twice the sign-ins at once
  (`accounts.sign_ins`), so that a sign-in started again has room while
  the one it cancels settles.

## Overrides and startup checks

- **Client pressure overrides.** `clients.queued_bytes` is a u32 byte
  ceiling for one stream, including its in-flight record;
  `clients.exchanges_per_client` is a positive u32 count of exchanges in
  flight per sign-in, shared by its clients, a batch one whatever its
  members; `clients.reads_per_client` and `clients.openings_per_client`
  are positive u32 counts of reads and of watches' openings in flight per
  sign-in, each a read's or an opening's whether alone or a batch's
  member. The reader checks them through the component's validity
  predicate after applying overrides.
- **Stream overrides carry their calls.** `clients.streams`,
  `clients.exchanges`, `clients_http.streams` and `clients_http.calls`
  are positive scalar overrides. When any is overridden, both carriers
  (`clients.exchanges` and `clients_http.calls`) must hold the larger
  stream bound plus four ordinary exchanges. The component's exchange
  bound also carries every call the HTTP mount admits. The reader checks
  them together and refuses an undersized carrier by its bound's name.
- **Checked whole at startup, where limits size an edge:** the terms of
  the workers' channel follow from the same limits. No sum of worst cases
  is checked against memory: an engine's `memory_bytes` is the
  application's byte budget, handed to it unchecked, and a worker's is
  optional, since no worker reads one.
- **Made projects count too.** Authority's and people's `projects` bound
  every project the deployment holds, seeded and made after the first
  start: a deployment that makes projects configures room past its
  seeds, and a `MakeProject` past either is refused as a limit.
- **Configured projects fit both owners.** After every override is
  applied, the actual distinct configured project count, including
  ownerless rows, fits authority's project capacity, and that count plus
  one, the deployment's roles, fits `limits.people.projects`, the people
  roster's capacity. A violation is `What::Bound` at the projects path,
  before the first start writes anything. The count is the configured
  rows, not a list's allocated capacity, and the deployment's roster is
  the only one implied. `Core::new` asserts the same people-roster
  relation as a programmer precondition.
- **The people codec's envelope.** The limits that bound a field of the
  people store's records are checked against its codec's ceilings, and a
  limit past one refuses the start, naming the field, its figure and the
  ceiling.

## Public reading

- **Public reading's limits,** the clients' component's:
  `clients.public.reads` in flight; `clients.public.rate` reads per
  second and `clients.public.rate_burst`, the most its bucket holds;
  `clients.public.bytes` of answers per second and
  `clients.public.bytes_burst`; `clients.public.answer_bytes`, the
  ceiling of one answer; and `clients.public.max_age` in seconds, at most
  60. The HTTP mount's `clients_http.public_calls` in flight. The root's
  public watermark follows from its watermark, and the root keeps no copy
  of these. The core's public index: `core.public.goals`, live goals per
  board, `core.public.ended`, ended goals kept per project,
  `core.public.lines`, lines per goal and delegates per card, and
  `core.public.depth`, a card's lineage. Every profile's public figures
  are zero, a rate of zero answering every public read busy: a
  deployment that opens sets its own.
- **Their relations, checked at start** once the rate is above zero (with
  a rate of zero only `max_age`'s bound is), each refusing the start at
  its path: a burst at least its rate, but for a rate of zero;
  `answer_bytes` within `bytes_burst`, every jig kind's and every
  declared application kind's bound within `answer_bytes`;
  `clients_http.public_calls` within `clients.public.reads`; `max_age` at
  most 60; and the public index's memory, its goals and ended goals times
  its lines at 128 bytes a line, times the deployment's projects, within
  a `u32` of bytes.
- **The role `public` has no number:** a policy, configured or in the
  rules, names roles by number, so none can name the public party's.

## Charters and models

- **Charters' budgets:** each charter's turns and time are above its
  reserve's, and its default budget holds its reserve and one of its
  default model's most costly completions, or the engine's start is
  refused, naming the charter. A task's chosen model is checked with its
  run's check.
- **A charter's documents:** at most `tasks.charter_documents` per
  charter, each priced within a charter's part of the worst case at its
  bounds: a name at jig's pattern bounds, a path's 256 bytes and a
  heading's 80. The connector that gathers them prices their sections
  within its brief budgets.
- **A charter's parts:** at most `tasks.charter_parts` per charter. Each
  part's instructions count in the charter's stored policy, with the two
  bytes of the blank line that joins them to the text before, and its
  `on` as one set; so the charter stays within `core.run_bytes` whichever
  parts a run reads, and parts make a run read less, not the charter
  store less.
- **LLM accounts' bounds:** accounts in the deployment, accounts per
  holder, sources per account, sign-ins at once (moves out and in count
  among them), program sources per worker, and a credential's bytes,
  which bound a key. Within them the accounts' table, skein's accounts
  driver, the hub's grants, a worker's `sources` and `logins` and the
  secrets' store are sized; a request that would pass one is refused,
  naming it. Clients receive at least the engine's document lines in each
  account, source and sign-in list.
- **The sign-in's redirect.** A sign-in waits for its redirect only
  within the sign-in deadline (`accounts.sign_in_deadline_ms`), a limit
  of the driver's. The driver reads a returning redirect within its own
  bound, `redirect_bytes`: at least what holds its client's registered
  URI, code, scope, state and issued client id at their bounds (skein's
  `redirect_room`). Its listener's request head, `server.head`, holds a
  browser's request for a redirect at that bound, cookies for `127.0.0.1`
  among its fields (skein's `listener_head`). The address the driver
  sends out stays within the accounts' address bound, `ADDRESS`
  (`url_bytes`). A profile whose driver holds less than either, or sends
  out more, is refused at the driver's member
  (`limits.driver.redirect_bytes`, `limits.driver.server.head`,
  `limits.driver.url_bytes`), and an override of `accounts.sign_ins` or
  `accounts.sign_in_deadline_ms` whose driver would is refused at its
  name. The driver's own over-long listener redirect ends its sign-in
  with the long-answer page. The accounts protocol carries its failure as
  `SignInAgain`; its address's length and bound stay at the driver's
  terminal.
- **A move out** waits for its client's *written* only within the move's
  deadline, the accounts child's, past which the move is cancelled; it is
  positive, or the start is refused.
- **A model's description** is optional. When present it is nonempty
  text of at most 512 bytes (`MODEL_DESCRIPTION_BYTES`), or the start is
  refused at the model's `description` path.
- **A model's prices and unit** are positive, including `cache_write`
  when given, or the start is refused at its `prices.<member>` path.
- **Configured models** are at most the bound on models an authority
  names, or the start is refused.

## Requests and retained answers

- **Operations per request,** the people child's limit on a compound
  request, is at least the larger of *delegates per task* plus one and
  *goals per project*, both the tasks child's, or the start is refused
  (below). So closing a conversation, each of its live delegates
  cancelled or moved and the conversation then cancelled with a grace,
  fits one request; and so does reordering every live goal of a project.
- **Request-answer capacity** is shared engine-wide: retained answers
  plus the ordinary pending flights that reserve answer places, not a
  per-party allowance or a network-concurrency limit. Ordinary admission
  reserves an answer for success or permanent routed refusal, and never
  evicts an unexpired answer. Replay or conflict for a retained key and
  joins or conflicts for a pending key precede new admission. A
  top-level `Seen` neither reserves nor saves an answer; its flights use
  the pending, waiter, load, journal and output room independently, even
  when completed-answer places are full. These exceptions change no
  configured limit or worst-case figure. Ordinary unique-key workload,
  permanent refusals and pending reservations still need room throughout
  the advertised retention. Stock profiles size that room from a daily
  conversation workload per configured party (creation, messages and a
  decision), with fivefold headroom shared by all deciding acts,
  permanent refusals and pending reservations. The calculation lives
  beside each profile's answer limit; the advertised retention stays a
  day.

## Retention and checkpoints

- **Retention's horizons** are three limits of the core, the same in
  every profile: an ended task's turns, its full record and its summary
  (`retention.turns_ms`, `retention.records_ms`,
  `retention.summaries_ms`). The start refuses a horizon of 0 and three
  out of order.
- **Checkpoints kept,** `store.checkpoints.keep`: how many of the newest
  checkpoints the store keeps, the same in every profile. An override is
  a number from 1 to 64; any other refuses the start, naming it.

## Deployment and application limits

- **A template's grace** is within the tasks child's limit on a grace's
  span, or the start is refused, naming the template.
- **The deployment's message bound** holds every kind of message a
  task's inbox admits, as a run renders it with its sender's label: a
  party's words and questions by the people child's bound, which is at
  most it, and every other kind by its own. Whether a host's agent takes
  messages that large, and runs the engine's charters, is the fleet's to
  check at its hello, never configuration's.
- **Settings' limits,** the core's: the revisions held besides the
  newest, and the charter versions they read besides the newest's, each
  priced in the core's worst case, the tasks child's and the fleet's
  tables sized for the charters and the versions together; the history,
  the revision records the store keeps beyond those held; and the pending
  proposals of settings, each priced at a whole set. The current
  settings, the defaults and the changes over them, are priced at two
  whole sets within the counts and bytes above. Each is positive, or the
  start is refused, naming it; settings held past one lowered since
  refuse the start, saying which.
- **The fleet's needs bound** (`fleet.needs_bytes`) holds the configured
  charters' agent needs, in owned bytes, as the fleet counts them, or the
  start is refused as `What::NeedsBytes { bytes, limit }` at
  `limits.fleet.needs_bytes`, as a policy past its budget is as
  `What::PolicyBytes`. Stored settings whose needs pass it refuse the
  start as `NeedsPastLimit`.
- **An application's kinds of settings** declare a value's largest bytes
  and the values per scope, which enter the core's worst case for what it
  keeps of each setting, and the connector's for the values it keeps; a
  default past either refuses the start, naming the kind.
- **The application's limits** are its own members, checked in the same
  sum.

## Capacity relations

Capacity dependencies are checked after all overrides, before family
admission. `What::Capacity` retains the source member, configured count,
dependent member and required minimum. A failed relation names its
source and the dependency to raise, without labeling unrelated overrides
invalid. Raising a dependency still requires the resulting profile to
pass every admission check.

The relations are every "at least" between two configured limits that
the core's and its children's admission holds, checked in this order,
each naming its source first and its dependency second: twice
`tasks.tasks` within `people.inbox_tasks`; `tasks.delegates` plus one
within `people.operations`; `tasks.project_goals` within
`people.operations`; `people.operations` within `tasks.tasks`;
`authority.grants` plus three within `notes.scopes`;
`tasks.message_bytes` within `tasks.inbox_bytes`; `tasks.run_inbox` and
`people.inbox_entries` within `tasks.inbox_messages`; `tasks.exemptions`
within `tasks.tasks`; `fleet.configured_workers` plus one within
`people.program_hosts` and `accounts.program_hosts`;
`fleet.worker_name_bytes` within `people.program_host_name_bytes`;
`accounts.program_names` within `fleet.program_sources`;
`authority.roles` within `documents.roles`; the inbox's waiting room,
twice `tasks.inbox_messages` with `authority.roles` and four, within
`people.inbox_recipients`; the accounts' credentials with their accounts,
up to the models' 64, within `fleet.grants`; and the larger of the
accounts' credentials and their accounts, up to the models' 64, within
`authority.accounts`. The first three are checked whatever their
figures, so a zero `people.operations` is refused as `tasks.delegates`
needing `people.operations` of at least its count plus one. After them a
relation with a zero on either side is not checked: a zero is a bound,
refused as an override past its family's bound.

On the engine's `hosts`, `fleet.configured_workers` and
`fleet.worker_name_bytes` fit within the link's `link.names` and
`link.name`, or the start is refused at the link's override.
