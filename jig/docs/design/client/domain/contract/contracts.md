# Steady pages' contracts

The shapes goal S1 of `temper/docs/design/draft/steady-pages.execution.md`'s changes share and no other area reads, binding while the goal runs (`temper/docs/design/draft/design-economy.md`, 4.3). No lasting document cites it; the goal's last change deletes it. Its rules are the lasting documents': `watches.md`, 1.2; `parts.md`; `cards.md`; `../client/watches.md`, 1; `../../../protocol/client/README.md`, section 5; `../../../domain/engine/views.md`, 2.

## 1. The client wire

`jig/crates/jig-client-protocol-wire/schema/client-v45.schema`, at its version (44), which no change moves: each change moves its layout, named by its fingerprint (`AGENTS.md`, 2). An added field takes a default (`= value`), an added variant goes last.

| Record | Gains | Made by |
|---|---|---|
| `Digest` (new) | `record Digest { bytes: fixed 32 }` | the digest's change (5) |
| `Open` | `holds: option Digest`: the digest of the document the client holds for that subject and window, none on a first opening | the digest's change |
| `Delivery` | `digest: fixed 32 = 0x00…00` (32 zero bytes): the digest of the document as the client holds it once taken (4). A plain field, since the codec takes no default for a record; the same bytes as `Digest`'s | the digest's change |
| `StreamEvent` | `unchanged: Unchanged`, `record Unchanged { watch: u64 }`: a reopened watch's first answer, its document the one the client named | the digest's change |
| `RowPart` | `nothing`: the part has nothing to be made from (`parts.md`, 3) | the busy part's change |
| `SubjectInbox` | `project: option u32` (`cards.md`, 2) | the inbox's change |
| `SubjectInbox` | `parts: list 4 PartAsk` (`cards.md`, 4) | the inbox parts' change |
| `InboxEntry` | `card: option Card` (`cards.md`, 3) | the inbox's change |
| `InboxEntry` | `parts: list 4 RowPart` (`cards.md`, 4) | the inbox parts' change |
| `Card` (new) | `enum Card { question: Question, proposal: Proposal, escalation: Escalation, person_task: PersonTask, result: ResultDocument, left_off }`, each the record its object's read answers, boxed where the codec needs it; `left_off`, with no fields, a card whose encoding passes a card's bytes (`cards.md`, 3) | the inbox's change |

## 2. jig's domain contract

- `jig_domain_contract::parts`: `RowPart::Nothing` and `MadePart::Nothing`, beside `Made`, `Unknown` and `Failed`; `PartFailure::Unreadable` now means a load it needed failed. `Up::Freed`, unasked and with no fields: the loads of the connector sending it that refused a part `Busy` have room again (`parts.md`, 4). The busy part's change.
- The core's vocabulary (`jig-domain-core-vocabulary`): `Subject::Inbox { party, project: Option<u32> }`, and `Watched::Inbox`'s the same key, the inbox's change; `parts: List<PartAsk>` on both, the inbox parts' change. Its `InboxEntry` gains `card: Option<Card>`, a `Card` with one variant per object document the core's reads make (`Question`, `Proposal`, `Escalation`, `PersonTask`, `Result`), then `LeftOff`, the inbox's change; and `parts: List<RowPart>`, the inbox parts' change.
- The core's `documents::DocumentLimits` gains `card_bytes: u64`, a card's bytes as encoded on the client wire, its `Card` value whole (`cards.md`, 3), jig's standard profile setting 65,536: a card whose encoding passes it is `Card::LeftOff` on its row, which is told apart from a row with no card. Where the core can't measure a card's encoding, the clients' component, which encodes it, leaves it off as it translates the row, by the same limit handed to it with the engine's limits; either way the digest covers the row as sent. And `inbox_bytes: u64`, an inbox document's bytes on the client wire (`cards.md`, 3): the window's clamp is the most rows whose worst case, line, a card at `card_bytes` and parts at their bytes, fits it with the document's framing, at least one, at most `rows`; limits where one row passes it, or `card_bytes` is 0, are refused where the limits are checked. jig's standard profile sets 1,048,576. temper's web and terminal client limits check their `document_bytes` at least it, where those limits are tested. The inbox's change; the inbox parts' change adds its parts to the row's worst case.

## 3. The client's contract

`jig_client_domain::contract` names them as the wire does: `RowPart::Nothing`; `Subject::Inbox { window, project: Option<u32> }`, then `parts`, at most 4 `PartAsk`; `InboxEntry`'s `card: Option<Card>`, a `Card` with the variants `Question`, `Proposal`, `Escalation`, `PersonTask` and `Result`, each the type its object's read answers, and `LeftOff`, which the client reads by its object's read; and `InboxEntry`'s `parts`, one `RowPart` per part asked on a need's row, none on an update's.

## 4. The digest

The clients' component's (`../../../protocol/client/README.md`, section 5): SHA-256 (`skein_lib::sha256`) over, in order:

1. the layout fingerprint of the document's family as the component writes it (jig's client wire's, or an application family's);
2. the watch's subject as its `Open` named it, encoded: its `Owned`'s owner, version and record bytes; for the stream's `me`, nothing;
3. the document's record bytes as sent, but with every row's `parts` list written empty;
4. for each row with parts, in the document's order, and each of its parts in order: the part's digest, SHA-256 of that `RowPart`'s encoding, but for a part `failed: busy`, the digest the component holds for that row and kind (the part the client holds), or, holding none, busy's own.

A row's identity, for the digests kept per row and kind and for the client's keeping a busy part (`../client/watches.md`, 1): a task line's task number; an inbox row's `cursor`. A row's entries are written when a delivery is taken, from its parts made, a busy one's entry left as it was, and dropped with every row the taken document no longer holds. An answer `unchanged` writes them from the document made. Nothing of them is stored.

## 5. The changes

- **The digest's change:** 1's `Digest`, `Open`, `Delivery` and `Unchanged`; 4, for every document, task queries' rows included; the client keeping a digest, naming it, taking `unchanged` and keeping a busy part of a task query's row.
- **The busy part's change:** 1's `RowPart`; 2's `Nothing`, `Freed` and the core's marking again.
- **The inbox's change:** 1's `SubjectInbox.project`, `InboxEntry.card` and `Card`; 2's and 3's the same.
- **The inbox parts' change,** after the three: 1's, 2's and 3's `parts`; 4 for inbox rows; the client keeping a busy part of an inbox row.
- **The fuzzy world's change,** after it, and **this document's deletion,** last.
