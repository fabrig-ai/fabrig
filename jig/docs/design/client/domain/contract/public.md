Contract: the public documents jig's engine serves anyone who asks, unsigned, and where each field comes from; the public pages applications serve, and whoever reads them, depend on it.

# Public documents

What the public party reads of a public project: each a record of its own in jig's public wire, never a cut of another document, so a field is in it only once added there, and the wire's golden shows every addition in review. Their records and ceilings are [`public-v2.schema`](../../../../../crates/jig-client-protocol-wire/schema/public-v2.schema), with its fields in [`public-v2.fields`](../../../../../crates/jig-client-protocol-wire/schema/public-v2.fields); the public wire's version is its own, `PUBLIC_VERSION` in [`lib.rs`](../../../../../crates/jig-client-protocol-wire/src/lib.rs). The area's map is [`README.md`](README.md).

## What is read

- **Read by a public read,** answered once: no watch and no stream. Text is limited to a task's title and a project's name, and no record holds an internal number: a project and a task are named by their public identifiers, 64-bit values.
- **Projects** (`PublicProjects`): each public project's identifier and name, within the deployment's projects, and the `max-age` public answers carry.
- **A board** (`PublicBoard`), naming a project: its identifier and name; its live public goals by priority within the board's bound, and how many live public goals lie past it; then its ended public goals the public index holds, most recent first. Each goal (`PublicGoal`) is its line, its tree's public lines below it in tree order within the bound per goal, and how many lie past it.
- **A card** (`PublicCard`), naming a project and a public task of it: the task's line, its lineage up to its public goal as identifiers, nearest first, within the tree's depth, and its public delegates' lines within the bound, with how many lie past it.
- **An application's public document** (`PublicApplication`), in jig's envelope: the identifiers of the tasks it names, then its record in the application's own wire, which names a task only by its place in that list.

## A public line

`PublicLine` carries the task's identifier; its title, cut at 256 bytes on a character boundary, and whether it was cut; its parent, none for a public goal; whether it is a goal, and a goal's priority; its executor's kind alone (agent, procedure, person or job); its phase, an ended task's saying how it ended; a held task's hold's kind alone; when it was made, changed, active and ended, each to the second; a goal's spend, none for a task, and no budget; and its public delegates counted by phase class.

## Where each field comes from

| Field | Source | Made by |
|---|---|---|
| a project's identifier | the project's number | the clients' component's permutation |
| a project's name | the project's record | as is, within 64 bytes |
| `title`, `title_cut` | the task's title: its name where its requester gave one, else its spec's first line | cut at 256 bytes on a character boundary, saying whether cut |
| a task's identifier, `parent`, lineage | the task's and its ancestors' numbers, up to its public goal | the same permutation; `parent` none at the public goal |
| `goal`, `priority` | whether the task is tracked, and its priority | as is |
| `executor` | the executor's kind | the kind alone, never who or which |
| `phase`, `hold` | the task's phase and, ended, its ending; a held task's hold's kind | the kind alone, never its reason |
| `made`, `changed`, `active`, `ended` | the task's times | to the second |
| `spent` | a goal's spend, with what its delegates spent | as is; none for a task |
| `delegates`, a folded count | the public index's public tasks | counted after filtering |
| `max-age` | `clients.public.max_age` | as is |

## Bounds

- **The schema's ceilings** bound every list; the public index's bounds (`PublicIndexBounds`: projects, goals, ended goals, lines and depth) set the limits a deployment serves within them. `public_limits` refuses a bound past its ceiling, and `public_bounds` gives the largest encodings of projects, a board and a card, or none valid where the bounds are not, in [`public.rs`](../../../../../crates/jig-client-protocol-wire/src/public.rs).
