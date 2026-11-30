# A world in a browser

Provisional, 2026-10-26. skein's kit for running an application's
simulated world whole in a visitor's browser, with nothing installed and
no server: the world in a Web Worker, stepped in slices paced by the
browser's clock; the application's browser shell on the page, its
transport carried to the world over a bridge; a visitor in the world
speaking HTTP to the application's listener; and a session log that
replays a visit natively. The world is testing/world.md's; the page's parts are
ui/web/README.md's, the worker's platform among them (`ui/web/README.md`, section 15). temper's
playground is the first user (temper's `docs/design/playground.md`).

## 1. In one page

- **Two modules, one origin, static files.** The page runs the
  application's browser shell on skein's parts as it ships, but for its
  platform; a Web Worker runs the application's world as a second
  module. No threads and no shared memory, so the page needs no
  cross-origin isolation. Two modules, because the world then steps
  without holding the page's turns, and a reset is the worker ended and
  started again.
- **The bridge carries the transport's plain data,** one message per
  item, as `skein-ui-web`'s fetch takes and gives it: exchanges, the
  stream opened, read on and closed, abandons; their answers, the
  stream's pieces and end; the lines the world prints; and the world's
  clock with each message (section 5). On the page it is a `Platform`,
  the worker's (ui/web/README.md, 15), so an application's shell changes the
  type of its platform and nothing else.
- **The visitor is a program of the world:** for each exchange, and for
  the stream, it opens a simulated connection to the application's
  listener and speaks HTTP with skein's client, sending the Host the
  application names and the cookies its jar keeps, as a browser does.
  The page never holds a credential (section 4).
- **Stepped in slices, paced by the browser:** the worker's loop steps
  the world while it is busy, up to a slice's budget, and moves its
  clock toward the browser's elapsed time times the speed, 0 while
  paused; idle with nothing due, the worker sleeps until the next due
  instant or the next message (section 3).
- **One clock:** the page's platform gives the application the world's
  clock, never back, and moving between the world's reports only while
  the world waits idle (ui/web/README.md, 15).
- **Reproducible:** each input enters the world between steps, stamped
  with its step and its instant; the page keeps the session's log, and
  the harness replays a log natively as a test (section 6).
- **Fail-stop, no reload:** a panic in either module ends the visit; the
  page says so and offers the log (section 7).
- **One bundle:** skein's bundler puts the worker's module and its glue
  beside the page's, under one digest directory and one policy (section
  7).

## 2. In skein

| Crate | Where | Holds |
|---|---|---|
| `skein-playground` | `crates/` | the visitor, the slices' loop over a world, the session log's replay feed; on wasm32, the worker's parts: its messages in, its timer and its posts |
| `skein-ui-web` | `crates/` | gains the bridge's messages and the session log's format and keeping, portable, and the worker's platform for the page (ui/web/README.md, 15) |
| `skein-ui-bundle` | `crates/` | gains a bundle's worker module (section 7) |

- **`skein-playground` depends on** lib, io, http, the simulated world
  (testing/world.md) and `skein-ui-web`'s portable half for the bridge's
  messages; on wasm32, the glue. It is ordinary Rust, as a shell is
  (programming-model.md, 10.2), and builds natively, where the harness
  replays a log, and for wasm32, where a worker runs it.
- **The application's own:** its world's composition, its documents,
  its worker's start (the module's entry, which makes its world and
  hands it to the loop) and the page's frame, the controls around its
  client. skein ships the parts; it holds no application.

## 3. The slices

The worker's loop, `skein-playground`'s, over a world (testing/world.md) whose
processes include the visitor:

```
on a message from the page:
  pace (speed, pause): kept; the timer set again
  an input for the visitor: queued
on the timer, or after a message:
  each queued input enters the visitor, stamped (step, instant); the page is told
  while the world is busy and the slice's budget lasts: a step
  idle: target ← the clock + browser time since the last slice × speed
    the next due instant at or before the target: the clock moved to it, then steps
    otherwise: the clock moved to the target, alone (testing/world.md, 4)
  the visitor's outputs and the lines printed, posted, each with the clock
  the timer: busy, at once, whatever the speed; idle, the browser instant
    at which the next due instant comes at this speed, and none while
    paused or with nothing due
```

- **A slice's budget is steps,** so its work is bounded and a page's
  message waits at most one slice. Its size is the application's, and
  its browser tier measures a slice's latency against its bar.
- **No catch-up.** Time the world could not keep up with is dropped: the
  world runs slower than asked, and never jumps past what it did not
  step.
