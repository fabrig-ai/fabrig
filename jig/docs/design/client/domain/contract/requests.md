Contract: the keyed requests a party's client sends jig's engine, jig's own and an application's, compound requests, proposing and templates; applications' clients, their sign-ins and the helpers that build requests depend on it.

# Requests

Everything a party does that changes something is a keyed request. Its records are the client wire's `Keyed`, `Ask`, `Operation` and the records they name, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema); an application's own are `FamilyRequest`s in its own wire. This document says what they mean and the rules they keep; their answers are [`answers.md`](answers.md), and the area's map is [`README.md`](README.md).

## The keyed request

- **The key** is sixteen bytes, scoped to the party: the same key from two of their sign-ins is one request. The client draws it, or the application gives it as a name.
- **Answered once durable:** the answer waits for the commit of the decision it reports.
- **Answers kept for a retention:** an ordinary deciding request's original answer, success and refusal alike, is kept under its key, and a request sent again within the retention gets it again. `me` states the retention, so a client never sends a request again past it. Busy and not ready are never kept: the client sends the request again under its key.
- **Capacity is the engine's, never per party:** retained answers plus the places pending requests reserve. No unexpired answer is evicted to admit another key.
- **`Seen` keeps no answer:** its key is free once it completes; sent again, it is checked against the subject and authority as they are then, and a different ask under that key is a new request.
- **One key, one ask:** a key sent again with a different ask, while pending or retained, is refused as a key conflict.
- **A name** is a key the application gives for a request that comes from outside it (sixteen bytes of a digest of an agent's key, say). The engine treats it as any key. The application builds a named request from its own inputs and `me` alone, never from a clock, so the name sent again makes the same ask: a deadline goes as a span.
- **A request carrying a value,** such as an LLM account's key, a sign-in's pasted address or a moved account's file, goes once under a name and is never kept by the client; its caller asks again under that name. The engine keeps the value in its secrets' store before its domain sees the request. A name is its caller's, never made from the value. It is never in a compound request.
- **A request whose answer carries a value,** an LLM account moved out, goes the same way. The value is in the first answer alone; the answer kept for the key holds none, so the client answers a second one *lost*.

## jig's requests

The operations of `Ask`, each named on the wire. A party and an agent ask the same operations and pass the same checks, from different sources: the party's role and pool, or the task's authority and what it has left.

- **`Create`:** a project and a batch of tasks, each with its executor (a charter, a procedure with its parameters, a person, or a role of the project), spec, result contract, authority, budget (named, or `AsAllowed`), deadline (a wall or a span), wake policy, dependencies and inputs, grants, tracked and priority, label and flags, and its LLM choice; and the dependencies among them. The batch is checked whole and made at once, its tasks numbered consecutively in its order.
- **`Delegate`:** a batch made beneath a task the party may reach, the task its requester and funder; answered as a `Create`.
- **`Conclude`:** a gathering takes no further delegate and ends done once its delegates have; answered done for one already concluded too.
- **`Propose`:** a batch, an amendment (a widening of authority among them) or a change of settings, with a reason; a proposal to whoever may accept it. **`Withdraw`:** the party's own pending proposal.
- **`Message`:** words into a task's inbox. **`Talk`** and **`Leave`:** words to a standing task, opening or carrying on its talk, and ending it.
- **`Amend`:** a task's spec and parameters, instructions, authority, wake policy, dependencies as a whole list (those named anew added, those left out removed), a person task's address, tracked and priority, its name, and its LLM choice, which its next run takes whole: an amendment without `later` leaves the task none. It names the spec's revision, or the person task's; a change of priority or name alone names none, and the first commit decides.
- **`Cancel`:** a task and its tree closing, with a reason and a grace or none; with a grace, the task first hears it is asked to finish, and is cancelled when the grace ends unless it ended first.
- **`Release`:** a held task, by its hold's revision; for an uncertain effect, whether to make it again. **`Measure`:** a held procedure's task due again, measured afresh. **`Stop`:** a task's run cancelled and the task held by a placed hold of the party's over its subtree, with a reason never empty. **`Lift`:** a placed hold ended by its number and revision; with `with_tasks`, each task it held that nothing else holds released.
- **`Move`:** a task the party may amend becomes theirs, its reservation moved to their pool.
- **`Decide`:** a proposal, by its proposer and number: accept (for settings, saying whether running work moves), reject with a reason, or pass up; or an escalation by its task and its hold's revision: release, leave held with a reason, or pass up. An automatically replaced settings proposal keeps no decision: deciding it answers unknown.
- **`Answer`:** a question by its task and message, with words; or a person task by its revision, with what its contract asks: a choice, words, or the state an approval approves, or that it cannot be done. An approval is admitted only if the state it names equals the contract's byte for byte; the engine never reads the state.
- **`Take`**, **`HandBack`:** a person task addressed to a role the party holds.
- **`Seen`:** a read position over the party's results, one conversation's turns, or the words held for them at one task, advanced to the greater of the old and the new.
- **The deployment's,** each refused to a party without the role: `ChangeSettings` (the revision seen, at most one item per setting, and whether running work stays or moves), `ChangeModel` (one change of a model's listing, never stale), `MoveToNewest`, `Restore` (a proposal of the settings a kept revision left), `ReissueService` (a service's sign-ins ended and a new credential handed to the application once), `SetBudgets`, `MakeProject`, and `PauseWorker` (resume, pause or drain a worker).
- **A project's own:** notes (`EditNote`, `DeleteNote`, by the revision recalled), `Rename`, `ChangePolicy` (its templates' overrides and ceiling among it), `SetRoles`, `SetPool`, `MakeService` (its credential answered once), `SetVisibility`, and `RemoveProject` by an owner, with a grace or none: refused *live tasks* while the project has a live root, and otherwise closed and then deleted whole, after which its requests and watches are refused unknown.
- **The party's LLM accounts:** signing in with a provider (answered with the address to open), finishing that sign-in with its redirect address, signing out, `AccountChange`'s key, program, order, uses, removal and move acts, and `ReadLists`, a provider's lists read again. The party's own accounts, or the deployment's for an owner. What each answers, and how its end shows on the `accounts` watch, is in [`documents.md`](documents.md) and [`watches.md`](watches.md).

