Contract: `jig_client::Client`'s interface toward the application, the events it takes, what it asks and what it is read for; every application's client root and host that steps a client (jig's reference UI, temper's clients and shells) writes against it.

# The client: vocabulary toward the application

The types are the code's, and this document does not restate their fields:
`Event`, `Request`, `UnlinkedRequest` and `LinkView` in
`jig/crates/jig-client/src/client.rs`; `Told`, `Outcome`, `Progress`,
`Pending`, `Document`, `State`, `Why`, `Readout` and `Link` in
`jig/crates/jig-client-domain/src/boundary.rs`; `With`, `Approval`,
`AskedLink` and `Authorized` in
`jig/crates/jig-client-protocol-link/src/boundary.rs`. What follows is what
they mean. The map is [`README.md`](README.md).

## 1. Stepping

```
Client::new(limits, seed):      step(now, wall, Event, &mut Queue<Request>), fire(now, wall, ..), settle(now, wall, ..)
Client::unlinked(limits, seed): step_unlinked(now, wall, Event, &mut Queue<UnlinkedRequest>), fire_unlinked(now, wall, ..)
both: next_deadline()
```

- **`now` and `wall`** are the monotonic instant and the wall time, as
  every step machine takes them.
- **Limits a client can't represent** are refused at construction,
  `Unusable::Limits`.
- **`fire`** runs what is due, at the deadline `next_deadline()` gave: the
  backoffs of requests, of signing in and of opening the stream and its
  watches again, the stream's silence and the retention's cutoff. A link
  out of date has no deadline.
- **`settle`,** once the client root has routed every event of its
  iteration and what followed from it. Linked, `step` and `fire` give the
  transport no `Exchange`, `OpenStream` or `CloseStream`: the link gathers
  them, in the order they were asked for, and `settle` gives them, the
  gathered reads, watches' openings and closings in one batch while more
  than one is gathered. `Save` and `Erase` leave from `step` and `fire`, so
  a kept request's record is stored before its exchange leaves. Unlinked,
  `settle` gives nothing.
- **Handles and keys are the application's.** Each names its asker and a
  number of the asker's. The asker is the owner number of the client
  root's child that asked (jig's reference UI's is `Asker::JIG`, 65536):
  the client keeps it, hands it back with everything it says of that handle
  or key, and never reads it. The client root routes by it.

## 2. What it hears

- **From the application:**
  - *`Start { kept }`:* the small store's records, as the host loaded
    them, before any other event ([`small-store.md`](small-store.md));
  - *`SignIn { with }`, `SignOut`, `AskApproval`, `ReadApproval`,
    `DecideApproval`, `AskLink` and `Authorize { query }`:* signing in and
    out, an approval's ask, read and decision, an asked link, and an
    authorization's query ([`sign-in.md`](sign-in.md));
  - *`Watch { handle, subject }` and `Unwatch { handle }`:* a subject of
    jig's, which carries its window where it has one, or a family's as
    bytes with its scope and window. A `Watch` on an open handle changes its subject or window:
    the handle keeps its last document, behind, until the new one's first
    delivery. `Unwatch` ends the handle with no `Ended`;
  - *`Read { handle, read }`:* one document, or one page of a list from a
    cursor the read carries; a `Read` on a handle whose read is in flight, or an `Unwatch` of
    it, abandons that read, whose terminal is dropped;
  - *`Send { key, name, request }`:* an operation, a compound request, or a
    family's request as bytes, with an engine name or none;
  - *`Carry { key, name, request, value }`:* a request carrying a value, or
    whose answer carries one: sent once under its name, never kept, never
    sent again by the client.
- **From the transport:**
  - *`Reply { exchange, message }`:* the one record that answers an
    exchange; *`Part { exchange, message }`:* one reply of a batch's answer,
    as it comes whole; *`Done { exchange }`:* a batch's answer ended whole
    after its parts; *`Lost { exchange }`:* none came whole, or a batch's
    answer was refused or cut short, after the parts that came whole;
  - *`Streamed { message }`:* one event of the stream, in order;
    *`StreamGone`:* the stream ended; *`StreamLetGo`:* the transport let the
    stream go itself, a browser's hidden tab, and *`StreamResume`:* it may
    hold one again, the tab shown;
  - *`Stored` and `NotStored`:* the last `Save` or `Erase` written, or not.
- **A host that knows its stream is gone** may say so with
  `stream_gone_retry_now`, which takes `StreamGone` and opens the stream,
  or the stream and its watches, again without waiting for the first
  backoff; a retry that fails backs off as before.

## 3. What it asks for

- **Of the transport** (`Request`):
  - *`Exchange { exchange, credential, message }`:* one of jig's messages
    with the credential held, or none, a batch of reads and watches among
    them; answered by one `Reply`, by a batch's `Part`s then `Done`, or by
    one `Lost`;
  - *`OpenStream { credential, replaces, version }` and `CloseStream`:* the
    one stream every watch's deliveries come on, opened at jig's wire
    version; `replaces` names the last stream this client knew, the one its
    small store kept at start and then its own, or none;
  - *`Save { records }` and `Erase { records }`:* the small store's,
    written before the requests they keep are sent.
