Contract: the inbox watched by project, its rows carrying their cards and parts; applications' clients that draw a project's needs from one watch depend on it.

# Cards on inbox rows

A party's inbox is watched by project, and each of its rows carries what its card draws: jig's own document of the row's object, and an application's parts, as a task query's rows carry theirs ([`parts.md`](parts.md)), so a page draws a project's needs from one watch with no read per card. Its records are the client wire's `SubjectInbox`, `InboxEntry` and `Card`, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema). The area's map is [`README.md`](README.md).

## The inbox by project

- **`project`,** an optional key of the `inbox` subject and part of it: two watches naming different projects are two subjects. Naming none, the watch is the party's whole inbox.
- **Naming one,** its document is the party's entries that show in that project: an entry whose `projects` names several shows in each.
- **Filtered before its window:** the entries that show are taken in the inbox's order, needs then updates, and the window is cut from them; its totals count the project's entries, and its cursor says there are more. Another project's entries never take a row.
- **Admitted** on the party's role in the project, as a task query naming it: a party with none is refused not allowed, and one who loses their role has the watch ended.

## A row carries its card

- **`card`,** on every row of an inbox watch: the document its object's read answers: a question, a proposal, an escalation, a person task, a result, or words. A reply's row carries none. An inbox read's rows carry none.
- **Made as the read makes it,** with the same visibility and acts, for the party whose watch it is, from live state. A row whose object would load from the store carries none, and the client reads that card.
- **To their bounds, with a continuation:** each text is bounded as in its object's document, cut at a character's boundary and saying so, and read whole only once the person opens the card: a question's words and a proposal's reason in the asking task's activity; a person task's specification and a result's report by `task_text`, from the offset the card's bytes end at.
- **A card has its bytes:** the engine's documents limits name a card's encoded bytes (65,536 in jig's standard profile). A card past them is left off its row, and the row says so (`left_off`); the client reads such cards by their objects' reads, all those of one delivery in one exchange, never one request per card.
- **Fits the client:** the documents limits name an inbox's bytes (1 MiB in jig's standard profile), and the window is clamped at admission to the most rows that fit, each with its line, its card and its parts, never fewer than one. Limits whose one such row passes an inbox's bytes, or whose card's bytes are zero, are refused when the engine starts. An application keeps its client's document bytes at least its engine's inbox bytes.

## And its parts

- **`parts`** on the `inbox` subject, at most four, each a `PartAsk`, as a task query's: part of the subject, checked, served and answered the same way.
- **A need's row carries them,** one per part named, in the subject's order; an update's row carries none. A need whose task the engine does not hold live answers each part `nothing`, and no connector is asked.
- **Busy and nothing** are a task row's: a part refused busy is kept by the client and made again when its load frees.

## Marked

- **As the party's inbox:** a party's entries, role or pool touched mark every inbox watch of theirs, with or without a project.
- **As its rows' cards and parts move:** a task touched marks the inbox watches holding a row whose card shows it; a commit to an input of a part a watch names marks the inbox watches holding a need row of that task.