Rules every party's request keeps:

- **A task's fields cross as data:** tracked and priority, which the engine acts on; a label, a 32-bit number to which jig gives no meaning; and flags: *conversation* (its turns are entries for its requester, with a read position), *listed* (found by project and label once ended) and its retention class.
- **`AsAllowed`** is a budget of as much as the creator's role and pool allow at admission, capped by the role's spend. At most one task of a batch gives it; it is resolved after the batch's named amounts, refused as lacking budget where it would give nothing, and the answer says what it gave.
- **A deadline given as a span** becomes a wall at the decision that makes the task, so a request carries no clock of its sender's.
- **Reach:** a party's batch may depend on, or take as input, a task of their tree, or any of the project for a maintainer; one that depends on a task failed or cancelled is refused *dependency*. An amendment adding a dependency reaches as far as a `Create` would.
- **A party's root has someone to escalate to,** or its `Create` is refused *no escalation holder*.
- **An authority's model selector** is all models, or a list of names; an empty list denies every model.

## An application's requests

A request about an application's own object is the application's, a `FamilyRequest` naming its owner, version and scope (a project, the deployment, or the party's own):

- **keyed alike,** in the same key space, joined and kept by key as jig's are, a key sent again with another request told apart by a digest of its encoding;
- **admitted with jig's refusals:** one refused at admission (the party's role in its scope, a key conflict, a limit, a sign-in ended) is answered as jig's are and never reaches its connector;
- **routed by the engine's root** to the connector its owner names, which decides it in the same decision. What it asks of the core on the party's behalf is judged as the party's own request; what it changes of its own is the connector's to allow;
- **answered once durable** with the connector's own outcome, which the connector keeps for the retention and gives again for the key.

## A compound request

- **`Compound`:** a project and a list of operations (`Message`, `Amend`, `Cancel`, `Release`, `Stop`, `Move`), admitted in order, each as it would be alone after those before it, one pool counted across them, and committed in one decision, all or none. One key, one answer.
- **Done** answers the first of the message numbers its operations took, one each in order: the operation at place *i* took the first plus *i*. **Refused** names the place of the first that failed.
- **Every operation names the compound's project;** one naming another is refused malformed at its place before anything else is decided.
- **Each operation names its revision as it would alone.** Past the operations per request it is refused as a limit.
- **A client never chains requests** for what a person sees as one act, so it never has to undo the first when the second is refused.

## Proposing is explicit

- **A request beyond authority is refused,** never proposed on the party's behalf: lacking authority, saying what and whether a proposal of it could be accepted. To whom it would go, the offer in the object's document says.
- **`Propose` asks:** the proposal waits for the roles the project's policy names for its kind; where none may accept it, it is refused at admission, never left waiting for nobody.
- **A party's proposal is theirs:** its proposer is the party, so its decision reaches them.

## Templates

- **A template is data,** numbered and never renumbered, in the application's configuration: the defaults that turn "a chat with these words" into a whole `Create`. A project's policy may override its defaults, and `me` serves each project's templates merged.
- **The engine never expands or checks one.** The client fills it into an ordinary `Create` or `Propose`, a deadline as a span, and the engine checks that request as one written by hand: a template grants nothing.
