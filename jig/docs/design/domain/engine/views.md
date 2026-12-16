# Views

The views child domain keeps parties' watches, and paces what each is
delivered; the core makes the documents they deliver, and answers
parties' reads, from what its children hold. What a watch shows, and
what a client reads, is the client's contract
(`../../client/domain/contract/documents.md` and `../../client/domain/contract/reads.md`, section 1, and `../../client/domain/contract/watches.md`, section 1); what the core
computes for them is said below (1 to 6).

- **Watches:** jig's subjects (`../../client/domain/contract/watches.md`, 1.1):
  `me`, the signed-in party's own document (1); a task; a task's
  tree; chips, a bounded set of tasks; the party's inbox, across
  projects; a task query's live lines (2); a project's summary (7); a task's live run; the
  party's LLM accounts (../accounts.md, section 5); the deployment; and an application's own subjects, through the root to the
  connector that owns them. The other objects a client shows (a
  proposal, an escalation, a question, a person task, a result, a task's
  activity, a task query's ended part, a project, a note) are read, and
  read again when a watch that names them moves.
- **An application's subjects name their scope,** as its reads do, since
  the core cannot read a connector's subject: a project, the deployment,
  or the party's own, what is the signed-in party's across projects. The
  core admits a watch or a read of one on the party's sign-in and their
  role in that scope, the party's own on the sign-in alone, and on the
  views' limits, as it admits jig's; whether the subject is in that
  scope, and what the party may see of it, is the connector's to judge
  (../connectors-facts.md, 1.5). Its watches and reads carry a window, as jig's
  do (`../../client/domain/contract/watches.md`, 1.5). Only the document, or why
  there is none, crosses back; the root only routes.
- **Public reads** (../people/public-reading.md) are the public party's,
  with no sign-in: the core admits one only on its public index
  (../people/public-reading.md, 9), the project first, then the task, before any other
  work, and answers every other unknown alike. It makes jig's public
  documents (projects, a board, a card) by their projections from the
  index alone, within the board's bounds, never scanning the live tasks
  or loading from the store; an application's it asks of the connector
  that declared the kind, handing it the project's public tasks, and
  checks the tasks its answer names again in the step that completes
  the read (../people/public-reading.md, 10). It keeps the index with every decision
  that changes what is public (../people/public-reading.md, 7), building a project's
  entry from its live tasks at start and when it is made public.
  No watch is opened, nothing is marked, nothing is committed.
- **Level-triggered,** as facts are (../model.md, section 4). A delivery is
  the subject's whole current document, within the watch's window, made
  by the subject's owner when the delivery is made: the core, or a
  connector through the root. A watch has one delivery in flight; a
  change meanwhile marks it, and the next delivery, once the watcher has
  taken the last, is made from the state as it is then. Changes in
  between are coalesced, never queued. A project's summary is the one
  subject made once for all its watches and delivered as that snapshot,
  at its pace (7). A watch ended with a delivery in
  flight ends once that delivery is taken or dropped
  (`../../protocol/client/README.md`, section 5). A delivery equal to the
  one its watcher last took is made and compared, and the clients'
  component sends nothing and settles it as taken
  (`../../client/domain/contract/watches.md`, 1.2): the core makes every
  delivery it would make otherwise, and a mark meanwhile makes the next. An unwatch whose watcher the
  core does not know receives an unwatched ending behind the commit
  barrier, so closing its stream does not wait on an absent watcher.
- **Finishing belongs to the core** (../root.md, section 3). Gathered subject
  changes, retained writing's proof reconciliation and unreported watch
  endings remain owed after a projection pass defers them. A closing watch
  awaiting its delivery or stream acknowledgement waits on its child;
  repeating its ending is not finishing work. Sign-in expiry reaches the
  core through the people's timer (../people/README.md, section 3); stopping still
  completes watch endings and the drain notification (`restart.md`, section 5).
- **An ended task or tree opens as a finished read**
  (`../../client/domain/contract/watches.md`, 1.2). Construction uses a bounded
  task load (`decisions.md`, 1.3), held behind preceding commits. The core
  checks the sign-in and retained row's project on completion, makes the
  final document without restoring the row, and closes the watch after
  its delivery terminal. A close during the load drains construction
  without delivering. Live watches are paced as every watch is.
- **Watches are never stored.** A restart (`restart.md`) starts with none,
  and is told nothing of the deliveries made before it; each client
  opens its watches again (`../../protocol/client/wire.md`, section 2).
- **A slow watcher never holds the engine up,** and is never told it
  missed anything: it sees fewer deliveries. What the views child keeps
  per watch is its subject, its window, and two marks: a delivery in
  flight, and a change since; and, where its last making had a part
  refused busy, which load refused it (2). A task query's subject is its
  keys, its order and its parts, of a fixed size; an inbox's, its party,
  its project and its parts (`../../client/domain/contract/cards.md`, 2).
  The digests are the clients' component's. Nothing grows.
- **Marked by commits:** each decision's commit names the tasks, projects
  and parties it touched, and the views mark the watches they concern:
  - *a task touched:* its own, the trees along its lineage, chips
    naming it, and every task query it matches before the decision or
    after it (2);
  - *what a task waits on moving:* the same watches of the tasks along
    its lineage (3);
  - *a task moving between its project's summary's phase counts:*
    that project's summary, at its pace (7);
  - *a party touched,* their entries, a turn of a conversation they
    requested, their read positions, their roles or pools, or a policy's
    templates in a project of theirs: their `me` and their inbox watches,
    a project's among them;
  - *a task touched that an inbox watch's row shows,* its card's or a need's
    parts' (`../../client/domain/contract/cards.md`, 5): that watch.
  - *an LLM account touched,* its source, state, order or uses, a
    program's login reported on a host, or a sign-in or a check begun or
    ended: the `accounts` of the parties it concerns, and the
    deployment's (../accounts.md, section 5).

  A connector marks its own subjects (../connectors-facts.md, 1.5).
- **Durable before shown:** a delivery waits for the last commit made
  before it, as every read's answer does (`decisions.md`, 1.2).
- **History is the store's.** What a client shows of the past (a task's
  results, its activity, a plan's revisions and why, the ended tasks a
  query finds) is read (`decisions.md`, 1.3), paged, never held.