- **Of the host:** *`ServiceCredential { party, credential }`:* a service's
  credential an owner made or reissued, given once, before that request's
  answer; the host shows it once, and the client keeps no copy.
- **Of the application,** told, never asked to act (`Told { told }`):
  - *`Link`:* the link's state, whenever it or a fact beside it changes
    ([`sign-in.md`](sign-in.md)); the application reads what it shows with
    `client.link()`;
  - *`Changed { handle }`:* a newer document for the handle, the handle
    behind or live again, or a delivery refused as too large;
    *`Text { handle }`:* more of a run's text; *`Ended { handle, why }`:*
    the handle's one terminal, for what opening again would not mend: not
    served, unknown, not allowed, its subject ended, signed out, or refused
    by the client's limit;
  - *`Page { handle, page }`:* a read's one terminal: the document or the
    page; refused by the client's limit on reads in flight; version not
    served; or jig's reason there is none (unknown, gone, too large with
    its size, too linked, malformed, refused, busy, signed out, or
    unreachable when its exchange was lost or never sent); a family's read
    with no record for any of its failures;
  - *`Pending { key }`:* the request's progress changed; *`Answered { key,
    outcome }`:* its one answer; *`Kept { key, request }`:* a request
    restored at start; *`Dropped { count }`:* how many kept records were
    dropped at start, unread, under no asker.
- **Of an authorization, an approval and an asked link:** `Authorized`,
  `Approval` and `AskedLink`, each one answer, kept nowhere
  ([`sign-in.md`](sign-in.md)).

## 4. Progress and answers

- **Progress** (`client.pending(key)`, with the request's party and its
  owner): in flight; retrying, and why (busy, the engine's answers full,
  one of its tables full, not ready, lost, or a final answer that did not
  decode, told once per answer); parked (offline, signed out, or another
  party's); held while its owner's version is not served; unknown.
- **The outcome:**
  - *answered:* the engine's, done with what it made or decided, or
    refused with its facts; a family's outcome as bytes under its owner;
  - *unknown,* the client's own: past the retention, whether the engine
    made it is unknown;
  - *not kept,* the client's own: its record could not be written, so it
    was never sent;
  - *refused by the client's limit:* past the requests or bytes the client
    holds, answered at once and never queued;
  - *unconfirmed,* the client's own: sent before `me` named the party;
    answered at once, nothing kept or sent;
  - *held,* the client's own: its name is held by another request in the
    table; answered at once, nothing kept or sent;
  - *full:* the engine's table of retained answers is full, with how many
    it holds and when it has room;
  - *unsent* and *lost,* the client's own, for a carried request only: the
    engine did not make it, or may have; its caller asks again under its
    name.

  Done and refused come only once the engine's commit is durable.
- **A key** sent again with the same request is joined to the first; with
  another request it is a key conflict, the application's mistake, and
  loud. A name held is never loud: a name comes from outside the
  application.

## 5. What it is read for

- **It never calls the application.** What it tells is a value in the
  queue; what it holds, the application reads:
  - `client.document(handle)`: the handle's latest document, its state
    (opening, live, behind, ended) and a refusal as too large, naming the
    field and the bound it was judged by;
  - `client.text(handle)`: the run's text held for the handle, the one turn
    being written;
  - `client.pending(key)`: the request's progress, its party and its owner;
  - `client.link()`: the link's state; whether a record it could not read
    made it out of date; the party confirmed; each declared owner the last
    hello does not serve; a sign-out that did not reach the engine; why the
    last sign-in installed nothing; a stream refused full, with its bound;
    whether a watch was last answered busy; the credential held and its
    expiry;
  - `client.reads_out()`: how many reads of every asker are in flight, so
    a read no person waits on can wait until none a person waits on is out.
- **It never reads an application's value.** A family's request, read,
  subject, page and document are bytes under their owner's number, which
  the application's wire crate encodes and decodes; the client reads their
  owner, version and size alone. The application declares each owner, its
  version and layout, as it makes the client, and a family naming another
  is the application's mistake, and loud.
- **It never decides for a presentation:** what to show, when to confirm,
  what to keep of a draft. It gives the facts as data: the documents with
  their revisions and offers, and each request's progress and answer.

## 6. Without a link

`Client::unlinked` makes a client that holds no link: its host carries the
domain's work in the link's place and answers it with `Up`.

- **What differs in:** `StartUnlinked { kept }`, the request table's
  records, in place of `Start`; `Up { up }`, the host's answers; `SignOutLost`,
  a sign-out that did not reach the engine; `ApprovalAnswer { answer }`, an
  approval's answer the host carried. Its only sign-in is `Transport`.
  `Stored` and `NotStored` change nothing.
- **What differs out** (`UnlinkedRequest`): `Down { down }`, the domain's
  work (a save, an erase, a send, a watch opened, continued or closed, a
  read); `SignOut`, which the host answers; `ApprovalAct`, an approval's
  ask, read or decision, which the host carries, and `Approval`, its answer
  as the host gave it back; `Told`, as a linked client's. An authorization
  is answered `Authorized::Lost` and an asked link `NotAsked` lost, at once.
- **A linked client's `Request` holds no `Down` and no `SignOut`:** what its
  domain asks goes to the link, and its sign-out is an exchange.
- **A pair given the other mode's client is a fault** (an assertion), as is
  an event of the other mode.
