# The client

## Purpose

`jig-client`: the client an application holds to reach jig's engine,
whatever presents it: jig's reference UI, a browser, a terminal, a chat bot,
a command line, or a service with no presentation. It holds the link, the
application's watches and reads by handle, its keyed requests and the work
kept across a restart, and carries the application's own families as bytes.
It knows no page and no HTTP. Helpers beside it, optional, are built from
its public surface alone.

## Ideas

- **A step machine the application holds:** `jig_client::Client`, stepped
  with each event, fired at its deadline and settled once per iteration of
  its client root. It gives back what to send and what to tell, runs no loop
  and never calls the application ([`vocabulary.md`](vocabulary.md)).
- **Linked or unlinked:** a linked client holds the link, jig's messages
  and the stream; an unlinked one hands its domain's work to a host that
  carries it and answers it.
- **Handles and keys are the application's:** each names its asker, the
  client root's child that asked, and a number; the client hands the asker
  back and never reads it.
- **A watch** follows one subject; each delivery is the subject's whole
  state within a window. Level-triggered: the client keeps the latest
  document and says `Changed`; the application reads it when it likes.
  Handles on one subject and window share one watch on the engine. A handle
  is opening, live, behind or ended; a dropped watch is not ended, but
  opened again after a backoff under a fresh name, naming the digest of
  what it holds.
- **A read** asks one document or one page of a list from a cursor: one
  attempt, one terminal. What is live is watched; what is past is read.
- **A window** is what the application can show; the engine answers within
  its own rows and bytes and says there are more, never refuses.
- **Keyed requests** go through skein-lib's request table: joined by key, a
  key conflict loud, a name held never loud; kept in the small store before
  sending; sent again under their key after busy, not ready or lost; parked
  while offline or another party's; unknown past the retention; one answer
  each, done or refused only once the engine's commit is durable. `Seen`
  stays in memory; a request carrying a value goes once, beside the table,
  never kept, and its caller asks again under its name.
- **The link** is judged from the stream alone: signed out, starting, live,
  offline or out of date. The stream's hello brings `me`, which confirms
  the party and the retention. A stream its transport let go, a hidden
  tab's, rests and resumes; it is no drop.
- **Versions per owner:** the client speaks one version and layout of jig's
  wire and of each family owner the application declares; each hello
  judges them. An owner not served holds its requests and ends its reads
  and watches; jig's not served, or a record it can't read, makes the link
  out of date.
- **Signing in** by a printed link, a service's credential, an approval, a
  credential held or the transport's own ([`sign-in.md`](sign-in.md)).
- **The small store** keeps unanswered requests and the stream's name
  across the client's own restart ([`small-store.md`](small-store.md)).
- **A run's text** is the one turn being written, taken by offset;
  committed turns come through the task's activity, decoded from smith's
  transcript below the client's surface.
- **The thread** (`thread`) merges committed turns, a person's pending
  words and provisional text in one window bounded by bytes and lines,
  read in pages from the end; the newest lines are never lost.
- **Limits:** every count and byte held is configured. A knob sizes a
  class of the wire's bounds, refused past the class's ceiling, and
  narrows a receiving bound only where the engine sends no more.

## Invariants

- The client never calls the application, never reads a family's bytes
  past their owner, version and size, and never judges authority.
- An ordinary request's record is stored before its first exchange; a
  write not stored retires the requests it carried as not kept; a later
  write holds its own requests.
- One terminal each: `Ended` per handle, `Page` per read, `Answered` per
  request. `Unwatch` ends a handle with none.
- An engine watch counts against the client's limit from its opening to its
  terminal; it is closed only once its opening is answered; no name is
  reused.
- A successful sign-in and a sign-out end every pending read, visibly; a
  read under one credential never answers under another.
- A delivery too large is its watch's alone, kept until healed; `me`'s
  ends the stream.
- A document past the client's bounds is refused as too large, never cut;
  an answer that doesn't decode ends its read malformed, a lost exchange
  ends it unreachable.
- Link consequences settle before the next entrance, deferred reads leave
  in order, and request records precede their sends; the client world
  holds each under load.
- The credential is never domain state and never in the small store.

## Edges

- **Reads:** the API's types ([contract](../contract/README.md)); jig's
  client wire and its schema in `jig-client-protocol-wire`
  ([protocol](../../../protocol/client/README.md)); skein-lib's request
  table, slabs and timers; skein-ui's phrasebook types, for `words` alone;
  smith's transcript, through `jig-protocol-transcript` alone.
- **Read by:** the application's client root, which routes by asker
  ([client domain](../README.md)); jig's reference UI, `jig-client-view`;
  the shells and the default HTTP mapping's client end; temper's clients.
- **Below it:** a transport of the application's choosing, HTTP, a socket
  or in-process: one terminal per exchange, the stream in order then one
  end, and the small store's writes acknowledged in order.

## Decisions

- Presentation-agnostic: pages, drafts, confirmations and notices are the
  presentation's, so one client serves every kind of application.
- Handles over objects: the client holds no store of the truth, only the
  latest document of each watch; the engine's store is the truth.
- Level-triggered watches: a slow client sees fewer deliveries, never a gap.
- One request per decision, compound where needed, never chained; a
  decision names the revision it saw, and the engine judges it.
- No value is ever kept: requests carrying one go once, beside the table.
- `Seen` in memory only: a forward-only watermark is safe to send again.
- jig owns credentials, not sign-in flows: every other flow is the
  application's, ending in a credential it hands over.
- Refuse, never cut: only a view cuts what it shows.
- Families as bytes under their owner's number: the client stays generic.
- A helper is adopted once a second consumer uses it or its meaning is
  hard to keep consistent; correctness is plumbing, never a helper.
- Built for the host and wasm32 as strict-subset step code; hand-offs
  inside are uncapped, each event's fan-out bounded by admitted state.

## In the code

- `jig-client`: `Client`, `Event`, `Request`, `UnlinkedRequest`,
  `LinkView`, `Limits`; helpers `shapes`, `facts`, `thread`, `words`,
  `output`, `accounts`, `workers`.
- `jig-client-domain`: `Domain`, `Limits`, the boundary's `Told`,
  `Outcome`, `Progress`, `Handle`, `Key`, `Watchable`, `Readable`,
  `Readout`; `contract`, the API's types.
- `jig-client-protocol-link`: `Link`, `With`, `Approval`, `AskedLink`,
  `Authorized`, `Record`; `jig-protocol-transcript` decodes turns.
- Tests: `jig-client-world` (`jig/tests/client`) on `jig-client-kit` and
  `jig-client-scripted-engine`; `jig-client-test-kit`,
  `jig-client-test-values` and `jig-client-test-records`.

## Contracts

- [`vocabulary.md`](vocabulary.md): the client's interface toward the
  application.
- [`sign-in.md`](sign-in.md): credentials and signing in.
- [`small-store.md`](small-store.md): what the small store keeps and when;
  its records' layout is `Kept` and `TableEntry` in
  `jig-client-protocol-wire`'s schema.

## Open questions

- What was designed and isn't built, and the questions it left:
  [`unbuilt.md`](unbuilt.md).