Nothing the core decides depends on a view arriving.

## 1. `me`

- **The signed-in party's own document,** about whoever the credential
  belongs to; no party watches or reads another's. The core makes it
  from:
  - the people child: the party, their kind, login and name; their
    projects and their role in each; what waits for them, counted
    exactly, and their updates unread, counted up to a limit; their read
    position over results; their role in the deployment, if any;
  - authority: their pool in each project, and what they may create,
    the bounds a draft is compared with, their allotment left among
    them;
  - the templates: each of their projects' merged templates.

  What it carries, field by field, is the client's contract's
  (`../../client/domain/contract/documents.md`, 1).
- **Templates are served, never used.** The core keeps the
  current templates, the newest revision's (`settings.md`;
  `../../protocol/configuration-templates.md`, 1), and
  each project's policy's overrides of them (../authority.md, section 6)
  only to merge them, per project, into `me`. No decision reads one: the
  client fills a template into an ordinary request, which the core
  checks as one written by hand, so a template grants nothing, and a task
  keeps the values it was made with, never which template gave them.
- **A resolved default beside intent.** Each effective template in `me`
  carries `resolved_default: Option<LlmChoice>` beside its configured
  LLM choice. An explicit template choice previews the members it
  names, and each member it leaves as an omitted choice's preview gives
  that member, `None` where it leaves the main and that gives none
  (../tasks/models.md, 7). For an omitted
  choice, the core takes what a run's check would take now for a task
  keeping no account (../accounts-uses.md, 1.3) made from the template in
  that project: the first model in the order of its charter, the template's
  executor bound by name through the project's newest set as that task's
  would be (`project-charters.md`, 4),
  with an account usable now, at its default effort, under the effective
  creating authority and with the
  current receiving party as payer. A project's newest set taken moves
  the `me` of every party with a role in the project. No usable model, or an executor still
  *chosen*, gives `None`. This is an observation, never admission or
  an account reservation. The client's shapes keep the configured
  intent, never copy the preview into a request. A task made with an
  omitted choice keeps none, and each of its runs' checks takes its
  models (../tasks/README.md, section 3; ../accounts-uses.md, 1.3);
  the preview changes no task or core store layout.
