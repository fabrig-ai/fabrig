Contract: the documents jig's engine gives a party's client, their revisions, the acts they offer with their bounds, and what a decision will do; applications' clients, their pages and helpers that draft requests from them depend on it.

# Documents

A document is a typed value about one subject, made from the engine's committed state as the party may see it. Its owner is jig or the application: jig's documents carry jig's values, and name an application's values as parts. Their records are the client wire's, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema): `ReadValue` lists every document a read answers, and `Subject` every one a watch delivers. This document says what they mean; how they are read and watched is [`reads.md`](reads.md) and [`watches.md`](watches.md), and the area's map is [`README.md`](README.md).

## jig's documents

- **`me`** (`Me`): the signed-in party's own document, always about whoever the credential belongs to, so a client never decides it from what it kept. It holds the party; when the sign-in reading it expires; their projects, each with its name, its public identifier while public, their role and pool there, its merged templates with each template's resolved default model beside it, what they may create there (below) and the offer of models they can pick; what waits for them, counted exactly, and their updates unread, counted up to a limit; their read position over results; their role in the deployment; whether the deployment's budgets are on; the charters the settings name, by number and name; the LLM providers configured, with what each offers; and the bounds a request is checked against: the bytes of a key, of a pasted sign-in address and of a party's words, and the retention of the engine's answers. It carries no version: the stream's hello does.
- **The offer of models,** in `me` per project: the models of the catalogue, in its order, that the party's authority there allows and an account usable now and serving them can run. A provider with no such account gives no model, whatever configuration declares. Each model carries what a picker shows and a client words: its provider, efforts and default effort, prices, speeds, source, whether its prices are estimated, until when it is new, the accounts that can run it, the first first, and whether a picker shows it. `left_out` counts the models the catalogue holds past what fits. A template's resolved default is what a run's check would take now for a task given no choice; it grants and reserves nothing.
- **A task** (`Task`): its chip, project, requester and lineage; its spec, instructions, wake policy, result contract, dependencies, inputs and resources; its budget, its authority and the tasks its delegation has left; tracked and priority, label, flags, when it was made and its last activity; what it waits on, its first wait, its nearest bound and its own waits with their count, and the waits of the questions it has received; its hold; its pending proposals; its result; its delegates; its talk or session, for a standing task; the LLM choice its next run takes, member by member, each marked where its charter gave it; its output frontier; and the acts the party may make on it.
- **A task line,** one record for every list of tasks: the task's chip, its project and requester, tracked and priority, label and flags, when it last changed, its last activity and its end, its deadline, what it waits on with its first wait and nearest bound, its budget spent and left, its live subtree counted by phase class with how many are held below, its direct delegates counted (done and all, cancelled ones left out) whichever page shows them, its work and recipe, and, for a task with a conversation, its requester's read position and unread count.
- **A chip:** a task's number, its title (its name where its requester gave one, else its spec's first line), its executor's kind and its phase, ended too. A closing phase says what the task waits for. An agent's chip names its charter, the project's charter binding that scoped it, and its kind name while it is live.
- **A tree:** a task's live subtree as chips, with the proposals waiting on each, folded beyond the watch's window into counts by phase: each unshown descendant folds under its nearest shown ancestor, and the folds never outnumber the window's rows.
- **A project's summary:** the counts of its live agents and jobs, whole and never windowed: the running kinds, each with its count, then the queued, idle, waiting, closing, paused and stuck counts. It names no task.
- **An inbox:** the party's entries in their groups, needs then updates, within a window, with the party's read positions. A need's time is when it arrived at the holder it waits at, with its bound, the instant it passes up or is overdue, so a client shows its age and that it is overdue from one record and the clock. An entry names the projects it shows in; a proposal of the deployment's settings shows in each project the party owns. Words held for the party are a need, marked read by a `Seen` over that task's words.
- **A proposal, an escalation, a question, a person task, words, a result:** each object whole, with the acts the party may make on it and what each would do. A question's words come within the document's text bound, cut and saying so, and whole in the asking task's activity. A pending proposal of settings carries its review: the revision it was made against, the newest, and for each item what it is now and what it would be. A party's own proposal is the same record whoever decides it; once decided or withdrawn it stays readable while its record is retained.
- **An activity line:** one of a task's words, run boundaries, turns, results and news heard, and decisions, in commit order. A line of a proposal's change names the proposal and whether it was its making; a line of an amendment that changed the LLM choice names the choice it set. A turn crosses as its bytes, which the client's link decodes; a turn past the page's bound comes with its size instead.
- **A project's:** its policy, its templates' overrides and ceiling among it, its members and roles, its periods and pools, its spend, its recurring tasks' lines each saying when it next runs, and the acts offered, reordering among them.
- **The deployment's:** its workers with their settings and links, its hosts with their program sources' logins, the deployment's LLM accounts, its capacity and recent refusals, and the store's fill and census.
- **The party's accounts** (`Accounts`): the party's own LLM accounts, each with its provider, holder, sources in order with each source's state, uses, list and facts; the facts a provider's terms ask an application to show; the sign-ins and checks under way and how the last ended; the terminal login lent; readiness rows per provider and payer; and two facts a client waits on, *usable* and *settled*. It holds no secret, and the words and screens are the application's.
- **The settings:** the newest revision, each setting with its name and whether it follows its default or a change, each revision held with who decided it and how many live tasks hold it, and the pending proposals of settings. It carries no value: a setting is read whole on its own, and an application's kinds' values come from the application.

