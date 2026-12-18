Contract: jig's client wire, its messages, the connection, keyed requests, reads and watches, and the clients' component's and the link's messages toward a transport; clients and engines of other builds, and every application's transport and server, depend on it.

# The wire and the connection

The records are `jig/crates/jig-client-protocol-wire/schema/client-v45.schema`, their bounds `jig/crates/jig-client-protocol-wire/bounds/client.bounds`, and the engine's cursors `jig/crates/jig-protocol-engine-clients-codec/schema/cursor-v2.schema`. Their versions and layouts are [`versions.md`](versions.md). This document keeps what the schemas can't say: what each message means, how it is answered, in what order, and within what bounds.

## The wire

- **`jig-client-protocol-wire`,** a codec crate generated from schemas
  ([skein's codec](../../../../../skein/docs/design/data/codec/README.md)),
  holds jig's records for both ends: the envelope of every message, its
  owner and its version; the operations of the client's contract
  ([its map](../../client/domain/contract/README.md)), one record each,
  and `Compound { project, operations }`; their answers, with refusals'
  facts, *version not served* among them; the reads and their pages, the
  task query among them; the subjects and their windows; the documents,
  `me`, the task line and the rest; a run's text; the stream's hello,
  heartbeat and endings; signing in and out
  ([`sign-in.md`](sign-in.md)); and the small store's records
  ([`small-store.md`](small-store.md)).
- **In general form.** No record names a shape of work: a chat is a
  `Create` filled from a template; closing it, a compound request; a
  list of conversations or of goals, a task query whose rows are task
  lines; the charters offered for chats, templates in `me`. A new shape
  is data in an application's configuration, never a change to the
  wire.
- **The records are the contract's,** field for field: the joint
  world's translation is the map each end's translation follows, made
  bytes. Where the joint world finds the contract short, the contract
  changes first, and the wire follows.
- **Each application's wire crate** holds its own: its families' asks and
  their outcomes, its subjects, reads and documents. It is generated the
  same way, and depends on no crate of jig's but `skein-codec`.
- **Translation at each end:** `jig-protocol-engine-clients` between the
  wire and the core's vocabulary; `jig-client-protocol-link` between the
  wire and `jig-client`'s; the application's protocol layer between its
  wire and its connectors' vocabularies, and the application between
  its wire and its own. Each is a module of small total functions,
  exhaustive both ways, as the channel's are, generated where the two
  sides match from the crate's own maps file, mostly one way at each
  end.
- **Documents are decoded whole,** into the client's types, and checked
  against the client's limits before they reach `jig-client-domain`: a
  document past its bytes, rows, a path's segments, an authority's
  entries or texts is refused at decoding, as too large, never cut
  silently, and a chip whose phase lacks what it names, an ended chip's
  end time or a backing-off chip's notice, is refused as malformed. An
  authority carries no cut mark. The wire's generated worst cases price
  each document at the client's limits. Connector hold accounts retain
  their independent 512-byte bound, including when the client's general
  text preview limit is smaller. The wire admits that room for document
  texts; conversion still checks every other text against the client's
  limit.
- **The schemas' ceilings bound the client's limits.** Each bounded
  field has a fixed ceiling in its schema, and the client's limits stay
  within them. A list the client bounds by its rows (a task's
  dependencies, a role's holdings, a pattern's segments) takes at most
  32 items, so 32 is the most the client's `rows` may be, and with it
  the rows of its pages and windows. More changes the wire's schema,
  and so its layout. A client whose rows pass it is unusable: the link
  refuses its limits at construction, and nothing is cut to fit.
- **A document's nested collections cross as pieces.** The client bounds
  a document by its bytes in all, not each list by its count times its
  largest item. So a list whose items hold lists of their own (a page's
  rows; the rows of a table in which a contract type that nests itself
  is flattened, each row with its parent's index) crosses as one piece
  bounded by the client's document limit. The client decodes each row as
  it splits the piece, counting it against that limit, so a page of many
  small rows and one of a few large ones cost what they hold. Lists of
  flat items stay lists.
- **Turns cross as their bytes,** smith's, inside the documents that
  carry them, and are decoded by `jig-protocol-transcript` in the
  client's link; a turn that does not decode crosses up as such, never
  dropped. An activity line's turn crosses beside the line's references:
  its bytes; its size, where the turn alone passes the read's byte
  bound; or unread.
- **An invalid run end carries its cause.** `RunEndFailed.invalid_reason`
  is present only for the invalid failure class. It names the saved
  contract-result kind: form, verdict, words, change or followups. With
  no saved kind it says unreadable result, for an adapter's decode or
  translation failure, or an answer the engine couldn't read, and
  `RunEndFailed.unreadable` carries why: the words the attempt's end
  kept, none for an end recorded before them. Every other class omits
  both. This is the ended attempt's immutable fact, not the task's
  current retry context.
- **Every result kind a task hears crosses.** A delegate's result reaches
  its requester as a word whose kind names the result, and `WordResult`
  has a form for each kind the core records: a job delegate's is `job`,
  with no payload. The word, or the `Words` line, carrying a job's
  result crosses with empty words: a job's result is bytes its procedure
  reads, not words, and need not be text. So the engine's translation of
  an activity line, a word or a question's answer refuses no kind the
  core records, and no line a task heard keeps its activity's page, or a
  question's answer, from being served.
- **No time crosses, only walls.** Documents carry wall times, which the
  store keeps; durations (a retention, a heartbeat, a grace, a deadline
  a request gives as a span) cross as durations. A deadline the engine
  keeps on its own clock (an account's next ask, a grace's end) crosses
  as the wall it falls at, which the engine's translation makes from its
  clock and its wall when it makes the document, so a client shows it as
  it shows every other moment.
- **Authority selectors** preserve omission, all and named sets
  (including empty), at most 64 names of 4,096 UTF-8 bytes each. An
  authority document carries `cut` apart from the whole authority
  payload used for edits; decoding keeps the flag, and `whole()` refuses
  a cut projection.
- **What a document carries field by field** (a project's resources, a
  task's dependencies and holds, a run's wait and its refusals, `me`'s
  templates, models, catalogue and expiry, the deployment's hosts and
  readiness) is the schema's. These are bounded, secret-free
  configuration and derived facts; each added field or variant changes
  the layout, and a client at the layout before it is refused by name
  ([`versions.md`](versions.md)).

## The connection

A client keeps one connection to the engine, whatever carries it, of
two parts: exchanges, each one message and one answer; and one stream,
the engine's messages to the client as they come.

- **Exchanges.** Every one of jig's messages but the stream's crosses as
  an exchange: one record each way, answered once. Each carries its
  credential ([`sign-in.md`](sign-in.md)) and names its owner and its
  version ([`versions.md`](versions.md)).
- **A batch** is one exchange carrying many messages: reads, watches'
  openings and watches' closings, each the record its own exchange
  carries, at most 64, under the batch's one credential. Its answer is
  one reply per member, each naming its member, handed out in the
  order they are released: a read's once every commit it reflects is
  durable, an opening's once admitted or refused, a closing's once the
  engine has ended the watch; so one slow read holds back no other
  member's reply. Each member is the message it would be alone: checked,
  admitted, reserved and answered as on its own exchange, its reply the
  record its own exchange's would be, so a member answered busy,
  refused, signed out or not served is that member's alone. A batch
  cut short leaves the members answered as they were; each unanswered
  one is lost as its own exchange would be (*The link*). Keyed requests,
  signing in and out, and approvals keep their own exchanges.
- **The stream** is one per client, for as long as the client keeps it.
  Its opening names the version of jig's wire the client speaks. Its
  first message is the hello: the stream's name, the versions the
  engine serves of jig's wire and of each application's, and the
  heartbeat; then, where the opening named a version the engine serves,
  the layout it serves of each of those owners, and `me`'s value
  (below). Every watch the client opens names its stream.
- **`me` comes with the stream.** The engine opens a watch of `me` for
  every stream whose opening names a version it serves, as it would open
  a client's watch of `me`, the core naming the party from the stream's
  sign-in (*Watches*), and names it `0` on that stream. It sends nothing
  on the stream before the hello, and the hello waits for that watch's
  first delivery, held until durable as every delivery is: it is the
  stream's `StreamEvent::Opened`, `Opened { hello, layouts, me }`, its
  `hello` the hello alone's record, so the ranges come first, its
  `layouts` the layout of each owner the hello serves, jig's first,
  which the client judges before it reads `me`
  ([`versions.md`](versions.md)), and its `me` the document in jig's
  versioned envelope, `Owned`, at the opening's version, whose record is
  what a delivery of `me` carries. `me`'s later values are deliveries of
  watch `0`, paced and coalesced as any watch's. The client opens no
  watch of `me` and never names a watch `0`; an opening naming `0` is
  refused as a name the stream already holds, and a closing of it is
  answered as one the client never opened. The watch holds its place in
  the party's room and the stream's as any watch does, and ends with
  its stream. Refused or ended, it ends its stream: signed out where
  the sign-in ended, and otherwise busy, which the client takes as the
  stream dropped and opens again after its backoff.
- **The hello alone,** `StreamEvent::Hello`, is what the engine sends a
  stream whose opening names no version, or one it doesn't serve: the
  stream's name, the ranges and the heartbeat, with no `me` and no watch
  of it, encoded the same in every version ([`versions.md`](versions.md)).
  So an earlier client, whose opening names none, reads it and is
  refused by name. A client judges it as a hello that names no layout:
  its ranges keep their bytes, and no client reads them.
- **A client is one run of `jig-client`,** from its start to its end: a
  native process; a browser page from its load until it is left. A link
  followed, or back and forward, within the page's history keeps it; a
  reload, an address typed or opened, or back and forward to an entry
  another load made, starts a new client. Each client holds a stream of
  its own, so two clients of one sign-in, two tabs or a page and the
  page that follows it, hold two. The engine never refuses or ends a
  stream for another stream of its sign-in: streams are bounded in all,
  by the component and by the transport (*Bounds*), and an opening past
  either bound is refused as full, naming the bound reached and its
  size: the client keeps trying by its backoffs, as for a dropped
  stream, since a stream may free, and tells its caller the streams are
  full as it does, so a caller whose own deadline passes meanwhile is
  answered full, naming the bound, never a silent timeout.
- **The stream names the one it replaces.** A page that was left, or a
  process that died, may hold its stream, and its watches their places
  in the party's room, until the engine sees the stream's connection
  end: seconds later for a page whose browser drains it, and later
  still for a connection cut half-open; so may this client's own
  stream that dropped. So the client keeps its stream's name in the
  small store, saved at each hello ([`small-store.md`](small-store.md)),
  and each opening of its stream names the last stream it knew: at its
  first opening, the one its kept records name, if any; after, its own
  last hello's. The engine checks the opening's credential, then ends
  the named stream, when it is the sign-in's and still open, as a stream
  gone ends it, before it admits the new one against the streams'
  bounds; so a name kept by another sign-in, or of a stream already
  ended, does nothing, and the opening waits on no other exchange. A
  store copied (a browser tab duplicated) ends the original's stream
  once, which the original takes as any drop. A stream gone stays a
  message any client may send for a stream of its sign-in's.
- **Heartbeats.** The engine sends a heartbeat on the stream whenever it
  has sent nothing for the heartbeat's span. The link tells each of the
  stream's watches it is alive at each heartbeat and each message; past
  twice the span with nothing read, it takes the stream as dropped.
- **A dropped stream** drops every watch on it, each told so, and the
  engine ends them as the client left; until then, each holds its place
  in the party's room. The client reopens them, and the stream with
  them, after its backoffs. A watch's opening or closing that gets no
  answer drops the stream too (*Watches*).
- **An opening on a stream the engine doesn't hold** is answered no
  record, as a closing that conflicts is: a `409` on its own route, a
  part with none in a batch ([`default-http.md`](default-http.md)). The
  stream it names is one the engine ended or never held for that
  sign-in, most often one whose connection went while the client was
  away or asleep and which the client still takes as live, its silence
  not yet past its bound. The fault is the stream's, not the subject's,
  and opening again on a new stream mends it, so it is never refused
  unknown, which the client takes as the watch's end: the client takes
  it as an opening with no answer and drops the stream, every watch on
  it opened again with the next.

### jig's messages

| Message | Carries | Answered with |
|---|---|---|
| a keyed request | its key; the request's owner, version and record: one of jig's operations, a compound request, or an application's request naming its scope | an answer (*Keyed requests*) |
| a read | its owner, version and record: one of jig's reads, or an application's naming its scope and window | the document, a page, or why there is none (*Reads*) |
| opening a watch | the stream's name; the client's name for the watch; the subject, with its owner, version and window | admitted, or refused (*Watches*) |
| closing a watch | the stream's name and the watch's | closed, once the engine has ended it |
| a batch | `Batch { members }`: at most 64, each `read: Owned`, `open: Open` or `close: WatchClose`, the record of that message alone | one `BatchReply { member, reply }` per member, in the order released: `member` its place, from 0; `reply` the record its own exchange would answer, or none where that exchange would be answered no record |
| a stream gone | the stream's name | nothing more: the engine ends the stream and its watches, when it is the sign-in's and still open |
| signing in | a link's secret, the printed link's, the local link's or an asked one's; or, as a service, nothing more than the service's credential, as the message's credential; or an approval's secret, with the grant its loopback return brought or none | a sign-in's credential, refused, not ready, or why a printed link's secret or an approval's can't sign in, a grant that doesn't match among them ([`sign-in.md`](sign-in.md)) |
| asking an approval | its loopback return's port, or none | the approval's secret, its code and its expiry; refused, not ready or busy ([`sign-in.md`](sign-in.md)) |
| asking a link | nothing more than the asking sign-in's credential | the link's secret and its expiry; refused, signed out, not ready or busy ([`sign-in.md`](sign-in.md)) |
| reading an approval, deciding one | its code; and approve or refuse, to decide | what the approval is, waiting with its kind, its source and the reader's; or the decision's answer, an approval with a loopback return approved with its port and grant; not a browser, signed out, not ready or busy ([`sign-in.md`](sign-in.md)) |
| an OpenID authorization | the authorization request's query | go, refused, signed out, not ready or busy ([`openid.md`](openid.md)) |
| signing out | nothing more than the credential of the sign-in it ends | signed out, or not ready |
| a public read | an owner, a layout, a kind and its identifiers, with no credential | the document, unknown, busy or not served ([`public-reads.md`](public-reads.md)) |

On the stream, in its owner's version: the hello, with `me` or alone; a
delivery (a watch's document, whole, in its owner's wire), `me`'s among
them as watch `0`'s; `unchanged`; a run's text; a heartbeat; a watch
ended, with why.

A batch's `BatchReply.reply` holds at least the largest encoded bound of
`ReadAnswer`, `OpenAnswer` and `CloseAnswer`, the records a member's own
exchange answers. A batch names no owner or version of its own: its
members name theirs, as alone, and a closing none, as alone.

### The clients' component's messages

```
in, from the transport:
  Exchange { exchange, credential, browser, via, source, message }   one of jig's messages, an application's record inside it where its owner is the application; the credential as opaque bytes, or none; browser, whether the transport carried that credential itself, as a browser's cookie; via, whether the exchange came by the public name or by the listener's own address, and source, its address or none for unknown
  StreamOpen { stream, credential, replaces, version }  a client opened its stream, naming jig's wire version or none, and the 16-byte name it replaces or none
  StreamTaken { stream }                       the transport took the last message streamed
  StreamGone { stream }                        the stream's connection ended
  ExchangeGone { exchange }                    an exchange's connection ended before its reply: a keyed request's, a read's, a public read's
  PublicRead { exchange, read }                a public read, with no credential
in, from the application's server code (never from a client):
  Mint { exchange, identity }                  an identity the application verified: a provider's number, a subject, a login, a name
out, to the transport:
  Reply { exchange, reply }                    a record (an answer, a page, a watch admitted or refused, a sign-in's credential); not a record; a conflict, answered no record; or the streams full, with their size. For a batch, only its refusal whole
  Part { exchange, message }                   one BatchReply of a batch's, as its member's reply is released
  Done { exchange }                            a batch's last part handed: its exchange is answered
  Streamed { stream, message }                 a record (the hello, a delivery, `unchanged`, a run's text, a watch ended) or a heartbeat
  StreamEnded { stream, why }                  signed out, the engine stopping, or busy: the stream's `me` refused or ended for want of room
  Public { exchange, reply }                   a public read's answer, with when the decision that made it was taken
  Minted { exchange, credential, expires } | MintRefused { exchange, why }
out, to the application's startup:
  Link { secret }                              the printed link's one-time secret, each time one is drawn
  LocalLink { secret }                         the local link's one-time secret, each time one is drawn, kept and never printed
  LinkSignedIn                                 the printed link signed a person in, each time
```

- **An exchange's way and source** are `via: Via`, `Public` or
  `Listener`, the component's type, which the engine end decides and
  names, and `source: Option<IpAddr>`, canonical
  ([`default-http.md`](default-http.md)). The component reads them for
  an approval's kind and source alone ([`sign-in.md`](sign-in.md)); a
  public read and a stream carry neither, and a batch's members are the
  batch's exchange's.
- **`Minted` carries the sign-in's expiry,** its wall time, beside the
  credential, for an application that shows it. The server's cookie
  takes the default mapping's long `Max-Age`, not the sign-in's life
  ([`default-http.md`](default-http.md)). `MintRefused`'s why is not an
  application's provider, a login or name past its bound or not UTF-8,
  not ready, busy, or a people's table full, naming it.
- **Names.** `exchange` and `stream` are the transport's, which the
  component gives back and never reads. The stream's name that watches
  carry is the component's, drawn when the stream opens and sent in its
  hello.
- **Its side toward the engine's root** is the protocol layer's routing,
  as for every component: the core's events and outputs, an
  application's records decoded and encoded through its wire, and the
  secrets' store's records.
- **One reply per exchange,** made once the core has answered and, for a
  keyed request or a read, once that answer is durable. A transport that
  has lost its client drops the reply.
- **A batch's replies are parts.** The component decodes a batch whole,
  within the message's bytes (*Bounds*) and its 64 members, or answers
  it `Reply` not a record, with nothing done. It checks the batch's
  credential once, then takes each member, in the batch's order, as the
  message it would be alone, and hands its reply out as a `Part`, a
  `BatchReply` naming it, when that reply is released; a member
  answered at once (busy, not served, signed out, unknown) is released
  at once. A member its own exchange would answer with no record (a
  malformed member, a closing that conflicts, an opening on a stream
  the engine doesn't hold) is a part whose reply is none. Once every
  member's part is handed, `Done`. `ExchangeGone` lets the batch's
  caller go, as any exchange's: its members' work settles as it would
  have, and their parts go nowhere.
- **A batch is admitted as one exchange, its members as many.** It
  takes one exchange of the sign-in's and of all (*Bounds*) from its
  admission until `Done`. Each member reserves what it would alone: a
  read, a place among the sign-in's reads in flight; an opening, a
  place among its openings in flight, a watch's place on its stream,
  and the core's and the views' rooms as alone; a closing, nothing, as
  alone. A member that finds its room full is answered busy, as alone;
  the others go on. A batch that finds no exchange's room, the
  sign-in's or all's, is answered as its messages sent apart would be
  when each found none: each read and opening busy at once, and each
  closing taken as alone. A batch admits nothing the same messages sent
  apart could not: every check of a member's own exchange stands.
- **A caller gone lets its exchange go.** The transport says
  `ExchangeGone` when an exchange it handed the component ends before
  the component's reply reaches it, its connection ended or failed
  ([`default-http.md`](default-http.md)). The component lets go of that
  caller at once and keeps what the exchange started: the core's or the
  application's answer, when it comes, settles as it would have (a link
  spent, a carried value used or erased, a committed effect kept), and
  its reply goes nowhere. A close waits for the replies owed to callers
  still there, never for a caller gone, so a request admitted before
  its caller left never holds the engine's drain.
- **One streamed message in flight per stream.** The component hands the
  transport the next only after `StreamTaken`, which the transport says
  once it has written the message to its connection, or into a bounded
  buffer of its own (*Watches*).
- **The credential is checked** on every exchange and every stream
  opened ([`sign-in.md`](sign-in.md)). A stream opened with none, or with
  one the engine does not know, ends at once, `StreamEnded` signed out.
- **A stream's opening that names one it replaces,** once its
  credential is checked, ends the named stream first when it is the
  sign-in's and still open, as a stream gone does, then is admitted or
  refused full as any opening; a name of another sign-in's stream, or of
  none open, changes nothing.

### The link

`jig-client-protocol-link` is `jig-client`'s half toward its transport.
`jig-client`'s surface, as the application holds it, is the client's
([its map](../../client/domain/client/README.md)); toward the transport
it is these messages, among the link's others:

```
emitted:  Exchange { exchange, credential, message } | OpenStream { credential, replaces, version } | CloseStream | Save { records } | Erase { records }
heard:    Reply { exchange, message } | Part { exchange, message } | Done { exchange } | Lost { exchange } | Streamed { message } | StreamGone | StreamLetGo | StreamResume | Stored | NotStored
```

A batch is one more of `Message`'s kinds, `Batch`, its record a
`Batch`'s bytes, beside `Read`, `Watch`, `Unwatch` and the rest;
`replaces` is the 16-byte name of the stream the opening replaces, or
none.

- **Messages as bytes.** The link encodes each of jig's messages, and
  decodes each reply and each streamed message, with
  `jig-client-protocol-wire`; an application's records travel inside
  them as bytes under their owner's number, which the application's wire
  encodes and decodes. There is no method, path or header here: those
  are the transport's.
- **One attempt per exchange,** whose terminal is a `Reply`, or `Lost`:
  the exchange failed, or ended without a whole reply within the
  exchange's deadline, which the transport keeps. A batch's terminal is
  `Done` or `Lost`, after a `Part` for each reply that came whole.
  Retrying is the client's.
- **Sent at the settling.** The link hands out no `Exchange`,
  `OpenStream` or `CloseStream` while the client steps: it gathers them,
  in the order they were asked for, and hands them out when the client
  settles. Then each read, watch's opening and watch's closing that may
  leave (an opening once the stream has its name, a closing once its
  opening is admitted, *Watches*) goes in a batch while more than one
  does: its members in the order asked, at most 64 and at most
  `BATCH_BYTES`, 131,072, of the batch's record, the rest in the next
  batch; a message whose record alone passes `BATCH_BYTES`, and one
  with no other to go beside it, goes alone on its own exchange. Every
  other message goes alone, a keyed request with its key. Each
  exchange, a batch one, takes one of the link's exchanges in flight
  (*Bounds*); what finds none waits, in order, for a later settling.
- **Each member is its own.** The link keeps each member's attempt as
  it would alone, and hands each `Part`'s reply to its member, by the
  part's `member`, as the reply of that member's own exchange: a
  record decoded and judged as on its own route; none, as `Lost` on its
  own route. So a read answered busy ends busy, an opening answered busy
  is opened again after its backoff, and an opening refused or not
  served is that watch's alone. At `Lost`, or at `Done` with members
  unanswered, each unanswered member is lost as alone: a read ends
  unreachable, and a watch's opening or closing with no answer drops
  the stream, whose watches the client opens again. A part naming no
  member of its batch still unanswered, or whose record does not
  decode, is the engine's fault: the link takes the batch as lost
  there, each member then unanswered as above, and reads nothing more of
  it until its terminal.
- **The credential** on `Exchange` and `OpenStream` is the one the
  client holds, or none when the transport carries one the client never
  sees ([`sign-in.md`](sign-in.md)).
- **The stream:** opened naming jig's version, the link's own; its
  hello judged by the layouts its `Opened` names
  ([`versions.md`](versions.md)), and its `me` handed on as the first
  value of the client's `me`, watch `0`'s deliveries its later ones;
  each delivery and run's text routed to its watch by name; heartbeats
  keeping the watches alive; `StreamGone`, or silence past twice the
  heartbeat, dropping it; `StreamLetGo`, the transport letting it go
  itself, resting it, and `StreamResume` opening it again at once, its
  watches reopened in one batch at its hello; the stream refused signed
  out, a `Streamed` message the transport makes, ending the sign-in. A
  record of it that the link refuses as malformed or of another
  version, or a watch's answer whose bytes don't decode, drops it and
  leaves the client out of date, `unreadable`; one refused for a bound
  or for its order drops it, to open again after its backoff.
- **The stream it replaces:** the stream's name saved at each hello;
  each `OpenStream` naming the last stream the link knew, the name
  kept at start before the first hello, its own last hello's after. No
  stream gone is sent, and no opening waits for one.
- **The small store's records** encoded and decoded
  ([`small-store.md`](small-store.md)).

## Keyed requests

- **One exchange per attempt.** The request table's send (its attempt,
  its key, its request) becomes one keyed request: the key, the
  request's owner, version and record, with the credential. Its reply,
  or `Lost`, is the attempt's one terminal.
- **A compound request** is one keyed request: one record, `Compound`,
  holding its operations in order, answered by one answer.
- **An owner proposal outcome** carries its proposal number and the role
  first admitted (`OutcomeProposed.to`), in the project of the request.
  Replays retain that role; the proposal document gives its current
  recipient.
- **The engine's side** checks the credential ([`sign-in.md`](sign-in.md));
  hands the core the sign-in's number, the key and the request, decoded
  into the core's vocabulary; and, for an application's request, the
  digest of the record's bytes as they came (SHA-256), which tells a key
  sent again with another request apart. The record is canonical, so
  the same request always has the same digest. A request carrying a
  value (below) has a digest of its own.
- **A request carrying a value,** an LLM account's key added or
  replaced, a sign-in's pasted address, or a moved account's file moved
  in, or an application's request that carries one, is sent once and
  never kept: the client never stores it in the small store, and never
  sends it again by itself. Its key is its caller's name, never made
  from the value.
  - *The engine's side* takes the value out of the record as it decodes
    it, keeps it in the secrets' store before the core sees the request,
    and hands the core the request with the value named by a number jig
    draws for it, never one the request names, and the value's digest.
    An LLM key's value is then adopted into its source's secret row in
    one commit, which erases the carried row. A sign-in's pasted address
    is held, not kept: in the secrets' store's memory alone, never
    written, and erased once its request is answered, the core leaving
    every finish unused. The request's own digest covers its record, the
    value left out, and its value, each after its length, in place of
    the record's bytes as they came, so that a key sent again with
    another value is told apart. Those digests are the only trace of the
    bytes the core keeps, and no value can be read from them.
  - *The client's side* sends it once: an answer of busy or not ready, a
    link down, or a party signed out or not yet confirmed ends it as
    *unsent*, the engine having made nothing; an exchange that ends with
    no whole answer ends it as *lost*, the engine possibly having made
    it. Nothing is sent again by the client. Its caller asks again under
    the same key, with the value; the engine answers a key it has
    answered with its first answer, and erases unused a value kept for
    it again.
  - *No value is in a record kept:* not in the small store, the core's
    commits, an answer kept for its key, a log or a progress report.
  - *Its bound* is the wire's: a keyed request's value is at most
    128 KiB, which holds a moved file under each profile's record bound;
    startup refuses a configuration whose moved file's bound would pass
    it. The engine refuses a key past the bytes `me` states, and a moved
    file past its form's bound, as a limit.
- **A request whose answer carries a value,** an account moved out, goes
  the same way: sent once, never kept, never sent again by the client,
  since its value is given once and a second answer would not carry it.
  - *The engine's side* fills the value as it encodes the answer for
    the exchange that asked, never before the core's commit: the core's
    outcome names what holds it (the moving source), and the clients'
    component asks the application's root for it, which takes it from
    the accounts' protocol layer, once. The value is in no commit, no
    answer kept for the key, no log and no progress report, as a
    service's minted credential is not.
  - *A second answer under the key,* to the request sent again or to a
    join, is the kept answer, its value empty: the value went with the
    first. The client answers its caller *lost* for it (as for an
    exchange that ended with no whole answer): the engine made the
    request, the value is gone with the exchange that carried it, and
    the account's move is cancelled at its deadline. Its caller asks
    again under a new name once it is.
- **The account's move** is in jig's wire: the account changes
  `move_out { account }`, `written { number }` and `move_in { digest }`,
  the last carrying the moved file as the keyed request's value; the
  answer `Made::moving_out { account, number, record }`, the record a
  secret of at most 128 KiB filled for the asking exchange alone; the
  outcome `account_moved_in { account, renewed }` (*written* is answered
  `account_changed`); the refusal `account_move { why }`, `why` one of
  `not_signed_in`, `not_ours`, `held`, `cancelled` and `moving`; and
  `moving` in each source state an account document or a task's wait
  shows.

## Reads

- **One exchange per read,** or one member of a batch (*The connection*),
  answered once: the document, a page with its cursors, or why there is
  none (unknown, busy, signed out, version not served). A page's cursor
  is the engine's, opaque bytes the client gives back. Inside they are a
  record of the family `jig-engine-cursor`, whose fixed-rule values are
  built from its schema text in tests, with a key inside one in the
  store's codec. A cursor names, after its head, the family's layout it
  was written at, `Held { layout, form }`, its head and `layout` the
  same at every layout ([`versions.md`](versions.md)); one of another
  version or another layout does not decode, and its read is answered
  unknown. The wire's bound on a cursor's bytes leaves its `form` the
  room it had before it named its layout.
- **A family window's continuation** is such a cursor too: the `after` of
  an application's read or subject's window holds a `Held` in the form
  `window`, `Window { after }`, `after` the document position its owner
  gave. The engine's crate writes it for an application's translation
  to put in its document (`translate::encode_window`, none past the
  bound it is given) and reads it from the window, judging its head as a
  page's cursor's. One of another version, another layout or another
  form, a bare position among them, does not decode: the read is
  answered unknown, as a page's cursor's is, and a watch's opening is
  refused unknown; the application is asked nothing.
- **A tree's `next`** is written in the form `tree`, which no read
  takes: a page's cursor and a window's continuation each refuse it, and
  a watch opens with no cursor at all, so a client that gives it back is
  answered unknown.
- **Credential boundaries, on the client,** visibly end pending reads
  in the domain's `Page` forms: jig's `ReadNone::SignedOut` or a
  family's `None`, once each, on sign-out and unconditionally on
  successful sign-in, before the first `me` too. The link erases old
  exchange names; the domain retains pending token and optional family
  and fences late completions with its token match. The boundary needs
  no link output, public `Readout` variant or wire record of its own,
  and never replays a read. Supersession and `Unwatch` remain
  abandonment.
- **A task query's page** carries its two groups, live then ended, each
  with its cursor, and says whether the ended group was cut by a filter
  beyond its index's prefix, or has none for the query's keys.
- **An application's read** names its scope and its window, and its
  connector's read, in the application's wire, and is answered with the
  application's document, or unknown, or not allowed.
- **A turn read** (`turn{n, attempt, turn}`) is answered with the
  turn's bytes, or its size where the turn alone passes the read's byte
  bound, or why there is none, as above.
- **Held until durable** on the engine's side, as every read's answer
  is; the exchange waits for it.

## Watches

- **Opening a watch** is an exchange, or one member of a batch: the
  stream's name, the client's name for the watch, its subject and
  window, and the digest of the document the client holds for them, if
  any. It is answered admitted, or refused (unknown, not allowed, busy,
  signed out, version not served); the first delivery follows on the
  stream. Unknown is the subject's: an opening naming a stream the
  engine doesn't hold is answered no record, which drops the client's
  stream (*The connection*). A subject an application's connector judges
  is admitted at the end of the step that takes it, and the connector's
  refusal, if it comes later, ends the watch with its reason. A subject
  of the party's own (`me`, their inbox, an application's subject in the
  party's own scope) names no party, on the wire or in the core's
  events: the protocol layer hands the core the sign-in's number, and
  the core names the subject's party from it, as it does a read's, from
  the sign-ins its people child keeps. The protocol layer never keeps a
  sign-in's party, which a restart would lose.
- **A delivery** is one streamed message: the watch's name, the
  document, whole, in its owner's wire, and its digest. The component
  hands it to the transport when the core releases it (held until
  durable), and tells the core it was taken once the transport says
  `StreamTaken`. Until then nothing more is streamed to that client, and
  the views coalesce what changes meanwhile. A client is never told it
  missed anything.
- **Equal is not sent:** the component keeps, per watch, the digest of
  the document its client last took, and per row and part kind the
  digest of the part it holds. It digests each document the core
  releases as it writes it: the layout, the subject as opened, the
  document's bytes, and each row's parts by their digests, a part
  refused busy by the one the client holds. Equal to the one taken, it
  streams nothing and tells the core it was taken at once; otherwise it
  streams it, and the digests move when the transport has taken it.
  Every whole-document watch's, `me`'s and an application's among them;
  a run's text is not digested. `me`'s first document comes in the
  stream's hello (`Opened`), which carries no digest: the component and
  the client's link each derive it from the jig layout the hello names
  and the `me` record.
- **Reopened naming what it holds:** an opening names the digest of the
  document the client holds, or none. The component keeps it as the
  watch's, and answers the watch's first delivery `unchanged`, a
  streamed message naming the watch alone, where the document's digest
  is the one named and no part of it is busy; otherwise the document
  whole. Taken, `unchanged` settles the delivery as one sent does, and
  its digests are the document's.
- **Ending:** a streamed message naming the watch and why; or closing it
  by an exchange, answered once the engine has ended it. A stream that
  ends ends its watches. Once its connection is closed, the component
  sends each watch's unwatch and outstanding delivery acknowledgements,
  then drops the watch without waiting for the core's ending. Late core
  replies cannot retain the closed stream's slot. A document or run text
  released after its watch is dropped is acknowledged as dropped when it
  arrives, so the core can finish its watch and drain. A name the
  component has never issued is ignored. The core answers an unwatch
  whose watcher it does not know with an unwatched ending.
- **A watch's own refusal ends that watch.** A delivery or a run's text
  on any watch but `me`'s that fails translation, within the wire's
  bounds or at its encoding, ends that watch alone: the client is sent
  its end, subject ended, the core is told as at any ending, and its
  place is freed once it has ended. The component emits one
  `WatchFailed` diagnostic, carrying the sign-in number and the
  translation's schema path and reason, never document bytes, and the
  host writes it to its operator journal. The stream and its other
  watches go on: a record the engine can't make is never a reason to
  end a person's stream. Its end is subject ended, not an answer of its
  own, so that no layout moves for a fault the engine's derived bounds
  rule out.
- **A stream's own refusal is observable.** When its queued records pass
  its byte ceiling, or `me`'s delivery, an `unchanged` or an ending
  fails translation, the component emits one `StreamFailed` diagnostic
  as it starts closing. It carries the sign-in number and either the
  queue ceiling or the translation's schema path and reason, never
  document bytes. The host writes this to its operator journal; later
  deliveries on that closing stream add no diagnostic.
- **A closing follows its opening's answer.** Exchanges cross
  independently, and a closing that overtook its opening would find no
  watch, be answered closed, and leave the watch admitted after it, which
  nothing closes but its stream's end. So the client sends a watch's
  closing only once its opening is answered admitted, and none once it
  is refused. An opening or a closing that gets no answer leaves the
  client unsure what the engine holds: it drops the stream, whose end
  ends every watch on it.
- **Each delivery is settled once, while the engine runs.** The core
  makes a watch's next delivery, or ends the watch, only once the
  component has told it of the last one: taken, once the transport took
  its message; or dropped, when its stream ended first. So a watch's
  end, by the client, by the engine or with its stream, never excuses
  telling the core of a delivery the client took. A restart does: the
  core restarted cold holds no watch, and is told nothing of deliveries
  made before it; the client watches again, and its first delivery is
  the document whole, or `unchanged` where the digest its opening names
  is the document's.
- **A run's text** is a watch of the run: each `RunText` delivery carries
  the turn's name, text after the client's offset, and its end offset.
  `writing` carries the current call being written whole: provider id,
  tool, input suffix, byte offsets and `cut`. `call` remains the call
  being made. The client keeps text and replaces `writing` whole on an
  accepted delivery. A new turn or retry replaces the provisional
  document; a committed turn clears it. Input is carried from the first
  retained character boundary through the last complete UTF-8
  character; an incomplete final character waits for the next piece,
  and invalid UTF-8 omits `writing`. These deliveries leave without a
  commit, marked provisional. Reasoning has no client surface. Only
  conversations are asked for text and input.

## An application's documents and requests

- **On the same messages and stream:** a keyed request names its owner,
  jig or the application's family; a read and a subject name theirs; a
  streamed message's record is its watch's owner's.
- **Scopes:** an application's request, read or subject names its
  scope, a project, the deployment, or the party's own, and a read or
  subject its window. The party's own names no party: the core names it
  from the sign-in (*Watches*), and admits it on the credential alone.
- **The engine's side** decodes an application's record with the
  application's wire, through the protocol layer's routing, before the
  engine's root sees it; on the way out it encodes the connector's
  document and outcome the same way.
- **The client's side:** `jig-client` carries an application's records
  as bytes under their owner's number, and the application decodes them
  with its wire.

## Bounds

- **The client's:** exchanges in flight, the stream's heartbeat
  tolerance, a record's bytes on each side (from the wire's worst cases
  at the client's limits), the stream's message bytes; account receiving
  counts for accounts per list, sources per account and sign-ins per
  list, checked by the link within the held document's decoded room.
- **Transport credit lasts through the terminal answer.** Every emitted
  exchange counts until its `Reply`, `Done` or `Lost`, a batch one
  whatever its members, including a cancelled watch's opening and
  cleanup calls. Ending a logical attempt does not free its transport
  credit. `Link::in_flight` is the unfinished transport exchanges; a
  late terminal frees one without ending a logical operation twice. The
  logical attempts, a batch's members each one, have their own bounds,
  not the exchange bound, so a batch carries what one settling gathered.
  At the client's reads limit, a direct link read is answered
  `Unreachable`; `jig-client` holds a current demand until a read's
  place frees or the demand is cancelled. At the client's requests
  limit, the link answers a keyed attempt `Lost` for the request's
  retry, or `Unsent` if it carries a value in either direction.
- **A watch's opening and closing wait for credit,** as a read does: one
  that finds every exchange but the last in flight is held, in the order
  asked, and sent when a terminal answer frees credit, never ended busy
  or dropped for want of exchange credit. The link's last credit is a
  keyed request's (*An act always finds an exchange*, below). A held
  opening the client closes ends closed, unsent. At the link's watches
  limit, which reserves a place for `me`, a new watch ends busy at the
  link. An admitted opening waits for engine watch room while retired
  watches still take places; cleanup releases their places, or the wait
  ends with the stream or the watch.
- **A held read the client cancels is dropped unsent.** A read the
  domain supersedes or ends while it waits for credit leaves the link's
  queue: `jig-client` tells the link with `Link::cancel_read(read:
  Token)`, an input with no output, public only because the link and the
  client are separate crates. One already sent keeps its transport
  credit to its terminal, whose answer fails its token match. So the
  reads the link holds stay within the client's reads in flight, and the
  held queue keeps the order asked across reads, openings and closings.
- **The transport's:** an exchange's deadline, and what it buffers of the
  stream and of the small store's writes.
- **The component's:** streams in all, whatever their sign-ins; the
  watches one stream holds, each until the engine has ended it, at least
  the engine's watches one client opens at its limit, as a party's room
  is, and past them an opening is refused busy, within the views' limits
  on a party's watches and on all; exchanges in flight per sign-in,
  which its clients share, since an exchange names no stream, and in
  all, a batch one whatever its members. At
  `clients.exchanges_per_client`, where one of them is already a keyed
  request's (*An act always finds an exchange*, below), or at
  `clients.exchanges`, a new keyed request is answered busy, *table
  full*, its table `sign_in_exchanges` or `exchanges` and that figure,
  and a request carrying a value that finds the carried values' room
  full, `carried` and that room; at `clients.mints` an eligible mint is
  answered `MintRefused` with `Full`, a `TableFull`, its table `mints`
  and that figure, and a mint the people's tables refuse carries theirs.
  A busy no fixed table names stays bare: `MintRefused` with `Busy`, as
  for the people's answers full, and a keyed `busy`. A sign-in's
  exchanges are held only by requests in flight, whose caller still
  waits for the answer: an act whose exchange has gone while the core
  still decides it, a parked act, holds none of them, and a request sent
  again under its key, which takes that act's answer, holds one, as any
  request in flight does. So a parked act and its resend leave the
  sign-in room for its other requests, which are answered. A parked act
  stays within the exchanges in all until the core's answer comes, which
  it drops with nobody to take it but a resend. Per sign-in, reads in
  flight, `reads_per_client`, and watches' openings in flight,
  `openings_per_client`, each a read's or an opening's whether alone or
  a batch's member, past which it is answered busy, sized to the
  client's own reads and watches at once, 32 and 31 in the stock
  profile and the dotted overrides `clients.reads_per_client` and
  `clients.openings_per_client`; a batch's members, 64, its schema's
  bound; a message's bytes, a batch's among them, which bound a change
  of settings; what a stream may have queued before nothing more is
  handed out; the heartbeat's span; the public reads' own: in flight,
  per second and its burst, their answers' bytes per second and its
  burst, and the answer ceiling ([`public-reads.md`](public-reads.md));
  and the approvals', fixed ([`sign-in.md`](sign-in.md)).
- **An act always finds an exchange.** A person's act is never queued
  behind reads, at either end:
  - *At the component,* a keyed request finds room among its sign-in's
    exchanges while they are under `clients.exchanges_per_client`, or
    while none of them is a keyed request's. Reads, watches' openings and
    closings, and batches find room under the figure alone. So however
    long the engine holds a sign-in's reads, one act's exchange stands
    above them, and a sign-in holds at most one exchange more than its
    figure, that one an act's. A keyed request that finds neither is
    answered *table full*, `sign_in_exchanges`, as above, and
    `clients.exchanges` bounds every exchange, acts included.
  - *At the client,* a keyed request waiting for credit is sent before
    held reads, openings, closings and batches, whatever was asked
    first, and the link's last exchange credit is a keyed request's: with
    two credits or more, a read, an opening, a closing or a batch is held
    while only one is free. A link of one credit lends it to whichever
    is first, a keyed request before the rest. An act's resend after a
    busy answer waits for credit as a first sending does.
  - *Turned down:* the request's own words, a sign-in's reads and a
    batch of only reads never taking its last exchange. At the stock's
    2 they would leave a sign-in's reads one exchange, so that a read
    asked while a slow one is held is answered busy where it is answered
    now; the act's own room gives the act the same exchange and takes
    none from the reads.
- **The public answers' `max-age`,** the deployment's, at most a bound
  of jig's ([`default-http.md`](default-http.md)).
- **The default mapping's,** at each end: its HTTP machines', TLS's, and
  the stream's buffer, at those limits.
- **Internal hand-offs are uncapped.** The client retains each pending
  read's token and optional family metadata. A credential boundary can
  emit one cancellation `Page` per admitted read, independently of
  watch handles; this bounds the event's fan-out without reserving an
  output queue. The kernel's queues and transport edges keep their
  limits; fixed scenarios check their measured heap peaks against
  ceilings.