- **The offer** (`../../client/domain/contract/documents.md`, 1), per project: each
  model of configuration's order that the party's authority there allows and
  an account usable now for the party as payer can run (../accounts-uses.md, 1.3) and
  allows (../accounts-lists.md, 1), with those accounts. A direct source's account needs no host, so that a
  worker's restart takes no model away and what `account list` calls usable
  is offered; a program's source needs a connected host that has reported
  its login usable. A
  provider with no such account gives no model, whatever is configured of
  it. An application's agent that proposes settings, as temper's Ask temper,
  may name the same list for its task's payer, through the same function. It is an observation, as the preview is;
  a run's own check decides.
- **Marked** as any of it moves. A pool's amount left moves with spend;
  account and source changes, a program's login reported on a host, a host
  connecting or leaving, policy, membership and effective-executor changes
  invalidate the affected offers and previews.
  Its marks are coalesced, as every watch's are.

## 2. Task queries

- **One query for every list of tasks.** A task query names keys, an
  order and a window: its keys among project, requester (a party or a
  task), root, parent, label, phase class, executor kind, tracked and
  work roots only;
  its order one of number, last change, last activity, priority and
  ended at; its window by cursor (`../../client/domain/contract/reads.md`, 1.1).
  Its rows are task lines, the one record every list of tasks is made of
  (`../../client/domain/contract/documents.md`, 1): its live tasks first, in its
  order, then its ended ones, each group with its own cursor. Its live
  lines are watched; its ended ones are read, a page at a time. The core
  admits it on the party's role in the project it names, or, naming
  none, for tasks whose requester the party is
  (`../../client/domain/contract/watches.md`, 1.1).
- **Live tasks are scanned.** The tasks child keeps no secondary index,
  and its live tasks are bounded by its limits (../tasks/README.md, section 6), so
  a query's live part is one pass over them, whatever its keys, keeping
  the window's rows in order. The fixed set of keys bounds what marking
  compares and what a query carries, never the filtering.
- **Ended tasks are found through indexes** in the store, which the tasks
  child saves in the decision that ends a task (`../../protocol/store/loads.md`,
  3 and 4):
  - *by requester:* every ended task whose requester is a party, by that
    party and the label;
  - *the ended delegates',* for a query naming a requester task or a
    parent: that task's ended delegates;
  - *by project with work roots only:* ended work roots, by project;
  - *by project, tracked:* the ended tracked tasks, by project, whatever
    their label or flags;
  - *otherwise by project:* only the ended tasks flagged *listed*, by
    their project and label. The flag is the task's, set when it was
    made, so the core reads no template to index.

  A query's keys choose one index, in that order: a requester party; a
  requester task or a parent; a project, with work roots only, tracked,
  or neither (`../../protocol/store/loads.md`, 3).
  Its other keys, the root among them, filter that index's rows as a
  page walks them: a page holds the rows they keep, walks on past the
  rest within its bound, may come back cut, and the next page goes on
  from the last row examined. A query whose keys choose none has no ended part, and its
  answer says so. The decision that forgets a task forgotten once read
  erases its index rows (4); retention erases the rest with their
  tasks (`../../protocol/store/growth.md`, 1.1).
- **What a query never finds:** words in a text (`../../protocol/store/README.md`,
  section 11); ended tasks by outcome, resource or spend; tasks by a
  procedure's parameters, which belong in the application's own records
  naming the tasks; ended tracked tasks across projects.
- **Each line** comes from its live task, or from an ended task's index
  row joined to its record, with what only the core can give: what the
  task waits on (3), and, for a conversation, its unread count
  (4).
