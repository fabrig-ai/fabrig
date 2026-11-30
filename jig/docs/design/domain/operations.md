# The operations

2026-11-30. What any actor asks of jig's work: one act of operations, by a party, a run, a procedure or the deployment, checked against one table of who may make which, read through one `Read`, and refused in one shape. It carries `temper/docs/design/draft/jig-domain-api.md`, 7.1 to 7.4. What each operation does and needs stays where it is designed: a party's in `people/acts.md`, 1 and 2, the deployment's in `people/acts.md`, 3, a run's tools in `engine/executors-tools.md`, 1, a procedure's step, the envelope around its operations, in `connectors-procedures.md`, 1.3, and authority's checks in `authority-checks.md`.

## 1. An act

- **An act is an actor, a scope and its operations,** admitted whole in one decision or refused at the operation it stopped at (section 5). It is a value of `jig-domain-contract`'s `ops`, so a connector names jig's operations as a party's client does.
- **Its actor** says who acts, how its act is keyed and where its answer goes:
  - **a party,** by its sign-in, keyed by its client's key, answered to its reply;
  - **a run,** by its call, keyed by the call's name (its task, attempt, completion and position: `engine/decoding.md`, 3), answered to the reply the fleet gave the call;
  - **a procedure,** by its task and the step its connector was asked for (`connectors-procedures.md`, 1.2), keyed by that step, its task's due step, and answered to its connector with what the step made or its refusal (`connectors-procedures.md`, 1.3);
  - **the deployment,** by a connector's number, keyed by that connector's key (`people/acts.md`, 3), answered to the application's reply where the application made the act, and under its key where a connector said it (`connectors.md`, 2).
- **Its scope** says where it acts: a project, the deployment, or the party's own (the scopes an application's request names today, `../client/domain/contract/requests.md`, 3). Every operation of an act acts in its scope, and no operation names a project of its own. A party's scope is the one its client names, a party's role being its role there; a run's and a procedure's is its task's project, which the engine names; the deployment's is the project its operation acts on, or the deployment.
- **Shapes, today's alone** (draft 7.1): a party's act is one operation, or task operations (cancel, move, amend, release, message, stop) in one project within operations per request, each admitted against what the earlier ones staged and committed in one decision, all or none (`people/acts.md`, 1), the act marked a compound, as a compound of one is too: a compound and the same operation alone are two requests under a key, answered and refused each as today; a run's is one operation; a procedure's is its step's operations, at most one create and one proposal among them beside amendments, cancels and messages within the step's bounds, committed with its envelope in one decision, all or none (`connectors-procedures.md`, 1.3); the deployment's is one operation. Any other combination is refused as a request past its operations is today, *limit*, since making it atomic is a later design's.
- **Keys keep their meaning** (`../client/domain/contract/requests.md`, 1): a party's act under a key it used before is the same act or a conflict, judged against its retained record, which keeps what makes two equal, its scope, its operations, whether it is a compound and the model names they refer to; `Seen` keeps its own rule. A run's act asked again is answered from its call's record before anything runs (`engine/decoding.md`, 3); a procedure's step for a step other than its task's due one commits nothing, as `connectors-procedures.md`, 1.3 says; the deployment's under a key used before as `people/acts.md`, 3 says.
- **What it carries.** A value an operation names by its digest travels beside the act, held by the engine while it decides and never retained with it: a key kept in the secrets' store, a settings change or a proposed set, a model's act, an application request's value its connector keeps (draft 5.3). A run's proposed settings travel the same way, so that one operation proposes settings whoever proposes them.
- **Where each comes from:**
  - a party's from the clients' component, which decodes a client's request into its act and what it carries;
  - a run's from its call: decoded at the edge into its operation, which the engine makes the run's act once the fleet admits the call (`engine/decoding.md`, 2 and 3); or, for a call its application translates with its own state, made by the application's root for the run;
  - a procedure's from its step, said up by its connector (`connectors.md`, 2): the engine makes the procedure's act from the step's operations, the rest of the envelope staying the step's (`connectors-procedures.md`, 1.3). It enters no other way: an act naming a procedure as its actor that reaches the engine as an act of its own, from a connector or the deployment's port, is refused *not offered* (3);
  - the deployment's from a connector, said up (`connectors.md`, 2), or from the application itself (`people/acts.md`, 3).

  But for a connector's, a procedure's step and a decoded call's, an act enters the engine as one input: the act, with what it carries.