## What a task waits on

- **What a task waits on** is the engine's to compute, since only it holds the tree and the inbox together: a party, for a question, a proposal, an escalation or a person task in its tree; its own question; its pending dependencies, the oldest first, and how many; its delegates; news; or nothing.
- **Its waits** are the engine's records: each the task it waits at, its kind, its object, since when, its bound with what happens at it or why it has none, who hears, and for a question its holder's deferral. A line carries its first wait and nearest bound; a task's document carries every wait of its own and how many.
- **Its last activity** is when it last heard words, replied or had a delegate end: a wall time kept on every task, by which lists order.

## Revisions

- **One for each thing a party decides about,** which moves only when that thing changes, never with a priority, spend, a delegate's phase or a run's progress: a hold's, on a held task, moved when it is held anew or its reason changes, never when its escalation passes up, named by a release and an escalation's decision; a spec's, named by an amendment; a person task's (its question, options and results), named by an answer and an amendment of its address; a note's, named by its correction or deletion; and a placed hold's, named by its lift.
- **A proposal never changes once made,** so deciding it names its number; a party it no longer waits for is refused *not waiting*. Stopping, cancelling, moving and a change of priority alone name no revision.
- **Where an escalation waits is checked apart from its hold:** deciding an escalation needs it to wait for the party; releasing, amending or cancelling the held task needs the task in the party's tree or their role to allow it, so a release naming the hold's revision from before a pass up is made.
- **The revision is the promise below the presentation:** whatever showed the person a decision, the request names the revision the engine gave and is refused *moved* if it moved.

## Acts offered

- **Each object's document says which acts the party may make on it now,** as the engine judges it: *made*; *proposable*, and to whom, where it is beyond the party and a proposal of it could be accepted; or *refused*, and why. A presentation offers what the document says; the engine judges again when the request comes.
- **Creating and amending are offered with bounds,** since the answer depends on what the party writes:
  - *creating,* in `me` per project: the charters and procedures the party may create with and their pool left; within, the largest budget, the latest deadline and the authority they may give a task alone; and past that, the largest budget and latest deadline any root task of the project may have. A project whose lists don't fit the document's bounds has no creating offer, never a shortened one.
  - *amending,* in a task's document: within, the whole authority the party may give alone, the budget they may add, and the grants they hold; past that, the policy's ceiling.
  - *beyond the first bound:* proposable to the roles the project's policy names, in order; or, where it names none, refused as lacking authority.

  A client compares a draft with these facts and says which it will be before sending: within the first bound it is made; between the bounds it is proposed; past the second, or with an executor not listed, nothing is sent. A budget `AsAllowed` and a deadline given as a span are within the first bound; the engine judges the span's wall at the decision. An amendment that widens anything is judged whole. No read assesses a draft.
- **Reordering,** in a project's document: whether the party may change its tracked tasks' priorities, judged by their role alone, made or refused, never proposable or bounded. A client that moves tasks reads the project's offer, not each task's.

## What a decision will do

- **It is data,** in the documents that offer it, from the engine's state as the document was made: accepting a proposal, what it grants and costs and the pool that funds it; releasing a held task, what lifting its hold does; cancelling, the live tasks below it counted by phase, and the live runs and pending proposals that end; moving a task, the reservation that moves to the party's pool.
- **The confirmation is the application's:** whether and how a person confirms a deciding act, and which of these facts it shows.

## What every document keeps

- **Parts:** where a jig document names an application's value, it carries the part's reference (its kind, its owner, the connector whose value it is, and jig's key), and the value is in the application's own documents.
- **Times are wall times,** which the store keeps, so a document means the same after a restart.
- **Bounded** in bytes and windows, never in rows sized for one client's screen.
- **A path and an authority cross whole:** a resource's path and pattern with every segment, and an authority with every grant, executor and scope the engine admits; the engine never cuts one or refuses a document for one.
- **Texts are UTF-8,** checked where they enter the engine; a text cut to its bound is cut at a character's boundary and says so.

## Holds

- **A hold's category** is `HoldCategory`. A configured bound a run met is `Exceeded`: the bound, one of nine, and its configured allowance in its unit, never a measured size. jig's phrases for each are `jig-client`'s words; `History`'s takes no number, its unit unknown. The hold is lifted by an authorized `Release`, not by words.
- **A placed hold** holds a task as `Placed`, and the task's hold names it (`PlacedLine`): its owner (a party or a task), its mode (stop or drain), its scope (a subtree or the project), its reason, when it was placed, its revision, whether it is lifted, and whether the reader may lift it.

## Job tasks

- **A job task** shows its executor's kind as `job` with its application's kind number, its spec and result as its application's part describes them, and its attempts. No party creates one: a `Create` naming a job is refused as not offered.
- **A job's result** reaches its requester as an activity line of result kind job, with no words: its result bytes are its procedure's, and no client is sent them.
