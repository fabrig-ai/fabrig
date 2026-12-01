# A task's record

What the tasks child keeps of each task: its common fields and one part for its executor. Each executor's part holds that executor's own state, so a field that cannot apply to a task's executor has nowhere to be set. This is `temper/docs/design/draft/jig-domain-api.md`, 10's "A task's record is its common fields and one executor part", and pays `jig/docs/development/debt/D014-task-record-union.md`. What a task is, field by field, is `README.md`, 3. This document says how the record is shaped and stored.

## 1. Common fields and one part

- **One part, its executor's.** A task's record is its common fields and exactly one executor part: an agent's, a procedure's, a person's or a job's (section 2). The part is the task's executor. It holds the executor's identity: an agent's charter, a procedure's connector and code, a person's party or role, a job's kind. The task's executor is read from the part, and the record keeps no second copy that could disagree with it.
- **Made with its task.** A task's part is made in the same decision as the task, from the executor its batch admitted (`README.md`, 4), with each field at the value a task of that executor starts with. A task's part never becomes another executor's: an amendment, a move or a restore keeps its kind. Re-addressing a person task keeps its kind: its part names the new party or role, and the claim and wait it held change as they do today (`lifecycle.md`, 5).
- **Common** is whatever applies to tasks of more than one executor, apart from the hosted run (section 2). That covers its number, project, tree and work; its requester and funder; its spec, contract and authority, and the numbers kept against them; its dependencies, references and delegates; its holds; its inbox, questions, messages and subscriptions; its proposals and escalation; its phase, attempt, times, revisions, label, flags, mark and wake; and its closer and recipes. A procedure counts its steps by the attempt number, so the attempt number is common.
- **Its requester is common,** and a decision may change it: today a move does, when a person adopts the task (`changes.md`, 6). No executor's part fixes it, so a later decision that moves a task's requester changes only that common field.
- **Read where it applies.** Code that reads a part's field for a task first takes that executor's part. A task of another executor has no such field: code that decides something for every task decides it from the common fields, or treats the missing part as the value such a task has always held (none, empty or zero), so no behaviour changes.

## 2. The parts

Each line is one part: what it keeps beside the common fields.

- **An agent's:** its charter; its hosted run; its conversation's talk and its standing session; its turns: the turn count, the reply hints and last reply, whether it has ever committed a turn, the words its run left unrecorded and the newest that woke it, and the messages its run refused; its `news` wait and its parked result; a result's follow-ups and result proposal; its connectors' assignments; its project's charter set and the charter binding it follows; its instructions, its LLM choice and whether that choice changed under a live run; the account it kept; and its current attempt's spend and reserve.
- **A procedure's:** its connector and code; a gathering's conclusion (`gatherings.md`); a recurring procedure's template and its last period (`README.md`, 5); the dependencies it started from (`../connectors-procedures.md`, 1.1); and its wait for live task room (`../connectors-procedures.md`, 1.2).
- **A person's:** its party or role; who has taken it, its first accepted answer, and its wait, which starts once its dependencies and resources clear (`../people/README.md`, section 7).
- **A job's:** its kind and its hosted run (`lifecycle.md`, 3.1).
- **A hosted run,** which an agent's part and a job's part each hold: what a task's runs on a host keep across their attempts. That is its activation's reasons and the kinds its attempt is offered (`messages.md`, 6); whether its activation stays open (`standing.md`, 5.1); its tries, refusals, last invalid result and retry notice (`lifecycle-holds.md`, 1); the last activation answer accepted; when its run started; whether a narrowing stopped it; its saved resources (`../hosts/README.md`, section 6); its open attempt (`lifecycle.md`, 12.1); and its suspension, with the time spent suspended and whether a worker's restart ended it (`../engine/executors.md`, 6.2). It is one record because an agent's runs and a job's runs mean the same thing here.

## 3. Stored

- **The layout stays as it is.** The tasks family keeps a task's record in its registered layout, with a field for every executor (`../../protocol/store/records.md`, 1; `../../protocol/store/layouts.md`, 1). No layout moves, so no plan converts anything and no written job runs, and builds before and after this shape read each other's rows (`AGENTS.md`, 2).
- **The translation builds the part.** The record's translation is written by hand (`../../protocol/store/records.md`, 1). On a read it takes the stored executor and makes that executor's part from the fields the part keeps, ignoring the fields of other executors' parts. On a write it puts the part's fields where they are stored, and each field the part lacks at the value a task of that executor holds there: that is the value such a task is made with where today's code gives it a constant one (such as the reasons and offered kinds every task starts with), and the field's zero value otherwise. The live record's hot and cold parts (`../../protocol/store/parts.md`, 2) are put as they are, and each is put only when its own fields change.

## 4. Why

- **The executor is in its part,** not in a field beside it: two tags could disagree, and the type would then allow the very state this shape rules out.
- **One shared record for the hosted run,** not a copy in each part: the agent's runs and the job's runs keep the same state under the same rules. Fields that two other executors share stay common, since a record for each such pair would add a concept for every pair.
- **Turned down: reshaping the stored layout.** Moving fields into an enumeration's variants is a change no plan derives (`skein/docs/design/data/codec/layouts.md`, 2). It would need a written job (`../../protocol/store/layouts.md`, 6) with no way back to a build before it. That would break the draft's promise that an older build reads what a newer one wrote (`temper/docs/design/draft/jig-domain-api.md`, 15). The stored layout is the store's concern, and its translation already departs from the domain's shape.

## 5. Open questions

- **The stored layout.** Should the tasks family's layout take the part's shape too? Asked of the requester on 2026-12-01. Until it is answered, the layout stays (section 3).