- **Paused, it is still:** speed 0 moves no clock, but a busy world
  still steps, and inputs still enter and are answered at the paused
  instant, so a paused world still answers what does not wait on time.
- **The pace changes when, never what** (testing/world.md, 4): a world moved in
  pieces is the world moved at once, so the log ignores the pace.
- **No verdicts:** no step cap and no idle failure (testing/world.md, 6). A world
  that settles, every process ended, has nothing more to step, and the
  page says the world stopped.

## 4. The visitor

- **A `Host` of the world,** a step machine over skein's HTTP client on
  io's sockets, which an application's composition hosts as one of its
  processes. Its inputs come from the loop between steps (testing/world.md, 5);
  its outputs go back to the loop after each slice.
- **Its inputs** are fetch's (ui/web/effects.md, section 1): an exchange (its
  id, a path, the method, headers and body, a bound on its answer's
  body); an abandon of one; the stream opened (a path, its headers, a
  bound on a piece), read on, or closed.
- **An exchange** is a connection of its own to the listener, one
  request, its answer read up to the exchange's bound and past it
  failed, then the connection closed; abandoned, the connection is
  closed and nothing is reported. **The stream** is one connection, its
  body read one piece per read-on, each at most the piece's bound, so
  the page paces it as fetch does. A refused connection or a reset is
  the exchange failed, or the stream ended.
- **What it adds, as a same-origin fetch would:** the Host the
  application names, its deployment's address for its clients'
  listener, and an `Origin` of the same; each cookie its jar holds whose
  path the request's is under.
- **The jar** keeps the cookies the answers set, by name, with their
  path and their expiry against the world's wall, and drops one cleared
  (`Max-Age=0`) or expired. It holds a few, the application's bound, and
  refuses one past it, as a full jar. The page never sees a cookie, so
  an HTTP-only one keeps its promise.
- **Its outputs** are fetch's reports: an exchange answered (its status
  and body) or failed, the stream opened, refused, a piece, its end.
- **Bounded:** the exchanges in flight, the page's fetch bound; one
  stream; the jar; bodies by their bounds. Its worst case is its own
  (programming-model.md, 6).
- **Fetch's reports by construction:** the visitor keeps its exchanges
  and its stream in `skein-ui-web`'s fetch bookkeeping, the pure half
  the browser's fetch keeps (ui/web/effects.md, 1), so a refusal past the
  bound in flight, a body past its bound, an abandon and the stream's
  pieces are reported as a browser's are: the first piece as it comes,
  each further one after a read-on.
- **The headers, as a browser's same-origin fetch sends them:** the
  application's own, then `Host`, then `Origin: http://<host>` on every
  method but GET and HEAD, then one `Cookie` joining the jar's cookies
  whose path the request's is under (RFC 6265, 5.1.4's path-match), in
  the order they were set.
- **What the jar reads of a `Set-Cookie`:** its name and value, its
  `Path` (absent, the request path's directory, RFC 6265, 5.1.4) and
  its `Max-Age`, counted from the answer's wall. `Expires` is not read,
  so a cookie set with it alone lasts the visit; `HttpOnly`, `Secure`,
  `SameSite` and `Domain` are not read: every request is the origin's
  own and the page sees no cookie. A cookie of one name replaces the
  one it holds; one past the jar's bound of cookies or of a cookie's
  bytes is refused, and its answer is reported as any other.
- **A tab,** `tab::Tab`, another `Host` of the world, for a page that
  opens one and points it at an address, as a sign-in does (temper's
  `client/journey-walks-world.md`, 1.5): given an absolute
  `http://` address, a `GET` on a connection of its own, its `Host` the
  address's authority, with no cookie and no `Origin`, as a new tab
  whose opener was cut sends it; a redirect, 301, 302, 303, 307 or 308,
  followed to its `Location`, resolved against the address it answered,
  at most 8; the last answer kept, `tab::Shown`, its address, status and
  body up to the application's bound. A refused connection, a reset, an
  answer past its bound or a ninth redirect ends the visit, kept as its
  last answer, failed. Pointed again, it abandons a visit under way and
  starts the new one; closed, it abandons it. The page never reads what
  the tab holds; its tests and its walker do.

## 5. The bridge

- **Messages, the page's:** a visit's start (the application's story,
  and the seed and the start the page drew: section 6); an exchange; an
  abandon; the stream opened, read on, closed; and the pace, a speed
  with 0 for paused.
- **Messages, the world's:** a fetch report; a line a process printed,
  with its stream (standard output or error) and its process's name;
  an input's stamp; and the world's clock, its step, monotonic instant
  and wall, whether it waits idle and its next due instant, the
  worker's memory (its module's linear memory, which only grows, so its
  last size is its high water) and its last slice's duration in browser
  time, with each of them and after each slice; the world stopped; and
  the world failed, with its panic's words. Natively, the memory and
  the duration read 0. The page keeps the high water of each, so the
  world says how big and how quick it is, which the application may
  show and its browser tier reads as a person does (section 8).
