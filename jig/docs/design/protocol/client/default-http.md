Contract: jig's default HTTP mapping of the client's protocol, its routes, statuses, headers, cookie and bodies; browsers, native clients, proxies and application servers using either end depend on it.

# The default HTTP mapping

jig's option for the transport: the component's messages and the
link's ([`wire.md`](wire.md)), onto HTTP, both ends. An application uses
it, wraps it, or writes its own transport; neither end decides anything
of jig's model, and the component below knows none of it. The bodies are
the records of `jig/crates/jig-client-protocol-wire/schema/`.

## Routes

Under the prefix the application mounts it at, the same paths at every
prefix; jig's test application mounts it at `/jig`.

| Route | Message |
|---|---|
| `GET <prefix>/v1/stream?version=<version>` | opening the stream, naming jig's wire version in decimal, answered with server-sent events; `&replaces=` names the stream it replaces |
| `POST <prefix>/v1/request` | a keyed request |
| `POST <prefix>/v1/read` | a read |
| `POST <prefix>/v1/watch` | opening a watch |
| `POST <prefix>/v1/unwatch` | closing a watch |
| `POST <prefix>/v1/batch` | a batch of reads, watches' openings and closings, answered a reply at a time (*A batch*) |
| `POST <prefix>/v1/stream-gone` | a stream gone |
| `POST <prefix>/v1/sign-in/link` | signing in with the printed link's secret, the local link's or an asked one's |
| `POST <prefix>/v1/sign-in/deployment` | signing in as a service, its credential as the bearer |
| `POST <prefix>/v1/sign-in/approval` | taking an approval with its secret ([`sign-in.md`](sign-in.md)) |
| `POST <prefix>/v1/approval/ask` | asking an approval |
| `POST <prefix>/v1/approval/read` | reading an approval by its code |
| `POST <prefix>/v1/approval/decide` | approving or refusing an approval by its code |
| `POST <prefix>/v1/link/ask` | asking a link, with a person's credential ([`sign-in.md`](sign-in.md), the asked link) |
| `POST <prefix>/v1/sign-out` | signing out |
| `POST <prefix>/v1/authorize` | an OpenID authorization ([`openid.md`](openid.md)) |
| `GET <prefix>/v1/public/<owner>/<layout>/<kind>[/<id>[/<id>]]` | a public read (*Public reads*, [`public-reads.md`](public-reads.md)) |

- **A POST's body** is its message's record, `application/octet-stream`.
  Its answer is `200` with the reply's record and `Cache-Control:
  no-store`, whatever jig's answer says: a refusal, signed out and a
  version not served are records; a batch's is its replies, each framed
  (*A batch*). The example guards answer first, in this order, each with
  nothing done: a `Host` not allowed `421`; a stream's query not of its
  form `400`; any other method or path under the prefix `404`, but a
  `GET` of the link's route (below) and the public reads'; a cookie
  without the browser header `403`; a `Content-Type` that is not
  `application/octet-stream` `415`; a body past the route's bound `413`;
  and a stream's opening past the engine end's streams `409`, full. A
  body that is not a record of its route is `400`, and a closing that
  conflicts, or an opening on a stream the engine doesn't hold, `409`
  with no body ([`wire.md`](wire.md)).
- **The printed link's URL** is `<prefix>/v1/sign-in/link?secret=…` on
  the loopback address the application's server listens on, which the
  application's startup prints; where the application gives the mapping
  a link page (below), it is the same link at that page,
  `<page>?secret=…`, the route's form still taken. A `GET` of the
  route's form, a browser's opening the link, spends nothing and draws
  nothing, since any other site can make a person's browser send a
  `GET`: the engine end leaves it to the application's page, which the
  server answers there, with `Referrer-Policy: no-referrer`; the shell
  takes the secret out of the address and `POST`s it, with the browser
  header, which signs in. A native client sends the secret by the same
  `POST`. An asked link's URL ([`sign-in.md`](sign-in.md)) is the same,
  with its secret, on the address its client reaches the engine at: the
  mapping's client end makes it, byte for byte as the engine end makes
  the printed link's, and parses it as it parses the printed link's.
- **The link's page,** where the application gives one: a path of its
  own, outside the prefix, given to the mapping beside the prefix
  (temper's is `/sign-in`). It is the same link in a shorter form,
  `<page>?secret=…` on the same address with the same secret, and
  nothing of the mapping's: a `GET` of it is the application's, as every
  path outside the prefix is, and its server answers its page there,
  with the link route's referrer policy, spending nothing. The secret is
  still spent by the link route's `POST`, as above. The client end takes
  a link in either form, as one link (*Its two ends*), and so does the
  browser's sign-in part. Where the application gives a page, each end
  makes the page's form, the printed link's (the engine end's) and an
  asked link's (the client end's), and where it gives none, the route's;
  the route's form stays taken, and its `GET` left to the application's
  page, so that a link made before still signs in.
  - **Its path:** at most 64 bytes, beginning with `/` and not ending
    with one, holding no `?` or `#`, and neither the prefix nor a path
    under it, whose `GET` the engine end would answer `404` (above); any
    other is refused when the mapping is made.
  - **Its form, exactly:** `http://HOST<page>?secret=SECRET`, HOST the
    numeric address and port the route's form takes, SECRET the 32
    bytes in unpadded base64url with nothing after them, as in the
    route's form. The page's path with no query, another query, a
    second parameter or a fragment is no link; with no page given, the
    page's form is no link.