- **Marked by a task it matches,** before the decision or after it, so a
  task entering a query, leaving it, moving within its order or ending
  marks it. Matching compares the task's fields, and its lineage's root
  and parent, with the query's keys: a bounded comparison per watch. The
  core gives the views each touched task's keys as they were and as they
  are.
- **An application's parts, made per row**
  (`../../client/domain/contract/parts.md`). The application declares its
  kinds in the core's configuration, each a `PartKind`: its `owner` (the
  family's number), its `kind`, the `connector` that makes it, its
  `bytes`, and its `inputs` (`PartInputs`: `line`, `notes`, `delegates`,
  `delegate_notes`, `records`; `../connectors-facts.md`, 1.5). The core's
  `TaskQuery` carries the parts the clients' component passed it as
  served, each a `PartAsk { owner, kind, version }`, and its `TaskLine`
  their answers, each a `RowPart`: `Made` with its record's bytes,
  `Unknown`, or `Failed` with a `PartFailure` (`Busy`, `TooLarge`,
  `Unreadable`); the component puts back, in their places, those it
  answered `not_served`. Making an answer or a delivery whose query names
  parts:
  - the core makes the rows as before, the live ones by its scan and the
    ended ones once loaded, and answers at once `Unknown` each part whose
    kind no `PartKind` declares;
  - for each connector the rest belong to, it asks once,
    `parts::Ask::Lines(PartsAsk { token, party, kinds, rows })`: the kinds with
    their versions, in the query's order, and the rows' lines as made;
  - the connector answers `parts::Up::Lines { token, parts }`, a
    `MadePart` (`Made` with bytes, `Nothing`, or `Failed`) for each row,
    kind by kind, in the ask's orders, within the decision or after its own
    loads, and `RowPart` carries `Nothing` as it came;
  - the core keeps the answer pending meanwhile, a read in its `Pending`
    and a watch in the views' *making*; it checks each part against its
    kind's `bytes`, answering one past them `TooLarge`, and an answer of
    the wrong shape `Unreadable` for every part it was to give; then holds
    the answer or the delivery until durable, as any (`decisions.md`, 1.2).
    A read ended or a watch closed while it waits drops the answer when it
    comes. Each pending answer holds one load slot until its parts are in,
    so the asks under way are bounded as reads are (`decisions.md`, 1.3).
- **A watch's part refused busy is made again**
  (`../../client/domain/contract/parts.md`, 5): a watch whose making
  answered a part `Busy` for want of the core's load slots waits on them,
  and one with a part a connector answered `Busy` waits on that connector.
  The core marks a watch waiting on its slots changed once they have room
  with no read waiting for it (`decisions.md`, 1.3), and a watch waiting on a connector at the connector's `parts::Up::Freed`,
  routed by the root through `Event::Connector`; a making that answers no part
  busy ends the wait. What a watch waits on is kept with it, bounded by the
  watches. A connector sends `Freed` once the loads that refused a part have
  room, once for all it refused since it last sent one
  (`../connectors-facts.md`, 1.5).
- **An inbox's rows carry their cards and parts**
  (`../../client/domain/contract/cards.md`): an inbox watch naming a
  project is made from the party's entries that show in it, filtered before
  its window is cut, with its totals counted over them. Each row's card is
  made as its object's read makes it, from live state, with none where that
  read would load from the store. A need row's parts are asked of their
  connectors as a query's rows' are, the lines handed being the live lines
  of the rows' tasks, a need with no live task answered `Nothing` without
  asking. A question's need stands under the task asked, a conversation's
  under the conversation, so its row's facts also carry the question it
  is and, where its sender is a live task of the project, that sender and
  its requester chain, nearest first: the part made for the row is that
  question's, two questions of one task asking two rows. An in-process
  fact of the parts ask, it moves no layout.
- **Marked by a part's inputs** (`../../client/domain/contract/parts.md`,
  5): besides the marks above, a task is touched for an input, and marks
  the watches whose query names a kind with that input and which it
  matches: for `notes`, a note made, edited or deleted in its scope
  (`briefs.md`, section 2); for `delegate_notes`, the same in a delegate's
  scope; for `delegates`, a delegate touched; for `records`, its
  connector's `parts::Up::Marked { tasks }`, routed by the root through
  `Event::Connector`. Such a touch of a task that has ended
  grows the ended mark instead (below).
