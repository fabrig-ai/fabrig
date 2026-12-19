# A piece of work's way

## Purpose

How a piece of work is started, shaped and judged by its way: a named
set of task recipes that a project declares in its `.temper/`, or the
stock's where it has none. This area picks the way at a start, resolves
it once to the work's recipes, records them on the work's root, and adds
the work's own rule and classes to what the floor decides. It serves
every door that starts work: the terminal, a chat's offer, a standing
role, the ways page, repairs and follows.

## Ideas

- **A way is recipes in jig's terms.** Its `start` recipe says what is
  made: an agent, a change, a gathering or a person. Each recipe names
  its executor, contract, what it holds, the recipes it may start
  (`delegates`, `gathers`, `at_most`), wakes, budget, deadline,
  priority, models and, for a change, its producer, gates, landing and
  share. No kind of work or role is assumed: the stock ways `land`,
  `change`, `goal` and `milestone` are compositions like any other.
- **The offer and the default.** A project whose `.temper/` holds
  `ways.toml` offers its `offer` alone; any other is offered the stock
  ways. A start naming no way takes `default`, else the first offered
  way that takes no code; one handing in code takes the first that
  takes `diff`. A standing role's default is its grant's first way.
- **One start:** `StartWork` names a way, its words, code handed in, a
  repository, the work it joins (`into`, through that work's `gathers`
  recipe), its values and what it waits for. A chat is no work: it
  starts by `StartChat`, from `ways.toml`'s `[chat]`.
- **Resolved once, at the start:** the way's file and `ways.toml` at
  the project's repository revision (or the stock's), the project's
  templates, the work's own values and the project's charter set give
  the work's recipes: jig's templates and edges, plus temper's
  parameters (the work's classes and landing, a recipe's models, its
  `doing` word and a change's text).
- **Values in four layers:** the floor always holds; below it, member
  by member, the work's own value wins over its way's, and the way's
  over the project's defaults in `ways.toml`.
- **Models by name, taken at each creation** as far as the catalogue,
  the settings charter and the task's authority allow; what none allows
  is dropped and left to the charter, so a way runs on any deployment.
  A change's producer and gates take theirs once, when the change starts.
- **Charters** by name from the project's set, or composed in place from
  listed files; every task of the work binds from the set at the work's
  starting revision.
- **The work's own rule:** a change of the work records its landing's
  CI, up to date and approvals, its gates, and the defaults' rules by
  path; it joins the floor's covering rules wherever criteria are
  computed. A way's gate has an identity of its own, blocking or
  advisory, a freshness and a lens.
- **What reaches the requester:** a decision in the work is judged by
  its way's classes (`[reaches]`) in place of the project's; path sets,
  the fixed waits and Always ask still apply, the strictest winning.
- **The `doing` word:** an agent's or a person's recipe may name what
  its rows say while they run; a change says its producer's word while
  built and its running gate's while reviewed.
- **A standing role's grant:** lines of its own words, laid down from
  its role file, naming the ways it may start and the values it may set
  freely or only tighten.
- **A root of work** is a task with no parent in the project's work
  that is work: a procedure, or an agent tracked or not a leaf.

## Invariants

- Only a start in a way makes a root of work, and the root keeps its
  recipes. A party's batch or a run's outside a way's work that would
  make one is refused, naming the ways offered. Work of no way that
  ended reads with no way and is never matched to one.
- Only temper's engine gives recipes; no client's or agent's creation
  carries them.
- What the work starts is made from its record, along an edge and within
  `at_most`, never from the way looked up again.
- Running work keeps its way and charter set until its requester moves
  it to the newest revision; a change to a way reaches new work only.
- The work's rule only adds: any refusal wins, else any wait. No way or
  piece of work lowers the floor or lifts a default rule by path.
- A start's refusals name ways, recipes and executors, never a kind of
  work. While the home's `.temper/` is unread, a start waits.
- A way that doesn't resolve (a file that no longer reads, a charter the
  set lacks, an approval no eligible person can give) refuses the start
  by name.
- A way's gate whose judge is the deployment's reviewer word for word is
  the floor's review, run once and counted for both; words differing in
  any byte, a lens or a model of its own make a review of its own.

## Edges

- **`.temper/`** ([protocol/temper-dir](../../protocol/temper-dir/README.md)):
  the way file, `ways.toml` and role file formats and their one reader;
  this area takes what that read judged.
- **jig** keeps the recipes on the work's root, admits each creation
  along an edge, and binds charters from the project's set.
- **The forge** ([forge](../forge/README.md),
  [change](../forge/change/README.md)): the change procedure takes a
  change's text (its `into`, producer, gates, rule and share) and
  computes its criteria with the work's rule;
  [attention](../forge/attention/README.md) judges decisions by the
  work's classes; [landing](../landing/README.md) shares turns by way.
- **Chats** ([copies](../copies/README.md)): a chat's exits are ways,
  and an accepted offer is a start.
- **Agents** ([agent](../agent/README.md)): the `start` tool, and the
  briefs that list a role's ways and a run's recipes.
- **Clients** read the offered ways, their paths, a work's way names and
  its rows' `doing` words.

## Decisions

- Recipes, not shapes or fixed roles: a project composes primitives.
- `ways.toml` is all or nothing: present, the project's ways and
  charters alone run; absent, the stock's.
- Models are temper's text on a recipe, not a template's choice: jig
  holds a template's choice exactly, so it could be neither replaced by
  the work's nor dropped where a deployment can't run it.
- A grant is the role's words, not jig's authority, which holds no
  application member.
- The stock's landing rules ask no review; it lives in the stock
  `change` way's gate, so `land` lands a branch as it is.
- Copying the stock reviewer into `.temper/charters/` buys no second
  review.
- Resolve once and record: no running task reads its way again, and a
  move to the newest revision is explicit.
- No work of no way: one path makes roots, so every page draws work
  from its way's words.
- A role's way that starts with a gathering is proposed to its person:
  jig admits a gathering only as a party's root.
- `doing` is 1 to 14 bytes of lowercase text, to sit among temper's
  own state words.

## In the code

- `temper-protocol-ways`: a way's file and `ways.toml` read and checked,
  the stock ways and gallery entries, grants, `WayRule` and `WayGate`,
  `reaches` and `doing`.
- `temper-engine-domain-ways`: `resolve` and `resolve_chat`
  (`Resolving`, `Resolved`, `Unresolved`), `StartWork` and `StartChat`,
  offers and accepts (`work::offers`, `work::accept`), models
  (`work::models`), a change's text (`work::change`), and a way's path.
- `temper-engine-domain`'s routes `work` (starts and moves), `roots`
  (refusals of work of no way) and `ways` (reads).
- `temper-protocol-reaches`: the judgement of what reaches a person.
- `temper-client-tools`' `way`: `work start`, `way list`, `way update`.

## Contracts

None of its own. The way file, `ways.toml` and role file formats are
the [`.temper/`](../../protocol/temper-dir/README.md) area's; the work's
stored form is
`temper/crates/temper-protocol-store-codec/schema/store-v25.schema`, and
the clients' wire
`temper/crates/temper-client-protocol-wire/schema/client-wire-v1.schema`.

## Open questions

- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
