Contract: the answers jig's engine gives a party's keyed requests, their outcomes and their refusals with the facts each carries; applications' clients, and the words they show a person, depend on it.

# Answers

Every keyed request has one answer. Its records are the client wire's `KeyedAnswer`, `Final`, `Outcome` and `Refusal`, with what they hold, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema); this document says what each means. The area's map is [`README.md`](README.md); the requests are [`requests.md`](requests.md).

## The kinds of answer

- **Done,** with its outcome, durable: what was made or decided. A batch made answers the first and the last of its tasks' numbers, consecutive in the batch's order, and the `AsAllowed` task with what it was given, if any. A word answers its message number. A proposal answers its number and the role it was first admitted to; its present recipient is in its document. A compound request answers its project, how many operations it made, and the first of the message numbers they took, one each in order. A decision on a proposal answers who decided, when, how, and whether this request repeated a decision already made, so a second decider learns who was first.
- **Refused,** with its facts (below), durable, and for a compound request the place of the first operation that failed.
- **Busy** or **not ready:** nothing was made and nothing kept. The client sends it again, under its key, after a backoff. Two busy answers say why:
  - **answers full:** the table of retained answers is full, with how many it holds and when its oldest expires, so a client says when it will have room;
  - **table full:** another fixed table is full, naming the table of the closed `FullTable` set and its figure, the room it has. Each table's phrase is `FullTable::phrase` in [`table_full.rs`](../../../../../crates/jig-client-protocol-wire/src/table_full.rs), and a client says it as "PHRASE are full, at most N", never only busy.

  A bare busy stays for pressure no fixed table names.
- **Signed out:** the request's sign-in has ended; the client signs in, then sends it again.
- **Version not served:** the engine does not serve the version the request's owner is encoded in; nothing was read, made or kept. It names the owner and the ranges served.
- **No answer,** which no engine sends: the connection failed or the deadline passed before an answer came. Whether the engine has the request is unknown; its key makes sending it again safe, since a request already taken answers with what was retained.

## Refusals and their facts

A refusal carries facts, never phrases: the client words it. Each variant of `Refusal`:

- **role:** the party's role here does not allow it, naming the role the engine found held, when known.
- **authority:** what was lacking, typed by `Lacking`: an approver, a budget (needed and left), a grant's kind, funding, a tool, a scope, models, a reference, a resource's access or availability, a shape, a required, failed or unguarded effect of a connector's, an account, a writer, a kind of task, a depth, a deadline, tasks left, a placed hold's owner, or a ceiling a policy edit passes (its holder, its dimension, and for a scalar its value beside the edit's). With it, `proposable`: where the request was judged against the party's role and pool and found beyond them, whether a proposal of it could be accepted; none where another check decided.
- **limit:** which one, by `Limit`: an admission limit by its category, a project's live tasks with its bound, a task's inbox with its bound, a party's words with their byte bound, or one of the client's own limits (fields, records, requests, reads, watches, objects).
- **moved:** the decided thing changed since the client saw it: its revision now, and what changed (a hold or its reason, a placed hold, a spec, a person task, a note, or where it waits).
- **ended:** the object has ended, and how.
- **unknown:** nothing by that name the party may see.
- **taken:** another person holds this role-addressed person task, named.
- **not waiting:** the proposal or escalation waits for someone else. **No further:** the final holder cannot pass it on.
- **no escalation holder:** a party's root task would have nobody to hold its escalations.
- **not well formed** (`malformed`): which operation, and why: two tasks of a batch giving `AsAllowed`; a proposed batch giving it, since a proposal names every budget; the conversation flag on a task that is not an agent's; a circle in the dependencies; an `EndedBy` out of shape; a standing task's cadence out of shape; a project's name out of shape, naming the rule; settings that would fail their check, naming the setting and its fault, or that change nothing; a running-work choice anywhere but on accepting a settings proposal; or a compound's operation naming another project than the compound's.
- **llm:** a task's LLM choice names a model, by its configured name, that cannot be chosen, and why (unconfigured, its effort, its charter, authority, a procedure, repeated, its speed).
- **provider:** an LLM provider's rule refuses it, as a plan's uses naming another person.
- **account:** an account preference cannot fund the prospective task: the account's number and why (unknown, another provider, its uses, or limited).
- **circle:** the batch or the dependencies an amendment adds would close a circle of waits: the circle's tasks in order, each waiting for the next, cut at its bound.
- **dependency:** a dependency named has failed or was cancelled, naming it and how it ended.
- **kept:** a person task's answer while it is kept, naming its pending dependencies.
- **concluded:** a delegate beneath a gathering its requester has concluded, naming when.
- **question answered:** the question was answered already, naming who answered it.
- **not requester:** only the requester may send words to this conversation ended by its result.
- **recipe:** a work's recipe refused this creation, with its words.
- **name taken:** another project holds the name a new project or a rename gives, or a program source's name is taken; it names neither.
- **program name reserved:** the program source's name stays reserved after its account was forgotten.
- **not offered:** the deployment does not offer the act.
- **no terminal**, **login under way**, **not lending:** a program login lent to a party's terminal: the party offers no terminal, a login of theirs is already under way, or no such login of theirs is under way.
- **sign-in redirect:** an account sign-in's finish refused: not waiting, address, state, or too many.
- **account move:** an account's move refused: not signed in, not ours, held, cancelled, or moving.
- **key conflict:** the key names another ask, a client's bug where the client drew the key.
- **stale:** a change or a proposal of settings names a revision other than the newest, which it names. **Forgotten:** the revision has left the history, naming the oldest held.
- **full:** the settings' revisions held would pass their limit, naming the oldest revision held and its live tasks, cut at their bound, with how many more.
- **judged:** an application's connector refused an item of its kind of settings, naming the item and the setting, with its reason in its own words.
- **not a person:** the application's root refused a new or changed role for this party, named.
- **live tasks:** an owner's removal of a project with live work: its live roots, lowest first, at most 32, and how many more. jig's words for it are "This project has live tasks; end them first:", followed by the numbers.
- **unlinked:** the named worker has no admitted channel.

## Facts the client reads empty today

The wire carries these facts, but the engine's translation fills them with none, so a client always reads them empty: a kind of task's executor, a depth's and a task count's needed figure, a deadline's asked and latest times, a failed or cancelled ending's reason, and a decided ending's party and how.