- **The worker says it is ready:** once its module has started and its
  handler is in, it posts one empty message, no encoded message at all,
  and the page holds everything it would send until it hears it, since
  a message posted before the handler is lost.
- **Plain data, encoded as bytes,** one message per `postMessage`, its
  buffer transferred. Both modules come from one bundle (section 7), so
  the encoding has no version and no negotiation: a page and a worker of
  different builds cannot meet.
- **Its types are `skein-ui-web`'s,** in its portable half (the
  exchange, the stream's duty, the fetch report), so the page and the
  worker share them and both build natively for their tests.
- **Natively, the bridge is in memory:** `skein-playground` gives a
  `Platform` that hands the transport's duties to the slices' loop in
  the same thread, as the same messages, and raises the loop's reports
  as the worker's platform does. So an application's test drives its
  client's host, built natively, against its world, through the
  visitor, as its page does in a browser, with no worker and no
  browser.
- **A speed in thousandths:** the world's nanoseconds per browser
  nanosecond, times 1000, a whole number: 1000 is 1×, 0 is paused. The
  world's arithmetic has no floating point, and the frame's speeds
  (½×, 1×, 10×) are all whole thousandths. A world starts at 1×.
- **A slice's posts, in order:** the stamps of the inputs it entered,
  as they entered; then the fetch reports and the lines it took after
  its steps, each stream in its order; then the world stopped, when it
  settled; and the world's clock last. The worker runs a slice at once
  after each message, and the clock closes each slice's posts, so
  what the page heard before a clock is all the world said up to that
  clock's step (6.1).

Each encoded bridge variant starts with a tag byte, so none is the empty
ready message. Integers are fixed-width little-endian; each byte string
and list starts with its u32 length. Decoding refuses short input,
trailing bytes, an unknown tag or a length past the input, and allocates
no more than the input's length. Encoding then decoding gives the same
message back. This is the build's unversioned bridge, separate from the
session log's versioned text (decided 2026-11-03).

## 6. The session log

- **The world is a function of** its build, its seed, its start (the
  wall at its start) and each input with its stamp, its step and its
  instant (testing/world.md, 5). The page draws the seed and reads the wall at
  a visit's start and gives both to the worker in the start message.
- **The page keeps the log,** in its memory, not the worker's, so a
  worker's panic leaves it whole: each input it sent, with the stamp the
  worker answered, and a digest of what the world said between two
  inputs: its fetch reports in their order, the lines it printed in
  theirs, folded apart, and its stop, the three hashed together; never
  its clock, whose messages depend on the pace. A slice enters its
  inputs before it steps and posts after, so what the page folds
  between two stamps is what the world made between their steps,
  whatever the slices; but how a slice interleaves reports and lines
  depends on where it ends, so their interleaving is not checked, only
  each stream's order. Bounded, the application's
  parameter: past it, the log stops and says it was cut, and a replay
  runs to the cut.
- **Offered as a file** on a failure, or by a key the page's frame
  gives: never sent anywhere. Offered while the visit runs, it is a
  snapshot: its end is what its last digest proves, and a replay runs
  to that point and stops there, with no teardown of its own to check.
- **Its format,** a stored one: a first line naming the format and its
  version, the bundle's digest, the seed and the start; then a line per
  input, its stamp, the input, and the digest of what the world said
  since the one before, each input in a text form of its own (its
  fields; bodies in base64, runtime/lib-bytes.md, 1.1), never the bridge's unversioned
  encoding, so the stored format stands alone. A log of another format
  version is refused, naming it. The build it names is the bundle's,
  which a native replay has not: a replay of another build goes on, the
  digests deciding, and a failure names the build the log came from.
- **Replayed natively,** a test: the harness's run's steps (testing/world.md,
  3), in skein-playground's loop (6.2), over the application's
  composition built from the same documents, the
  log's seed and start, each input entering at its stamp, and each
  digest checked against what the replayed world posted. The first
  that differs fails the replay at that input. The application's
  referee runs as in any world, so a bug a visitor met is in the lowest
  world from the start.
