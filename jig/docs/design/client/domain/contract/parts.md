Contract: an application's parts on task query rows and the ended group's mark; applications' connectors that make parts, and their clients that draw lists of tasks with them, depend on it.

# Parts on task rows

A task query names the application's parts it wants, and each of its rows comes with its own, so a list of tasks is drawn with no read per row. Its answers carry the ended group's mark, so a client reads that group again only when it would read otherwise. An inbox's need rows carry parts by the same rules ([`cards.md`](cards.md)). The records are the client wire's `PartAsk`, `RowPart`, `PartFailed`, `PartFailure`, and the `ended_mark` of `Tasks` and `TaskPage`, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema). The area's map is [`README.md`](README.md).

## A query names its parts

- **`parts`,** a field of the task query, at most four, each a `PartAsk`: its owner, the application's family by number; its kind, the owner's number for one kind of part; and the owner's version the client decodes. A query naming none has rows carrying none.
- **Part of the subject:** two watches naming different parts are two subjects.
- **Checked by the engine's clients' component,** as an envelope is: a part whose owner or version the engine does not serve is answered `not_served` on every row, naming the owner and the ranges served; a kind no connector of that owner declares is answered `unknown` on every row. Neither refuses the read or the watch, nor asks a connector.
- **Parts add nothing to whom a query admits;** the query is windowed and clamped as any.

## A row carries its parts

- **One per part named, in the query's order,** on every row, live or ended, in a read's answer and in every delivery. A line nested in another document carries none. Each `RowPart` is:
  - `value`: the part's record in its owner's envelope, at the version asked; jig reads none of its bytes;
  - `nothing`: the part has nothing to be made from;
  - `not_served` or `unknown`, as above;
  - `failed`, with why: `busy`, the loads it needed were full; `too_large`, past its kind's bytes; `unreadable`, a load it needed failed.
- **A row is whole without one:** a part not made leaves its row drawn from its line until the row comes again; nothing reads per row in its place.
- **On a watch, busy keeps what the client holds:** the client keeps the part it holds for that row and kind, and the engine compares the delivery as if that part were sent, making it again when its load frees. In a read's answer, busy is a part not made.
- **At the client,** jig's link checks that a row carries as many parts as its query names, each value's envelope naming the owner and version asked, or the answer is malformed; it hands each value's bytes to the application undecoded.

## Made as reads are

- **By the owner's connector, through the root,** as each row is made for an answer or a delivery, once per answer, handed the rows' lines, the kinds and versions, and the party it answers. There is no read of a part by itself.
- **Its visibility is its row's:** a connector is handed only rows the party may see.
- **Durable before shown:** the answer or delivery, parts and all, is held until every commit it reflects is durable.
- **Bounded by its kind:** each kind declares its bytes, and a part past them is `too_large`. An application fixes its kinds' bytes so that its client's window of rows, each with its line and parts, fits the client's document bytes.

## Marked with its row

- **Each kind names its inputs:** its task's line, its task's notes, its delegates' lines, its delegates' notes, and the application's own records of the task, which its connector marks.
- **A commit to an input marks the row's watches,** and the next delivery makes the part again. A note made, edited or deleted in a task's scope is a commit to that task's notes and to its requester's delegates' notes.
- **A part refused busy on a watch is made again** when the load that refused it frees; a connector says when its loads have room again.

## The ended group's mark

- **`ended_mark`,** on every answer of a task query's read and every delivery of its watch: a number that grows whenever the query's ended group would read otherwise: a task it selects ends, leaves the group, shrinks to its summary, or an ended row's part moves. It may grow more often, never less; a restart may grow it once. A query with no ended group carries 0.
- **Taken before the rows:** a read carries the mark as it stood when the read began; a delivery, as it stands when made.
- **The client reads the ended group's first page again only when the mark grows** past that of the ended read it holds, since live deliveries coalesce and cannot show a task that started and ended between two of them.