- **The ended group's mark** (`../../client/domain/contract/parts.md`,
  6): the core keeps, in a bounded table, the commit position at which
  each ended index key last changed: a party and a label, a requester task,
  a project and a label, a project's work roots, or a project's tracked
  tasks (`../../protocol/store/loads.md`, 3), moved by the decision that ends
  a task into it and by the one that erases its rows;
  and per project, or the deployment for a query naming none, the position
  at which an ended row's part last moved. An entry the table lets go
  raises its floor, and every key reads at least the floor, which starts
  at the first position after a restart. A query's mark is the greatest of
  its index key's entry, its project's part entry and the floor; a query
  with no ended group has 0. A read takes it as it begins, a delivery as
  it is made, and the watches whose mark grows are marked changed. The
  table is kept nowhere.

## 3. What a task waits on, and its last activity

Two values each task line and each task's document carry (../tasks/README.md,
section 3):

- **What it waits on is computed,** since only the core holds a task's
  tree and the entries waiting in it together. It is never stored, so no
  restart finds it stale. It is the first of:
  - *a party,* when an entry in the task's live subtree, itself
    included, waits for a party: a question put to one, a proposal or an
    escalation waiting at parties, a person task addressed to a party or
    a role. It names whom the oldest such entry waits for, a party or a
    role, and how many wait;
  - *nothing,* when it is working: its run live and not waiting;
  - *its question,* when it is active and kept by its own unanswered
    question to its requester (../tasks/lifecycle-endings.md, 1), which no
    entry for a party covers since its requester is a task: the number
    of the oldest such question, the one the keep names. It comes
    before its dependencies and its delegates, since its requester's
    answer is what moves it, and an idle task kept so is never shown as
    waiting for news. A question asked or answered commits on the
    asking task, so its watches are marked as its other waits' are;
  - *its dependencies,* when it is kept (../tasks/lifecycle-endings.md, 1): the pending
    ones, the oldest first, and how many;
  - *nothing,* when its connector has reported a wait for it
    (`waits.md`, 4 and 6), with or without live delegates: its line's
    first wait names that wait itself;
  - *its delegates,* when it has live delegates;
  - *news,* when it is idle, its run parked or waiting, or its procedure
    waiting on its facts: what moves it next is a message its wake
    policy lets through, or a fact its connector reads (../tasks/messages.md, 3;
    ../connectors-procedures.md, 1.2);
  - *nothing,* otherwise: its phase says what it waits for (its
    dependencies, its holds, its closing), or it has ended.

  The core computes it as it makes a line or a document, by a walk of
  the task's live subtree, within tasks per tree. It is the summary of
  the task's waits (`waits.md`): the same walk makes them, and this
  value comes from them by the rule above, so the two never disagree.
  A line carries its first wait and its nearest bound beside it, and a
  document every wait of the task's own (`waits.md`, 4). An entry for a party
  made or ended, and a delegate made or ended, touch every task along
  its lineage, within the depth limit, so their watches are marked
  (`views.md`).
- **Its last activity is kept** on every task: a wall time, set by the
  decision that commits its cause, words the task heard, a turn its run
  committed, or a delegate's end (../tasks/README.md, section 3). It orders lists,
  moves no revision, and stays on the ended task, so a query's ended
  rows show it.

## 4. Conversations

- **Known by its flag,** never by its charter, its label, or the
  template that made it (../tasks/README.md, section 3). Only an agent's task
  carries it, so its turns are its transcript's (`executors-transcripts.md`, 1).
- **Its turns are entries for its requester,** while that requester is a
  party: a turn committed is an update for them, and marks their `me`,
  their inbox, and the queries the task matches.