## 2. Operations

- **One operation, whoever makes it.** By group (draft 7.1):
  - work: create a batch; delegate a batch beneath a task, a gathering among them; conclude; message, a question's answer among them; talk, and leave a talk; introduce; amend; cancel, with a grace; release a hold at its revision; measure afresh; stop; move to oneself; move to the newest settings; lift a placed hold; mark words read; seen;
  - proposals and decisions: propose an action, an amendment, a batch, a goal or settings; withdraw; decide a proposal or an escalation;
  - person tasks: take, hand back, answer;
  - topics: subscribe, unsubscribe;
  - notes: write, edit lines, correct, delete;
  - a project's own: make, rename, remove, its visibility, roles, pools and policy, adopt a resource, make a service, reissue a service's credential;
  - workers: pause one to drain or to stop;
  - settings: change, restore a revision;
  - LLM accounts: sign in, sign out, change; the deployment's key added and an account removed;
  - the deployment's close of a person's conversation;
  - an application's own request, named by its connector.
- **Each names the revision it was decided on,** as today (`model.md`, 11).
- **Its form is its source's.** Where today's two sources send one operation in two vocabularies, the operation holds the form its source sends: a party's client sends a batch, an amendment, a proposal and a note's place in the people child's values (members naming their inputs, grants and models by name; an amendment beside the hold it releases); a run's tool sends them in the tasks' and the notes' values (`connectors-procedures.md`'s delegates, a task's amendment). Each source keeps sending its own, and each is admitted as it is today. Merging the forms is section 8's.
- **What a run's create makes** are its delegates, beneath its own task, as a run's delegate tool does today; a party's create makes roots in its project, and a party's delegate makes delegates beneath the task it names (`people/acts.md`, 1).
- **Where the values live:** the operations and every value they hold are `jig-domain-contract`'s `ops` (draft 6.1), moved down from the people, notes and tasks children and re-exported along their old paths. A settings value is no operation's: it travels beside the act (section 1).

## 3. Who may make which

- **Authority's table** says which actor may make which operation, and in which form: one function of the actor's kind and the operation, the same for every act. The engine checks each of an act's operations against it before any other check, before a party's key is looked up; an operation it doesn't offer refuses the act there as *not offered*, deciding nothing and keeping nothing.
- **Its rows, today's rules:**
  - a party: every operation a party's request makes today (`people/acts.md`, 1 and 2), in the people's forms;
  - a run: create, message, introduce, amend, cancel, release, measure, mark words read, subscribe, unsubscribe, propose (an action, a batch, a goal, settings), withdraw, decide a proposal or an escalation, write a note, edit its lines and delete it, in the tasks' and the notes' forms (`engine/executors-tools.md`, 1);
  - a procedure: create, beneath its own task; amend, keeping no parameters of its own accord (`keep_parameters` false); cancel; message; and propose a task's action (a batch, an amendment or a widening of its task's authority), never as its holder: in the tasks' forms, the operations its step made before it had one list (`connectors-procedures.md`, 1.3);
  - the deployment: make a project, close a person's conversation, add the deployment's key, remove an account, adopt a resource, remove a project (`people/acts.md`, 3).

  So only parties change settings, make a project's and accounts' operations, and take, hand back or answer a person task; a run may propose settings and change none; and procedures decide nothing (draft 7.1; `people/acts.md`, 1). A procedure's step whose operation the table doesn't offer is refused whole, *not offered*, before any other check of the step (`connectors-procedures.md`, 1.3).
