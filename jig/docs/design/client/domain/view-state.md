Contract: the reference UI's stored records, where a person was and the drafts they were writing, kept in an application's small store; a client updated since reads what an older one kept, and an application's host keeps them under these keys.

# The reference UI's records

The reference UI (`jig-client-view`) keeps two records of its own, and nothing else: requests are
the client's to keep, and everything a page shows is read again. The rest of the reference UI's
state is code, mapped in [the client's map](README.md).

## What is kept

- **The place:** where a party was, by its address (the inbox or the conversations, each for one
  project or all; a task and its section; a project and its section; the deployment). One per
  small store.
- **A draft:** the words a party was writing to a task, with its touch order, a count that orders
  the drafts by their last edit, not a time. One per task.

Each names its party. A record is saved only for the party signed in and confirmed by `me`; one
naming another party is never erased by this one, and its words are never restored to it.

## Its form

- **The schema** is [`records-v1.schema`](../../../../crates/jig-client-view-codec/schema/records-v1.schema),
  family `jig-client-view-records`, version 1, with its bounds in
  [`records.bounds`](../../../../crates/jig-client-view-codec/bounds/records.bounds); the codec,
  generated from it, is `jig-client-view-codec`.
- **The value** is a `StoredRecord { layout, record }`: the layout digest of the family it was
  written at, and the encoded `ViewRecord`, a place or a draft.
- **The key** lies in the reference UI's own namespace, apart from the client's records, whose
  keys are 16 bytes or the client's stream key: the place under the one byte `0`; a draft under
  the byte `1` followed by its task's number, eight bytes big-endian.
- **Encoded and decoded** by `jig_client_view::records::{encode, decode}`, which give and take
  the key with the value.

## Reading what an older client kept

- **Named by its layout.** Every record names the layout it was written at, and its head and
  `layout` field are the same at every layout. So a client updated since reads what an older one
  kept at its own layout.
- **Dropped, never guessed:** a record at another layout, one that does not decode or has bytes
  after its end, one under a key that is not its own, and a draft whose words exceed the
  configured text bound are dropped at `Start`: a draft lost, a place forgotten for the home page.
- **The family's version is frozen;** its declarations are free to change, since no record at
  another layout is read.

## Kept through the application

- **Asked, not written.** The reference UI asks the application to keep its records by
  `Request::Save { records }` and to drop them by `Request::Erase { records }`, and is given them
  back at `Event::Start { records, .. }`. The application keeps them where it keeps the client's
  small store, under the keys above; jig's test application's browser shell keeps both in the
  tab's session storage.
- **Written with the client's.** The client root gives the host a step's records of its children,
  the reference UI's among them, before the transport requests of the same step, each group in its
  own order: a composer cleared because its words were sent is never restored beside the kept
  request that carries them. The client's worlds pin this order
  (`child_records_precede_transport_within_a_step`).
- **Coalesced:** a draft is kept at once in the reference UI's state and saved after the
  configured save delay; words made durable erase the draft they came from, and later typing
  survives their answer.
- **Bounded:** the drafts kept are a limit (`drafts`), and a draft's words are bounded by the
  schema. A new draft with no room erases the party's oldest-touched draft first; a record with no
  room and none it may replace is refused, said as `Limit::Records`.
