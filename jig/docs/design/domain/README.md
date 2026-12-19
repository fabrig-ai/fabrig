# jig's domain

## Purpose

The domain layer an application's engine is built from: jig's core,
which runs work done by agents, procedures and people, keeps it in the
application's store and holds it to its authority; the contract the
application's connectors meet; the root that composes them; the LLM
accounts that pay for runs; and the worlds that test it all. It serves
applications on jig, temper first, with `ops` as jig's example. Its
sub-areas have maps of their own:

- [engine](engine/README.md): the core whole: its children, its vocabulary toward the root, decisions and the store, restart, runs and tools, settings, views.
- [tasks](tasks/README.md): the tasks child: tasks, batches, lifecycle, holds, inboxes, proposals.
- [people](people/README.md): parties, their sign-ins, roles and requests.
- [hosts](hosts/README.md): where runs run: the hub, on workers and in the engine.

## Ideas

- **Five primitives:** the task (what is asked), the executor (an agent, a procedure, a person, a job), the message (all a started task hears), authority (what a task may do) and the connector (an external system). Plans, coordinators, chats and goals are built from them.
- **A decision commits once:** what one event changes and the effects it asks for, in one commit. Effects are made afterwards from the outbox, keyed.
- **The owner keeps the value:** the core names a connector's values by token and size; the root puts each output together from its owners' parts.
- **The root routes and translates:** classes each input (taken, new, public) before any child changes, gathers one decision from every child the event reaches, makes at most one commit, and lets outputs out only through skein-lib's journal.
- **Connectors** are a closed set of the root's children, known to the core by number. Each declares its kinds once, when it is built: resource holds, effect forms, recovery classes. One contract crosses: asks, resource paths, effect descriptions, verdicts, topics' news, procedures' steps.
- **Recovery classes:** each effect kind is keyed, conditional, idempotent or unrecoverable, and its promise of once is stated per class.
- **Facts are read afresh, events are hints;** a connector publishes what changed on topics.
- **Procedures** are step machines acting as executors, level-triggered, their state committed with each step. A step acts through operations and decides no proposal.
- **Authority is a value with an order:** tools, models, grants on resource patterns, delegation, budget, notes. A delegate fits under what its creator has left. Budgets are carved from a funder, and what is unspent goes back at the end.
- **An act** is an actor (a party, a run, a procedure, the deployment), a scope and its operations, admitted whole or refused where it stopped. Who may make which is one table; the checks say whether. An act beyond authority is refused, naming what it lacked; proposing is explicit.
- **Requirements are verdicts** from the connector whose facts they are: met, wait or refuse. A guarded one is checked as the effect is applied, an observed one as it is decided.
- **Budgets on or off:** one switch for the deployment. Off stops judging spend, never the figures.
- **LLM accounts** are runtime state, never configuration: a holder (a person or the deployment), an LLM provider, sources in the holder's order (`sign_in`, `key`, `program`, `none`), each with a state, and uses: whose work it pays for. What a provider says (an email, usage windows) is a facts record of its own.
- **Worlds:** every child has a domain world. The conformance world runs an application's whole engine domain over jig's fakes and crashes it at every commit, while jig's referee checks the promises. A test connector stands in for an application.

## Invariants

- Nothing leaves the engine before the commit it follows from is durable.
- No effect, task or spend passes authority as it stands at the decision: the rules and policy are its root, and a narrowing reaches every later decision.
- With budgets on, recorded spend never passes a budget: a run reserves each completion's most, and a priced effect is charged its most. Only turns a worker lost before their commit escape, within a bound.
- A run of a task that may delegate takes half of what the task has left, or all of it where half is at most the deployment's minimum, capped by the rules' maximum.
- A decision names the revision it saw, and one whose revision moved is refused.
- What the engine holds stays within limits refused at the entrance, growing with work in progress, never with history.
- Retry deadlines are absolute, committed with each attempt; an uncertain unrecoverable effect holds its task for a person.
- Secret values are never committed: they stay in the secrets' store, and the engine alone refreshes them.
- A task keeps its account from run to run and waits for it when limited, never moving to another account of its holder's.
- A host that keeps a person's program logins takes only runs that person's accounts pay for.

## Edges

- **Above:** an application's root, protocol layer and connectors: temper's, and `ops` as the reference root.
- **Below:** skein's crates alone. The core and its children link no smith crate; agents reach them through [hosts](hosts/README.md).
- **Beside:** the client's domain ([its map](../client/domain/README.md)) reads documents and sends acts; [the protocol layer](../protocol/README.md) stores records and speaks the wires.

## Decisions

- Requirements are judged by the connector whose facts they are, not the one making the effect.
- An effect waiting for a verdict is never committed; the asker asks again.
- Periods are the application's to say; the engine keeps no calendar.
- A shrinking pool keeps its holders and admits nobody until it drains.
- The budgets switch lives in the deployment's row, not in the rules or a setting, so an old store reads on with no written job.
- Roots are copied from `ops`, not generated, since step code has no generic items outside skein-lib.
- The conformance world is generic over the application through a trait of its kit; no step code is.
- Each application is its own OAuth client: providers' terms allow no third party's subscription sign-in for Claude, so a Claude plan pays only through Claude Code's own login on a host, a program source.
- A program's login in a lent terminal: the engine relays an ask one way and an exit status the other, never a code or token.
- A provider's facts are a typed, open list of registered kinds, rather than fields on the account or one blob per provider.

## In the code

- `jig-domain-core`: `Core`, its children and its routing; `test_access` for worlds.
- `jig-domain-contract`: what the core and connectors exchange: `Declaration`, `Class`, and `ops` (`Act`, `Actor`, `Op`).
- `jig-domain-authority`: policy: `offered` (who may make which), the checks, and `numbers` (carving, `run_spend`).
- `jig-domain-accounts` and `jig-protocol-accounts`: accounts, sources, lists, facts and terminal lending, and their protocol side.
- `jig-domain-link`: values the link shares; skein-lib's `Journal`.
- `jig/examples/ops/domain`: the reference root.
- Tests: `jig-test-connector`, `jig-test-domain`, `jig-conformance` (`Harness`, `Application`), `jig-core-kit`, `jig-inspect`; the worlds `jig/tests/core` and `jig/tests/conformance`.

## Contracts

None in this area. Stored and wire forms belong to [the protocol layer](../protocol/README.md); who may make which operation is `jig-domain-authority`'s `offered`.

## Open questions

- The deployment's unit of spend, and costs that run over time.
- Fairness among runs on the engine's own loop.
- How fresh an observed requirement's facts must be by default.
- How many commits the focused suite crashes at per scenario.
- Unbuilt work and the questions awaiting the user: [unbuilt.md](unbuilt.md).