- **The table says who; the checks say whether.** What an operation needs past its actor (a role and pool, a tool's family and the task's authority, a connector's grant, a tree, a reach, funding) is checked as today, by its actor's rule (`authority-checks.md`, 1.1, 1.4 and 1.5; `people/acts.md`, 3).
- **Requester and funder stay apart.** No operation names either: who requests what a batch makes, and who funds it, is the batch's check, by its actor and its operation (`authority-checks.md`, 1.1). A party's create is requested and funded by the party; a batch beneath a task is requested by that task and funded by it, a party's delegate included; a run's by its task.
- **What a later design changes is a rule, not a shape** (`temper/docs/design/draft/one-door.md`, 5 and 6): a gathering whose requester is a task, which a batch's check refuses today (`tasks/gatherings.md`); a party's delegate beneath a task, funded by the party; a person's conversation closed with its live delegates' requester moved to its person, not cancelled, which is the close's rule today (`people/acts.md`, 3). Each changes a row of the table, a batch's check or an operation's rule, and no operation's type.

## 4. Reads

- **One `Read`** for a party and for a run (draft 7.2): a task's text, settings, a proposal, a person's documents, notes recalled, a project's waits and an application's read. Its cases are a party's reads (`../client/domain/contract/reads.md`, 1) with the two a run reads that a party doesn't: a related task's text within the room its application names, and notes recalled by name or by description.
- **Its reader** is a party, by its sign-in; or a run, reading as itself, by its tool's family and its task's relations, or as its task's requester, by that person's role in its project (`engine/executors-tools.md`, 1). Which a run's read is follows the read, as today: a related task's text, settings, a settings proposal and notes recalled as itself; a project's reads a person may make there as its requester.
- **One answer**, the party's with what a run's reads answer beside it: a task's text with its lifecycle, revision, dependencies, questions, hold and verdict, and a page of notes recalled. A party's answer leaves once the commits before it are durable, as today. A run's leaves at once and keeps no record, so a read asked again reads afresh, but for notes recalled, which keeps its call record and is answered as a recorded call (`engine/decoding.md`, 7).
- **A read decides nothing:** it is no act, unkeyed and never retained, and its refusal is a read's (unknown, busy, gone, too large, too linked, malformed, signed out).

## 5. Outcomes and refusals

- **Each operation has its outcome,** as today: a party's and the deployment's are retained with its key; a run's is kept in its call's record (`engine/decoding.md`, 7).
- **A refusal has one shape,** whatever its actor (draft 7.3): the operation it stopped at, by its place in a compound and none in any other act, and why. Its why is one of today's refusals, whole: the facts a party's client and a connector read (role, authority lacking and whether a proposal of it could be accepted, a limit, moved with what it is now, ended, unknown, not offered and the rest: `../client/domain/contract/answers.md`, 1); a task's problem; authority's verdict with its findings; a note's refusal; a task's revision moved; a placed hold's owner; an uncertain effect's choice required; unavailable. Which why a refusal holds is its actor's rule, as today: a party's and the deployment's the facts its client reads, a run's what its renderer reads, a procedure's what its connector reads (a task's problem, a revision moved with what the task is now, authority's verdict with its findings, and *not offered*).
- **A procedure's step is refused in this shape,** at no place, since a step is no compound: its connector is told the step refused and why (`connectors-procedures.md`, 1.3), whether an operation or the envelope (its words, a notice, its end, its marks) failed the check.
- **What leaves keeps its words and its wire:** a party's refusal is encoded on the client's wire as today, its place the compound's position (`../client/domain/contract/requests.md`, 4), and a run's is rendered with today's words.
- **Stored records keep their layouts by choice:** a party's retained answers and the deployment's acted records hold the operations and outcome in people-v17's `StoredAnswer` and `StoredActed` (`jig/crates/jig-protocol-store/schema/people-v17.schema`), so an older build reads what a newer one wrote (draft 15). The stored types stay in the store's crates, generated in `jig-protocol-store-people`, so deleting the old domain vocabulary need not change them. The records' codec (`jig/crates/jig-protocol-store-records/src/codec/people.rs`) translates to and from the act's form. It uses `jig/crates/jig-protocol-store-records/src/codec/people/asks.rs` for a party's `jig_domain_people::PartyIntent` and `jig/crates/jig-protocol-store-records/src/codec/people/acts.rs` for the deployment's `jig_domain_people::DeploymentIntent`; both intents use `jig_domain_contract::ops::Op`. A run's call record keeps its parts, its refusal read in the one shape as its answer is rendered.
- **Not an act's refusal:** a watch refused, an effect's description dropped and a connector's holdings refused keep their own (section 7). Where one stops an act, the act's refusal holds its facts: a holding refused as a limit, an effect as authority's verdict or a task's problem.

## 6. Where it crosses

- **The contract** holds the act, its actors and scope, the operations and their values, the outcome and the refusal (`connectors.md`, 2), and a procedure's step around its operations (`procedures`). A connector says an act up and is answered under its key, and a procedure's step up and is answered by its step.
- **The core's vocabulary** holds the input an act enters by, with what it carries, and `Read`, its reader and its answer, beside the documents they answer.
- **The protocol layer** decodes a client's request into a party's act, and a run's call into its operation or its read (`engine/decoding.md`, 3); the core decides, and no root routes an operation by its kind.

## 7. Why

- **One act, many actors:** "a party does what an agent does" (`model.md`, 9) as a type. The operations are one and the actor differs, so authority checks one shape and an application's author reads one set of operations.
- **The scope on the act, not on each operation.** A party's role is per project and the people child never sees a task, so a party's act must say its project; a run's call names none, its task's project being the engine's to name. One scope per act keeps the operations the same for both, says once what a compound says once today, and takes the place of the asks' families. Turned down: a project on each operation, which a run's decoder can't fill, and a project on the party's actor, which the deployment's operations on a project would repeat.
- **Today's numbers,** where the draft gives typed ones (7.1): skein-lib's `Id` is a slab's handle, a slot and its generation (`skein/crates/skein-lib/src/id.rs`), which can't hold a task's number the store keeps. A call's name already holds its task and attempt, so a run's actor names its call alone.
- **Two forms, not a merge.** The people child keeps its own copies of the tasks' values (a member, an amendment, an authority named by model names), which its client's wire and its retained records hold. Merging them is a change to a wire's and a store's meaning, not to the operations', so each source keeps its form and the operation is one.
- **A settings set beside the act:** a party's is carried so today, and the values it holds are the settings' own, used across the core's vocabulary; carrying a run's the same way keeps one operation for proposing settings and leaves them out of the contract.
- **`Read` in the core's vocabulary,** where the draft lists it in the contract (6.1): no connector makes or answers a `Read`, since an application's read reaches its connector as `parts`' read of its subject (`connectors.md`, 2), and its answer holds the core's documents.
- **The table before every other check:** an actor that may not make an operation learns so without its key being kept, as a request that doesn't validate is refused before its key today (`people/acts.md`, 1).
- **A refusal's whys are today's:** each actor's client or renderer shows what it shows now, and a refusal's facts are not narrowed for one actor to fit another's (the party's projection drops a task's problem's blockers and an authority's findings). One shape lets an application's author read every refusal the same way.
- **A watch, an effect's drop and a holding refused stay theirs:** a watch is no operation (section 2), and the other two are what a connector is told or says, which an act's refusal reads where they stop one.
- **A procedure an actor of its own** (draft 7.1), not a run: its row differs (it proposes a task's action alone, never settings, and decides nothing), and it is keyed by its task's step, not by a call. One more row keeps authority's one table.
- **Only the operations become operations** (draft 7.4): the words, the marks, the notices and the end are the step's and no other actor's, so they stay its envelope's. A notice spends the room its task's question kept and goes to that answer's sender alone; as an operation, every other actor's row would have to refuse it.
- **A step's forms are its own of today:** an amendment keeping no parameters and a proposal never made as holder are what a step made before its operations were one list, so no procedure gains a behaviour by the move.

## 8. Later

- **The parties' records in the new shape:** reshaping a party's retained requests and the deployment's acted records into stored acts (draft 15) waits for the user's word, by the requester's choice (2026-11-30). When asked for, it is a store's written job (`jig/docs/design/protocol/store/layouts.md`, 6), each record changing as `AGENTS.md`, 2 says a registered schema changes.
- **One form per operation:** the people child's copies of a batch's member, an amendment and a note's place merged into the tasks' and the notes' values.
- **One set of whys,** the party's facts and a run's merged, once both clients read the same.
- **The scope's name:** an application's request names its scope by the name an act's scope keeps, `ApplicationScope`, until a sweep renames it for every act.
- **The application's own reads** of notes and its own starts, a person's task in no project and a recurring procedure, as the deployment's reads and acts, with the application's port (draft 5.5 and 7.1).
- **The parties' port:** a party's act and read arriving by it (draft 5.3), and the watch's refusal with it.
