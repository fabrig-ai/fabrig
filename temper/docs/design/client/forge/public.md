Contract: what a visitor may read of a public project's forge without signing in, and what never crosses to one, over [`public-v1.schema`](../../../../crates/temper-client-protocol-wire/schema/public-v1.schema); visitors' browsers, jig's public reads and the trust of every private project depend on it.

# The forge's public documents

What a visitor reads of a public project's forge, without signing in
(jig's `domain/people/public-reading.md`): the forge's public projections, beside jig's board and cards. Each
is a record of its own, made by a projection from the forge's state,
never a cut of a panel: a field is in it only once added there. None
holds words, a configured name, an internal number or a forge's address:
no string at all (3).

## 1. Their kinds

Declared by the forge family to jig's clients' component at start, read
by jig's `PublicRead` (jig's `protocol/client/public-reads.md`), each naming a public project first, made by the forge child from
its state and encoded there in `public-v1`, and carried in jig's
`PublicApplication`, whose list names every task a record refers to by
its place (jig's `client/domain/contract/README.md`):

| Kind | Names | Answered with |
|---|---|---|
| *change* | a project, a public change's task | `PublicChange`: the change's task; its head's hash; its step, without words; its hold's kind; CI's state; its gates, each its number, kind, whether it blocks and its verdict; its repairs, resolutions and updates, used and allowed; its way; and whether it is a member of a public landing |
| *landings* | a project | `PublicLandings`: the public landing that holds the turn, if one does; the project's public landings, newest first, then its public queue merges, newest first, together within the panel's bound, each its members' tasks, its phase and its landed commits' hashes, a queue merge's phase landed and its one commit; and each landing branch's queue, as its public changes in order, each its task, its public goal and when it became ready |
| *landing* | a project, a public change's task | `PublicLanding`, of the public landing that change is a member of: its phase; its hold's kind and counts; its members, each its change's task, its base's, candidate's and landed commits' hashes, and its gates, each its number, kind, whether it blocks and its proof's state; its stale proofs' count; whether it holds the turn. Of a public queue merge, where the change has no landing: phase landed, no hold, each of its changes a member with its landed commit alone and no gates, its counts zero, and no turn |

## 2. Which are public

jig's rule (jig's `domain/people/public-reading.md`), applied by the forge to
the public tasks jig's core hands it with the ask:

- **A public change** is a change whose task is public. A change
  outside every goal's tree (a queue may hold one) is not, nor is a change of another project.
- **A public landing** is a landing of the project whose every member
  is a public change. A landing with a member that is not, a pin-only
  member among them, is not public at
  all: it is absent from *landings*, and *landing* through any of its
  members is unknown. A landing's own task, which the deployment
  requests for the project, is never
  named: a public landing is reached through one of its members.
- **A public queue merge** is a landing the landing log holds
  with at least one change,
  every one of them a public change that went by the queue. A queue's
  merge has no landing's row or task, so the log is its record and
  its change's task the way to it. Past the log's ring, or once jig no
  longer hands one of its changes' tasks, it leaves *landings* and its
  *landing* is unknown. A change by turn is never one: it is read through
  its landing, while that landing's row lasts.
- **Filtered before it is ordered or counted:** a queue lists its
  public changes alone, in the queue's order; a change's place and the
  tasks ahead of it are not given, since they count changes that are
  not public; the turn is given only when a public landing holds it;
  every count is of public members.
- **Named through the list:** every task a record names, and the goal
  a queue's change serves, is one of the tasks jig handed, listed in
  the answer's tasks for jig's core to check again before it answers
  (jig's `domain/people/public-reading.md`). A task jig did not hand is never
  named.

## 3. What crosses, and what never

- **Structure and mechanics:** steps and phases, holds' kinds, CI's
  states, gates' numbers, kinds and verdicts, counts, commit hashes,
  times to the second, a run's state.
- **No address on the forge:** no record holds a repository's, a pull
  request's, a commit's or a CI run's address. A forge answers a stranger
  404 on a private repository, as every box's is, and the forge's state
  does not hold which are public: whether a repository is private is read
  only in the list of what can be adopted, and kept nowhere ([`README.md`](README.md), its open questions).
  So a visitor reads a commit's hash as text, never a title, body or
  message, and a repository's owner and name never cross.
- **A step without words:** the step's name; for a repair, its
  reason's kind (CI, a gate's number, semantic) without its words; for
  a landed change, its merge's hash.
- **Never:** a question's line and every question, an authority
  hold's reason, a verifying or red tier's text (the step carries the
  tiers' count alone), a change's or a landing branch's name, a gate's
  or a charter's configured name, a review's words, a result, findings,
  the outbox's descriptions, a forge's credentials, installations or
  accounts, the settings, a logged landing's branch, title or pull
  request's number, and a task's or a project's number.
- **Every field's source:**

  | Field | Source | Made by |
  |---|---|---|
  | a task, a member's task, a queue's change and its goal | the change's or landing member's task, the goal of its public tree | its place in the answer's tasks |
  | a head, base, candidate, landed or merge hash | the change's and landing's commits; a queue merge's landed hash, the landing log's commit | as is |
  | step, repair kind, hold's kind, phase, CI's state, way, proof's state | the change's and landing's state | its kind alone, never its words |
  | a gate's number, kind, whether it blocks, verdict | the landing rule's gates and their verdicts | never the gate's name |
  | counts used and allowed, stale proofs | the change's and landing's counters | public members alone |
  | when it became ready | the change's `ready_since` | to the second |
  | a live landing's wait | the landing's latest wait | its name alone, never what it names: no change, gate, run or landing, no since or bound |

## 4. Their records and golden

- **A schema of their own,** `temper-client-protocol-wire`'s
  [`public-v1.schema`](../../../../crates/temper-client-protocol-wire/schema/public-v1.schema), versioned apart from the family's other records:
  its records name only one another and scalars, never a record of the
  panels' schema, so a field added to a panel never reaches a visitor.
  A test reads the schema and refuses a name from elsewhere.
- **The golden of the whole reachable wire shape:** a text file beside
  the schema, [`public-v1.fields`](../../../../crates/temper-client-protocol-wire/schema/public-v1.fields), listing every record and enum reachable from the kinds'
  answers, each field with its type, tag and default and each variant
  with its tag and payload, which a test compares with the schema. Any
  change shows in review as a public one; adding a field passes the
  user's test, that no agent wrote it.
- **Bounded** as the panels are (`Bounds`), each list within its
  panel's bound, so each kind's largest answer is known at start and
  declared to jig.