- **No provider route.** The application's sign-in runs on its own
  routes; after a `Minted`, its server sets the credential's cookie on
  its own answer with the mapping's function for it (*The credential*).
  So do the OpenID provider's ([`openid.md`](openid.md)): its discovery
  document, key set, token and userinfo routes are the application's,
  and only `Authorize`, a client's message, is the mapping's.

## The stream

- **Its opening names the stream it replaces,** when the client knew
  one ([`wire.md`](wire.md)): `replaces=<name>` in the stream's query,
  the name the stream's 16 bytes as 32 lowercase hexadecimal digits;
  with none, no such parameter. Any other query on the route, a second
  parameter, an empty one, a name of other digits or another length
  among them, or a `version` given twice, is `400` with nothing done
  (above). The engine end
  hands the name to the component with the stream's opening,
  `StreamOpen`'s `replaces` ([`wire.md`](wire.md)).
- **Server-sent events,** `text/event-stream`, `Cache-Control: no-store`:
  the hello first; each streamed message one event, whose data is its
  record's bytes in base64; a heartbeat a comment line. No event names
  and no ids: a record says what it is, and a client reopens by its own
  backoffs, never by the event stream's retry.
- **Its version.** The `GET`'s `version` names the version of jig's
  wire the client speaks, the component's `StreamOpen` `version`
  ([`wire.md`](wire.md)). A `GET` of the path with no `version`, as an
  earlier client sends it, names none, and is answered the hello alone
  ([`versions.md`](versions.md)); a `version` that is not a decimal
  `u32` is `400`. Nothing is written before the hello, which waits for
  `me`, so a stream the engine ends before it (signed out, or busy, for
  want of room for its `me`) is answered by status: `401` signed out,
  and a `409` with no body, which the client takes as gone.
- **Paced by its connection.** The engine end says `StreamTaken` once an
  event's bytes are in the connection's send buffer, bounded by the
  mapping's limits; a client that reads slowly fills it, and nothing
  more is handed out until it drains.
- **The client end** reads the body as it comes, a piece at a time;
  skein's server-sent events reader cuts it into events, each decoded
  from base64 into a `Streamed` message. A `401` to its `GET` is the
  stream refused signed out, the engine end's `StreamEnded` signed out
  before the stream opened; a `409` whose body names a bound is the
  stream refused full ([`wire.md`](wire.md)), told to its caller; any
  other status but `200`, the body's end, or a failure, is `StreamGone`.
  A stream its transport let go itself, a browser's hidden tab, is
  `StreamLetGo`, and nothing it read after counts. The full body's
  record is `StreamsFull { bound, size }`, with bound `component` or
  `transport` and size a `u32`; it is read within its fixed encoded
  bound before being told. A missing, malformed or trailing body is
  gone. The full fact stays beside the client's link state while it
  retries, until `me` returns or the sign-in ends.