- **Read positions are the people child's** (../people/README.md, section 5),
  moved only by the party's `Seen`. A line's unread count is the task's
  turns past its requester's position. There is one per task
  flagged conversation, its requester's, so they number at most the
  tasks flagged conversation:
  - *a live task's,* in the people child, restored at start (`restart.md`);
  - *an ended task's,* moved to the store by the decision that ends it,
    never held, and joined by a point read where a party reads the
    conversation or a query's ended row (`decisions.md`, 1.3), so an ended conversation
    reads with what its party had read.
- **A task's retention class** says what becomes of it once ended
  (../people/README.md, section 5; ../tasks/README.md, section 3 defines the flag); the
  decision that forgets a task forgotten once read erases its read
  position and its index rows with it.

## 5. What a decision would do

- **Offers are the core's judgement.** Each object's document says which
  acts the party may make on it now, and for each whether it would be
  made, proposed and to whom, or refused and why, with its bounds. The
  core judges them from the authority, policies and pools only it holds,
  and judges again when the act comes (`../../client/domain/contract/documents.md`,
  3).
- **A decision's effect is data,** made from the core's state as the
  document is made (`../../client/domain/contract/documents.md`, 4): what accepting
  a proposal grants and costs, and the pool after; what a release does;
  what a cancel ends, its tasks by phase, its live runs and its pending
  proposals, never its connectors' effects; the reservation a move
  takes. Confirming a decision is the application's;
  the core gives the facts it shows, and takes the decision naming the
  revision its party was shown (`../../client/domain/contract/documents.md`, 2).

## 6. Live run text

- **A run's text as it is written** is the one stream: kept per live run
  being watched, within a bound, named by the turn and the retry the host
  reports it for (../hosts/hub.md, 5), and delivered from the offset each
  watcher has; never stored, and marked provisional. With `views.runs`
  places held, reports for another run are dropped; after a run ends and
  frees a place, a later report can start that run's view without
  replaying what was dropped. The core keeps `text` and `input`: the
  hosts' port routes them as `RunText` and `RunInput`.
  Reasoning is dropped and counted at that boundary. So is a piece whose
  offset is past the 32 bits the views count, where a host counts
  smith's 64 (`jig/docs/design/domain/hosts/hub.md`, 5). The protocol layer carries every kind
  and offset as it is (`../../protocol/channel/owners.md`, 1.4), and the hosts' port
  serves every host the same way, the engine's own slots too (`vocabulary.md`, 2.7). A later retry
  replaces an earlier one's text; text that starts past what the views
  hold of its retry, because facts were dropped between, marks that
  turn's text cut, as text past its bound does. It decides nothing and
  leaves at once (`decisions.md`, 1.2). A committed turn reaches a client through the
  task's activity, read (`executors-transcripts.md`, 1).
  Input retains the call being written in the current-call slot, within
  the same id + tool + input allowance. A later call replaces it; gaps and
  trimming the oldest bytes mark it cut. A begun call replaces it, so the
  call being written and the call being made are never retained together.
  A new turn or retry clears it, and committed or fenced turns cannot
  change it. Deliveries carry the current input suffix whole as `writing`.
- **The call a run is making** is the engine's own, whatever the run's
  host: the current-call slot names a host call of the run's live attempt
  from the moment the engine starts running it until its answer leaves
  for the host, so from its start until its result is in. It starts once
  the fleet has admitted it and its fences have passed (`decoding.md`, 2
  and 3), as it becomes the run's act or read or its connector takes it
  up; a call answered at decode, from its record, or refused before it
  runs is named by none. Its answer leaves through the one path every
  answer takes (`decoding.md`, 3, *Every path disposes*). The slot names
  it with:
  - **its identity,** opaque to every reader, which keys a fold by it
    (`../../client/domain/contract/watches.md`, 1.3): the attempt as its
    owner, its key's completion as its sequence, retry 0, and its key's
    position in decimal ASCII digits as its id, so unique within the
    attempt;
  - **its tool and its input,** as the run wrote them (the call's
    envelope, `decoding.md`, 3): the input's first bytes within the
    slot's id + tool + input allowance, cut past it;
  - **`began`,** the engine's wall as the views take the call: its start.
    The call named again with the same identity keeps it; any other
    identity starts its own. No host supplies it.

  A later call replaces it, so with calls side by side the slot names the
  latest begun. An answer clears the slot only while it names that call,
  so an earlier call's answer leaves a later one named. A turn's commit
  leaves it; input of a later call, a new turn or retry, and the run's
  end clear it, as for the call being written. Each change to the slot
  marks the run's document changed, so its followers are sent it as any
  document is (`../../client/domain/contract/watches.md`, 1.2), after a
  turn's commit too. A tool begun that a host
  hands up (`../hosts/hub.md`, 5) is named in the same slot by the same
  rules. Nothing of it is stored, and the client's wire carries it in
  its form as it is (`RunState.call`): `began` now says when the call
  began to run.