- **Another build's slots:** a native replay of a bundle's log runs
  another build, whose slots are larger: a wasm32 bundle's pointers and
  lengths take 4 bytes, a native build's 8. A bound that counts what it
  holds by its slots' size (`size_of`) holds more on wasm32 than
  natively, so a world whose content reaches such a bound on one build
  and not the other says otherwise in its replay: a page cut at another
  row, an answer refused on one build alone. An application whose logs
  are replayed natively keeps its stories below each such bound on a
  64-bit build, where the count is the larger, so both builds decide
  alike; a replay that differs at such a bound is that finding
  (decided 2026-11-09).
- **What changes a log:** a change that makes a kept log's replay
  differ is a new log, recorded again, or a finding (temper's
  `docs/design/playground.md`, testing).

Each stamp keeps the oldest input the page sent that has no stamp yet.
A stamp with no input waiting breaks the contract and panics. Before the
first clock or kept stamp, a snapshot ends at the start, step 0 and
instant 0, with the digest of nothing. Thereafter its end is the last
moment the page heard, a clock's or a kept stamp's, with what was said
from the last input up to it: after a clock, the clock's step and
instant and what was said through it (decided 2026-11-03); after a
stamp, the stamp's own step and instant and the digest of nothing,
since what was said before it is in the stamp's own line. The page
hears a slice's posts one message at a time, and a person may take the
snapshot between any two of them: one taken after a slice's stamps and
before its clock ends at its last input, where its replay checks it,
never at the clock before (decided 2026-11-26, after a browser walk's
log on a slow machine ended at the clock before its last input and its
replay found the digest of nothing there). Turned down: holding back
the inputs stamped after the last clock, which drops from a failure's
log the inputs that led to it; and posting a slice as one message,
which reshapes the bridge (section 5) to fix what the log alone keeps.
Neither the text nor its reading changes, so the format keeps its
version.

### 6.1 The log's text, version 1

Lines of printable ASCII, each ending in a newline; fields apart by one
space, in the order given, `name=value`; numbers in decimal with no
leading zero; bytes in base64 (runtime/lib-bytes.md, 1.1), the standard alphabet with
padding, the empty bytes as nothing; a digest as 64 lowercase hex
digits. Anything else refuses the log, naming its line.

```
skein-playground-log 1 build=<build> seed=<u64> start=<wall ns>
input step=<u64> instant=<ns> said=<digest> <input>
...
end step=<u64> instant=<ns> said=<digest>       or: cut
```

- **The first line:** the format's name and its version; the build,
  the bundle's digest directory's name, or `-` for a log kept natively;
  the seed; the start, the wall at the visit's start in nanoseconds.
  A version other than 1 is refused, naming it.
- **An input's line:** its stamp, the digest of what the world said
  since the input before (since the start, for the first), and the
  input:
  - `exchange id=<u32> method=<bytes> path=<bytes> bound=<u32>
    body=<bytes>`, then ` header=<name bytes>:<value bytes>` for each
    header, in order;
  - `abandon id=<u32>`;
  - `open path=<bytes> bound=<u32>`, then its headers as an
    exchange's;
  - `close`; `read-on`.
- **The last line:** `end`, the last moment the page heard, a clock's
  or a kept stamp's (section 6), and the digest of what the world said
  from the last input up to it, so a replay runs to that moment and
  checks it; or
  `cut`, when the log reached its bound: the inputs past it were not
  kept, and a replay runs to the last input kept.