## The credential

- **As a cookie,** for a browser: set by the engine end on a sign-in's
  answer, which then carries no credential in its body, or by the
  application's server after a `Minted`, through the engine end's
  function that sets the same cookie: `jig-sign-in=<the credential in
  base64url>; Path=<the prefix>; HttpOnly; SameSite=Strict;
  Max-Age=34560000`, and `Secure` on an exchange that came by the
  public name (below), never on one that came by the listener's own
  address (why each: [the browser's map](../browser/README.md)). Its
  life is 400 days, the most a browser keeps (RFC 6265bis caps
  `Max-Age` there), and outlives the sign-in: the engine alone decides
  whether the sign-in it carries is live, and one expired or ended is
  answered signed out, so the browser shows its sign-in page. A renewal
  ([`sign-in.md`](sign-in.md)) sets no cookie: one riding on an
  exchange's reply would be lost with that reply, could set an old
  credential over a newer sign-in's, and can't ride a batch's head,
  which leaves before a renewal answers. A browser used past 400 days
  without signing in again signs in once then. Signing out clears it,
  with `Max-Age=0`. The engine end reads it as each exchange's
  credential, the link's sign-in's among them: a sign-in kept by the
  link answers with no credential, so it sets no cookie, and the
  browser's stays as it was ([`sign-in.md`](sign-in.md)); nor does a
  sign-in refused, not ready, busy or full.
- **The public name,** for an application behind a TLS proxy: its
  HTTPS origin's host, with its port where it is not 443, such as
  `app.example.com`, as a browser sends it in `Host`. The application
  gives it the mapping when it mounts it, beside the prefix, or gives
  none; it is no member of jig's configuration, as the listener is not.
  The `Host` allow-list holds it beside the listener's own addresses,
  and each exchange is decided by its `Host` alone, byte for byte as the
  request sent it, with no case folded and no port normalised: one that
  came by the public name came through the proxy, over TLS, and its
  cookie is `Secure`; one that came by the listener's address came in
  plaintext, and its cookie is not. An exchange that names the public
  name to the loopback listener directly, with no proxy, gets `Secure`
  too, which is harmless: the browser keeps no such cookie over
  plaintext, or never sends it back there. Every answer that sets or
  clears the cookie takes that decision: the engine end's at a sign-in
  and a sign-out, and the application's after a `Minted`, whose function
  takes the decision the engine end reads from the application's own
  exchange.
- **As `Authorization: Bearer`,** everywhere else: the credential in
  base64url, and a service's credential on its sign-in route the same
  way.
- **The browser header,** `Jig-Client: browser`, on every request a
  browser makes under the prefix, the stream's `GET` among them, added
  by the browser's transport: in jig's browser parts, the client's
  adapter. The engine end checks it: an exchange carrying it is a
  browser's, its sign-in answered with the cookie; any other, with the
  credential in its answer's body. A cookie without it is refused
  (above).
- **The credential's carrier, told to the component:** the engine end
  says an exchange is a browser's ([`wire.md`](wire.md)) when its
  credential came by the cookie, which the guard lets through only
  beside the browser header; never when it came as a bearer, with the
  header or without, since a valid bearer is read first. That is what
  reading and deciding an approval admit ([`sign-in.md`](sign-in.md));
  a take's `signed_in` is answered to a browser as a link's is, the
  cookie set and no credential in the body.
- **The exchange's way and source, told to the component**
  ([`wire.md`](wire.md)), beside its carrier, for an approval's kind and
  source ([`sign-in.md`](sign-in.md), browser approval):
  - *its way,* `Via`, public or listener, the `Host` decision above,
    which the cookie's `Secure` takes too;
  - *its source,* an IP address or unknown. One that came by the public
    name has the client's address as the TLS proxy saw it: the last
    element of the last `X-Forwarded-For` field, which the proxy sets,
    overwriting what the client sent, its spaces and tabs trimmed, read
    as an IPv4 address in dotted decimal or an IPv6 address in RFC 4291's
    text, and nothing else; the header missing, or that element
    unreadable (a port, brackets, `unknown`, an obfuscated name, empty),
    is an unknown source. One that came by the listener's own address
    has its connection's peer, the socket's address without its port,
    and an in-process connection none. Every source is canonical, an
    IPv4-mapped IPv6 address read as its IPv4 address
    (`IpAddr::to_canonical`), so that one client is one source either
    way. `X-Forwarded-For` is read for nothing else, and a source is
    never a check.

## Its two ends

- **`jig-client-protocol-http`,** the client end, step code for the host
  and for wasm32: an `Exchange` as a method, a path under the prefix,
  headers (its content type, and the bearer where the client holds a
  credential) and a body, with no browser header, which a browser's
  transport adds (*The credential*); a response's status and body back
  as a `Reply`, or `Lost`; a batch's body cut into its parts as its
  pieces come, each a `Part`, then `Done` or `Lost` (*A batch*);
  `OpenStream` as the stream's `GET`, naming the stream it replaces, its
  body cut into messages (*The stream*). The native shell and the
  reference's browser client host use it; an application's own shell
  may.
- **Its `Mapping`** is the application's: its prefix, and its link page
  where it gives one (*Routes*). `Mapping::new(prefix)` makes one with
  no page and `Mapping::with_page(prefix, page)` one with it, refusing a
  page off the page's rule as `Unmapped::Page`. `printed(mapping, url)`
  takes the printed link's URL in the route's form and, with a page, in
  the page's, the same `Printed { host, secret }` for both.
  `link_url(mapping, host, secret)` makes an asked link's URL in the
  page's form where the mapping has a page,
  `http://HOST<page>?secret=SECRET`, and in the route's where it has
  none, `http://HOST<prefix>/v1/sign-in/link?secret=SECRET`, SECRET in
  unpadded base64url. The native shell (`jig-client-shell-native`) is
  given its application's mapping in its `Settings`, and keeps no prefix
  of its own: its exchanges' paths and every link it reads are that
  mapping's.
- **`jig-protocol-engine-clients-http`,** the engine end, a component on
  skein's HTTP server: each call under its prefix routed to one of the
  component's messages, but a `GET` of the link's route, left to the
  application's page with the referrer policy; its credential read from
  the cookie or the bearer; each `Reply` written as `200` with its
  record; a batch's `Part`s written as they come, each framed, and its
  body ended at `Done`; the stream written as events, `StreamTaken` said
  as their bytes are written. The application's server mounts it at a
  prefix of its listener and hands it the calls under that prefix, each
  call's head with its connection's peer address (*The exchange's way
  and source*), which the server keeps from the connection's accept:
  jig's connection-owning `server` keeps it for the application and
  routes each call with it.
- **Its `Settings`** name that prefix, the public name, and the link
  page where the application gives one, `page: Option<Box<[u8]>>`, the
  same page its clients' `Mapping` is given, under the page's rule,
  which the application keeps (a page off it is the application's bug,
  asserted). The page changes no route the engine end answers: its
  `GET` is the application's. `link_path(settings, secret)` makes the
  printed link's path and query, `<page>?secret=SECRET` with a page and
  `<prefix>/v1/sign-in/link?secret=SECRET` with none, and
  `printed_link(address, path)` puts it on the listener's address,
  `http://HOST:PORT` before it; an application printing at a public
  origin puts the same path on that origin.
- **The engine end's room** is its calls in flight, streams and batches
  among them ([`wire.md`](wire.md), bounds), and it owns that bound
  alone. A batch is one call, held until its body has ended. It holds a
  call from its head until it has handled the call's end, even once the
  server has let the call's connection go: until then the call takes
  room, and nothing tells the server it has let the call go. The
  application asks for its room before it hands the engine end a call.
  It may hold an ordinary call's head under its existing connection
  bound and stall deadline until room is free, without asking for its
  body; the peer's end forgets that head. This lets one page's
  concurrent calls wait for each other. A server choosing to refuse
  instead answers the call itself: `503`, with no body, closing the
  connection, with nothing of the engine end's set aside, which is
  skein's server's busy status at its entrance. jig's `server` refuses
  so, a refused `Host` there answered `421`. The client takes the `503`
  as a lost exchange or a dropped stream. Keyed requests and watches are
  sent again after their backoffs. A read ends unreachable and is not
  resent. A lost sign-out keeps the party signed in and tells the link
  it did not reach the engine; another `SignOut` sends it again. The
  application's server bounds its own connections, never by the engine
  end's room, and a call handed with no room is the application's bug,
  asserted.
- **A peer's end, by the server's choice.** skein's server lets a
  response go on after its peer has ended, once the request is all
  read, and says nothing of that end above. No client of the mapping
  ends its side to read on: jig's client end and a browser end a
  connection only to leave it, and a process's kernel ends it when the
  process exits. jig's connection-owning `server` takes the choice as
  its limits' `peer_end`:
  - `PeerEnd::Connection` ends a connection whose peer ends while a call
    it handed the engine end is unfinished, and tells the engine end the
    call's connection closed, as it does when a connection fails. The
    engine end takes that as the call's end and tells the component: a
    stream's as its connection's end, `StreamGone`, and an exchange's or
    a public read's whose reply it has not had, `ExchangeGone`
    ([`wire.md`](wire.md)). "Until the engine sees the stream's
    connection end" is then the moment the peer's end is read. temper's
    servers take it.
  - `PeerEnd::Call` leaves the connection to skein's server: a request
    all read goes on to its response, the engine end hears nothing of
    that end, a stream's end is seen at a failed write or at the stall,
    and an exchange left unanswered says `ExchangeGone` only at the
    stall. jig's test service takes it.
- **Example guards,** in the engine end, which an application uses,
  wraps, or replaces with its own: a `Host` allow-list; the browser's
  required header and the POSTs' content type, which force a preflight,
  with no CORS; the cookie's attributes; a referrer policy on the
  printed link's route. What each stops, and jig's attack stories an
  application may run against its own server, are the browser's
  ([its map](../browser/README.md)). A page's policy (its content
  security policy, its frames) is the application's page's.

## Public reads

- **A `GET`, its read in its path:**
  `<prefix>/v1/public/<owner>/<layout>/<kind>[/<id>[/<id>]]`: the
  owner's number (0 for jig, and one more than its family's number for
  an application's) and the public kind, each a decimal number with no
  sign and no leading zero, within its field's type; the reader's layout
  of the owner's public records, exactly 64 lowercase hexadecimal digits
  ([`versions.md`](versions.md)); then the kind's public identifiers
  ([`public-reads.md`](public-reads.md)), each exactly 16 lowercase
  hexadecimal digits. No query, no trailing slash, no empty, dot or
  percent-encoded segment. One document has one address, so a proxy
  keeps one copy of it. Any other path under `<prefix>/v1/public/`, and
  any method there but `GET`, a preflight's `OPTIONS` among them, is
  `404` with `Cache-Control: no-store`.
- **No credential is read.** The engine end reads no cookie and no
  bearer on these routes, and hands the component no credential, so the
  answer is the same for every visitor, signed in or not, and varies on
  nothing the request carries but its path. The guard that stands is
  the `Host` allow-list, checked first, a refused `Host` answered `421`;
  a public read changes nothing, as the printed link's `GET` does not,
  so it needs neither the browser header nor a content type. No guard
  of another route is relaxed.
- **Its answers,** each with a fixed set of headers and no others:
  - *the document:* `200`, `application/octet-stream`, its record, and
    `Cache-Control: public, max-age=<rest>, must-revalidate`, where the
    rest is the deployment's `max-age` less the whole seconds, rounded
    up, since the decision that made the answer, and never less than
    zero;
  - *unknown:* `404`, no body, with `Cache-Control: public,
    max-age=<the deployment's max-age>, must-revalidate`, so a private
    project and one never made cost a proxy alike;
  - *busy:* `503`, no body, `Cache-Control: no-store` and `Retry-After`
    of one second; nothing waits;
  - *a version not served:* `200` with its record, as every version
    reads it ([`versions.md`](versions.md)), and `Cache-Control:
    no-store`.

  Every answer, a malformed path's and a guard's among them, carries
  `X-Content-Type-Options: nosniff`, and none sets a cookie or carries
  `Vary`, `ETag`, `Last-Modified`, `Age` or any `Access-Control-`
  header. No answer allows stale serving: no `stale-while-revalidate`,
  no `stale-if-error`. The engine end gives these and no others; the
  application's server adds its page's policy to every answer of its
  origin's, these among them, as it would any other: the same fields on
  every answer, varying on nothing the request carries, and its
  `Cross-Origin-Resource-Policy: same-origin` keeps another origin's
  page from loading the document at all.
- **A room of its own in the engine end:** public calls in flight,
  apart from its other calls (*Its two ends*) and within the
  component's public room; a public call that finds none is `503` as
  busy, the call's head read and nothing more. The application still
  answers it, as *Its two ends* says, but with the response the engine
  end gives for its head, a pure answer that sets nothing aside: the
  `Host` allow-list first, then the busy answer above, so a refused
  `Host` is refused alike whether the room is full or not. A call to
  another route with no credential is answered signed out by the
  component with no engine work ([`public-reads.md`](public-reads.md)).
  The application's server bounds its connections, as *Its two ends*
  says; a proxy in front holds few of them.
- **No CORS:** a page of another origin may send it, as any site may
  send a `GET`, and cannot read the answer; neither end grants any
  origin, on a document, an error or a preflight.
- **The `max-age`** is the deployment's, `clients.public.max_age`, a
  few seconds, at most jig's bound of 60. With `must-revalidate` and no
  stale serving, a cache that keeps the age it adds (`Age`) serves a
  copy no longer than the rest it was given, so a project made private
  stops being served everywhere within the `max-age` of the decision
  that made the last answer; what was already downloaded is not
  withdrawn.
- **The client end** sends it as a `Call` with the method `GET`, no
  bearer and no body, and takes back the status, the body and the
  freshness left: the `Cache-Control`'s `max-age` less the `Age` a
  cache added. A `503` is busy, a `404` unknown.

## A batch

Many of jig's messages in one exchange, each answered as it is ready
([`wire.md`](wire.md)).

- **Its body** is a `Batch` record: its members, at most 64, in the
  order the client asked for them, each a read, a watch's opening or a
  watch's closing as the record its own route takes. Its bytes are
  bounded as every POST's are, by the route's bound: past it, `413`. A
  body that is no `Batch` record, one of more than 64 members among
  them, is the component's not a record, `400`. Either is the whole
  batch's answer, with nothing done, which its client takes as lost.
- **Its answer** is `200`, `application/octet-stream`, `Cache-Control:
  no-store`, a body of frames: each a length, four bytes big-endian,
  then that many bytes, one `BatchReply` record, naming its member by
  its place in the batch, from 0, and holding the record that member's
  own route would answer, or none where its route would answer `400` or
  `409`. One frame per member, in the order the component hands their
  replies out ([`wire.md`](wire.md)), and the body ends after the last.
- **Written as they come.** The engine end opens the answer at the
  first part and writes each frame as the connection takes it, as the
  stream's events are: one slow member holds back no frame of another's.
  It holds at most 64 frames unwritten, a batch's members, since each
  member is answered once, and ends the body once the component has said
  `Done` and every frame is written.
- **One call, one exchange.** A batch is one call of the engine end's
  room, held until its body has ended or its connection has, as any
  call is, and one exchange of the component's ([`wire.md`](wire.md),
  bounds). A batch whose connection ends before the component's `Done`
  was handled says `ExchangeGone`, as any exchange whose reply was owed.
- **The client end** reads the body a piece at a time, as the stream's,
  and cuts each frame out as its last byte comes, handing its record at
  once as a `Part { exchange, message }`: so a member answered early
  reaches its caller early. A body that ends on a frame's boundary is
  `Done`. A status other than `200`, a frame longer than the client
  end's bound on a record, a body that ends inside a frame, or a
  failure, is `Lost`, after the parts that came whole. The client end
  reads no record: which member a part answers is the link's
  ([`wire.md`](wire.md)).
- **The shells give the body in pieces:** the native shell hands each
  piece of a batch's body to the client end as it arrives; the
  browser's shell through skein's fetch reading the exchange's body in
  pieces, each read on after the step, as the stream is.