- **A call being written, then made** (temper's request of 2026-12-06,
  so that a chat shows a call from the moment its agent starts it): the
  slot names a call first as the call being written, from the host's
  first `input` piece for it, which a host sends at the call's start
  with no bytes, before the model writes any of its input
  (`../hosts/hub.md`, 5), and then as the call being made, once the
  engine starts running it. The call being written is the model's: its
  provider id, its tool and its input so far, cut as above, and no
  `began`, since nothing runs yet and its turn may still end without
  it; it reaches a follower as the run document's `writing`. The call
  being made is the engine's: its identity, its input whole and
  `began`, its start; it reaches a follower as `call`. One stands in
  the other's place, never both, so a reader has one call under way. A
  host whose provider names a call only with its input names it from
  its first input byte; one that streams no input names only the call
  being made, as before.
- **The commands a run left running** (temper's request of 2026-12-05,
  so that a chat says when its agent waits on work it started): the
  run's background commands its host tells, each from its `background`
  report to its `background ended` (smith's
  `smith/docs/design/protocol/channel.md`, 4, *A background command*),
  kept per live run being watched as its call slot is: its number, as
  the host named it, its description, where its call gave one, and
  `began`, the engine's wall as the views take its start, in the order
  they started, at most 16, a later one past them dropped. Its end
  removes it; the run's end, a new attempt, or the host's loss clears
  them all. A host that tells none leaves the list empty. Each change
  marks the run's document changed, as the call slot's does, and
  nothing of it is stored. The client's wire carries the list in the
  run's state, `RunState.background`, each `record Background {
  description: option text 256 began: u64 }` in that order, added with
  an empty default (`../../client/domain/contract/watches.md`, 1.3).

## 7. A project's summary

What a project's work is doing now, in counts, for a page that says how
much runs, waits and is stuck without listing it: the subject
`summary{project}` (`../../client/domain/contract/watches.md`, 1.1), its
document a summary (`../../client/domain/contract/documents.md`, 1). It is
jig's, since only the core holds the live tasks, their phases, their
waits and the charters that name them. An application's connector sees
tasks only as the lines a part is handed (2), so a summary made there
would need every live line of the project handed to it, the cost the
summary saves, and a page of jig's own could not have it.

- **Made in one pass** over the live tasks (2, *Live tasks are scanned*),
  keeping only the project's agents and jobs. Each counts exactly once,
  by its phase (`../tasks/lifecycle.md`, 1 and 2):
  - *running:* active and preparing, claimed or running, counted under
    its kind name (below); every job "job";
  - *queued:* active and due or backing off;
  - *idle:* active and idle;
  - *waiting:* in phase waiting;
  - *closing:* in phase closing;
  - *paused:* held with a placed hold as its cause;
  - *stuck:* held with any cause of the core's, even if a placed hold
    also applies.

  A procedure or a person's task is not counted, but its agents and
  jobs each are. The phase rule is a pure projection shared with clients
  listing the same census. The core applies it to owner state and a
  client to its task chips; the core does not build task lines to count.
  Each running name has its count, the most first, a tie
  by name in byte order, and its deployment-wide kind mark, looked up by
  the name counted above (`settings.md`, 1); `job` carries 0. Every count
  is whole: no window cuts it, and the bound on the names is derived from
  the live task limit (`../tasks/README.md`, section 6).
- **An agent's kind name,** the name it is counted under and its chip
  carries (`../../client/domain/contract/documents.md`, 1), at the newest
  settings and the set the task records:
  1. *its binding name* B (`project-charters.md`, 4, *Following*): its
     scope's name where it is bound by name, else its charter M's name,
     else "agent";
  2. *its run names:* where it is bound by name, its project's charter's
     `runs` where that names them (`project-charters.md`, 2); else the
     startup map's entry for B (`settings.md`, 1, *Agent run names*);
     else none. So a project's charter named as a deployment's takes
     that name's entry, whatever its `settings`, unless it names its
     own; one of another name keeps its own name; a composed charter's
     task and an unbound one take M's entry;
  3. *the name:* with run names, `first` while the task's kept run
     reasons hold `first` (`../tasks/messages.md`, 6), else `later`;
     without them, B.

  The `first` bit is the one that selects a charter's `first` parts and
  its `later` LLM choice: set at the task's making, kept through a retry
  and a park kept by the run's own question, emptied when an activation
  ends (a park idle, a finish, an end that holds the task). So the name
  moves with that bit, with a move of the task's scope or set by
  following, and, for an unbound task, with a settings change renaming
  M; the bit can leave while the task is held, so the name can move with
  no phase change. Following and a standing task's binding keep using
  B: the kind name changes only what is counted and shown. temper's
  goal's agent is so "designer" through its first activation and
  "coordinator" after (temper's
  `temper/docs/design/protocol/configuration/engine.md`, 9).
- **One snapshot per project:** the core keeps, for each project whose
  summary is watched, the document it last made, and gives it to every
  watch of it, whatever their number. A watch admitted takes it as it is,
  making it only where there is none, and each watch's next delivery
  takes it, so a delivery is that snapshot, not the state when the
  delivery is made, and still waits for the commits it reflects (1,
  *Durable before shown*). It goes with the project's last watch.
- **Paced:** a mark (below) asks for a new snapshot. The first mark after
  a quiet spell makes it at once; a mark within 2 s of the last making
  waits until 2 s after it, and every mark meanwhile folds into that one
  making, and so on while marks keep coming. So the summary is live when
  quiet and made at most once every 2 s per project when busy, whatever
  the number of its watches, and its counts move no faster, so they
  don't flicker. The pace is on the core's monotonic clock, a timer of
  the core's holding the making it waits for
  (`skein/docs/foundation/programming-model.md`, 9); 2 s is the core's
  constant. A pace that grows with load was weighed and left out, as
  policy with no measurement yet. Nothing of it is stored: a restart
  starts with none, as with watches (1).
- **Marked by a move:** a task of the project entering, leaving or moving
  between the counts above, or changing the name counted while running,
  whatever moved its kind name, marks its project's summary; any other
  change of a task, a running agent's turn committed among them, does
  not. A live agent's kind name moving, in any phase, marks its chip
  too, so every watch holding its line is delivered the move; a settings
  change renaming M marks the chips and summaries of the agents whose
  name it moves. The core tells a
  move by the contribution its last making counted for the task, which it
  keeps beside the snapshot, bounded by the project's live tasks and
  kept nowhere. A task of a project with no summary watched costs one
  comparison of its project.
- **On the client's wire** only the layout moves
  (`../../client/domain/contract/watches.md`, 1.1), the chip's kind name
  among it (`../../client/domain/contract/documents.md`, 1): a client at
  the layout before is refused at its hello and reloads
  (`../../protocol/client/versions.md`, 1). Nothing stored changes for
  the summary; a project's charter's run names are stored with its set
  (`project-charters.md`, 8).

## 8. Later

- **A call the agent runs in its own process,** one of smith's own tools,
  a sub-agent, or a save or delivery its hub serves, reaches the engine
  only as a count, so no run's slot names it. Naming it takes smith's
  channel reporting a call begun and ended with its name, tool and input,
  which smith's facts, content-free, do not carry (smith's
  `protocol/channel.md`, 8 and 12).
- **Counting each call as it starts,** and naming calls side by side
  rather than the latest, take a slot per call in the run's document and
  on the client's wire.