- **What the world said, as a digest:** SHA-256 over 65 bytes, the
  SHA-256 of its fetch reports' lines, the SHA-256 of its printed
  lines' lines, and a byte, 1 when the world stopped and 0 otherwise.
  Each line ends in a newline; a report's: `answered id=<u32>
  status=<u16> body=<bytes>`, `failed id=<u32>`, `opened`,
  `refused status=<u16>`, `piece bytes=<bytes>`, `ended`, `let-go`;
  a printed line's: `output` or `error`, then
  `process=<bytes> line=<bytes>`.
  The texts are the log's own, under its version, never the bridge's
  encoding, so a kept log's digests stand while the bridge changes.

### 6.2 The replay's loop

- **skein-playground's, the harness's run's steps without its
  verdicts:** a product crate names no harness (testing/world.md, 2), and the
  harness's run ends only on a settled world, which a visit's never
  is. The replay steps the world as the slices do, stepping while it
  is busy and once at each due instant the clock is moved to, so its
  step count at each moment is the browser's; idle, it moves the
  clock to the next due instant, or short of it to the next stamp's
  instant or the end's. Each input enters when the world's step count
  reaches its stamp's, at its instant; what the world said since the
  input before, its visitor's reports, its lines and its stop, is
  folded as the page folds it and checked against the entry's digest.
  Replay formats each output's canonical text once: it folds the whole
  line, then keeps the diagnostic prefix from that same text.
- **The application's referee** observes each turn through the world's
  `Turns`, as in the harness's run, and the harness's heap meter may
  measure it; at the log's end the world is handed back unsettled, as
  it was, with no teardown to check.
- **A difference** fails the replay at its line: a stamp's step reached
  at another instant, or its instant passed before its step, or a
  digest that differs; the failure names the build the log came from.
- **What a difference says,** so one met once shows its cause without
  another run: the line's input, in the log's text (6.1), none on the
  last line; and for a digest, the log's and the replay's, and the
  replay's last lines before it, at most 8, oldest first. Those lines
  are each input it entered, `input step=<u64> instant=<ns> <input>`,
  each report and printed line it folded, and `stopped` when it folded
  the stop, each in the log's text without its newline; a line past
  200 bytes is cut to its first 200 and `...` (decided 2026-11-09).

## 7. The page, the worker and the bundle

- **The worker's module** is the application's world built for
  `wasm32-unknown-unknown`, with its glue: its start makes the world from
  the start message's story, seed and start, then runs the slices. Its
  parts, `skein-playground`'s on wasm32: the worker's messages in, as
  reports to its loop; one timer; its posts.
- **The bundle** gains a worker module: the bundler takes it beside the
  page's module and writes its glue and its module into the same digest
  directory, so the page starts it by its address under the directory
  (`new Worker(…, {type: "module"})`). The page's policy adds
  `worker-src 'self'`, and nothing is fetched after the load: the
  documents the world needs are in its module.
- **The worker's files,** beside the page's (ui/web/bundle.md, 2): its
  starter `boot-worker.js`, two statements, `import init from
  "./<worker>.js"; init();`, as the page's starter is; its glue
  `<worker>.js` and its module `<worker>_bg.wasm`, `<worker>` the name
  the application gives it; and the modules its glue imports, in
  `snippets/` with the page's, one the page's glue holds at the same
  path with the same bytes kept once. A worker named as the page's
  module, or a snippet at a path the page's holds with other bytes,
  refuses the bundle, naming it. The page finds the worker's starter in
  the digest directory, as the parts find the directory (ui/web/bundle.md,
  3).
- **A panic is fail-stop:** the worker's hook posts its words before the
  module traps; the page's hook stops both. The page then says the
  playground failed, offers the log and a start over, and never reloads
  by itself, as skein's restart part would (ui/web/README.md, 4): a new visit
  is a new world, and the log is the evidence.
- **A reload, a reset or a new story** ends the worker and starts a
  fresh one: nothing is saved.

## 8. Testing

- **The visitor,** in `tests/playground` (skein-playground-world): a
  simulated world of the visitor and skein's HTTP server, scripted:
  every exchange answered, refused past its bound, failed on a refused
  connection, abandoned; the stream read one piece per read-on; the
  jar set, sent under its path, cleared and expired; the Host and
  `Origin`; its worst case against the counting allocator.
- **The slices:** a world paced at speeds and pauses drawn from the seed
  ends as the same world run whole; an input entered at a stamp replays
  at it; a paused world answers an input at its paused instant.
- **The log:** written and read back; refused for another format or
  version; a replay of another build goes on, the digests deciding
  (section 6); a replay that differs fails at its first input, naming
  the build the log came from; a snapshot taken after any message the
  page heard, a slice's stamps and its clock apart, replays exactly,
  at paces and budgets drawn from the seed.
- **The worker's platform:** its pure half (the clock, the timer in the
  world's time, the messages' encoding) in `skein-ui-web`'s step tests.
- **In a browser:** the application's browser tier walks its playground
  in Chromium, reading the world's memory and slices from what the page
  shows, since the browser kit reaches no worker (temper's
  `docs/design/playground.md`, 9); skein's own example in a playground
  waits (section 9).
- **For the portable target:** clippy over `skein-playground` for
  wasm32 in the gate (testing/README.md, 10).

## 9. Open questions

- **skein's own example in a playground,** so that the bridge's page
  half is proved in skein's browser tier before an application's:
  waits for a second application, or for a bug that shows only there.
- **Saving across a reload:** later, the application's.
