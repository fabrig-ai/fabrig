# The browser's layer

## Purpose

What jig gives an application's browser client, and where it stops. The
application owns its server, its URL space, its page, its bundle and its
browser shell; jig gives the default HTTP mapping's browser end, the
printed link's sign-in and jig's look over skein's browser parts, the
cookie and example guards in the mapping's engine end, stories in its
test kit, and jig's test application's shell and server to copy. It
serves application writers, temper's web client first, and the people
who use their pages.

## Ideas

- **The application's origin:** its server serves its page and bundle by
  skein's serving rules, its own routes and its page's policy, and mounts
  jig's mapping at a prefix of its own. jig reserves no path; under the
  prefix, a GET of the link route is left to the page.
- **The browser shell,** `<application>-client-shell-web`: its start and
  its loop, the turn, over skein's parts and jig's. It drives its client
  host (its client root holding `jig_client::Client`, its presentation,
  the mapping's client end), stepped as one machine; it orders the
  platform's work and decides nothing.
- **The client's adapter:** a step's transport requests, as
  `jig-client-protocol-http` maps them, made skein's transport's plain
  data (the small store's writes and removals, exchanges for same-origin
  fetch, the stream opened or closed), `Jig-Client: browser` on each;
  fetch's and the store's reports made the host's events. A batch's
  answer is cut into frames as it comes; any other is read whole, within
  its bound.
- **The cookie:** a browser's credential, set and cleared by the engine
  end, HTTP-only; the client is signed in by the transport.
- **The sign-in part:** reads the printed link's secret from the address
  and rewrites it first; shows a service's credential once.
- **jig's look:** the prefix `jig`, its style tokens and region names,
  its picture, the parts' phrases, a restart part, and `jig.css`: jig's
  palette (`--jig-*`, light and dark) and the reference arrangement by
  `data-region`, loaded after `skein-ui.css` and before the
  application's stylesheet.
- **Addresses:** every path is the application's codec's. The reference
  UI's codec prints jig's places at the root, under a prefix, or with
  other segment names.
- **The small store:** the tab's session storage under the application's
  prefix, `jig.` in the reference: the client's records, its stream's
  name, the reference UI's places and drafts.
- **A client per page load:** links and history keep its stream; a
  reload starts a new client, which sends its predecessor's stream gone
  by the name the store kept. A hidden tab's stream is let go after
  skein's delay and resumed when shown.
- **Example guards and stories:** a `Host` allow-list, the browser
  header with no CORS, the cookie's attributes and a referrer policy,
  with the page's policy the fifth; reload and attack stories an
  application's browser tier may run against its own server.

## Invariants

- A step's store writes are kept before its exchanges leave, and a
  navigation leaves only after them: skein's transport holds it, given
  each step whole. A refused write: records not stored, exchanges lost.
- The secret leaves the address before the client host starts; a GET of
  the link route spends nothing.
- No script reads a credential: the cookie is HTTP-only, a browser's
  sign-in answer carries none in its body, and a service's credential
  shown once is never kept.
- An exchange is a browser's only when its credential came by the
  cookie; the cookie without the browser header is refused.
- A guard's refusal reaches nothing of the clients' component; nothing
  turns a guard off.
- Closing a tab warns only while a kept request's record is stored.
- A panic is fail-stop: the page reloads at most three times a minute,
  then says the application failed and keeps the small store.
- jig's crates here forbid `unsafe`; the glue crates are the module's
  only `unsafe`.
- One application per origin: storage, `'self'` and the cookie are per
  origin.

## Edges

- **Reads:** skein's browser parts and bundler
  ([skein's browser map](../../../../../skein/docs/design/ui/web/README.md));
  `jig-client` and the mapping's client end
  ([the client protocol](../client/README.md)); the reference UI and its
  codec ([the client's domain](../../client/domain/README.md)); the
  clients' component behind the engine end ([protocol](../README.md)).
- **Read by:** applications' browser shells, temper's
  ([its web client](../../../../../temper/docs/design/client/web/README.md));
  their servers, which mount the mapping and copy its policy; their
  browser tiers, which run jig's stories.
- **The browser tier:** `tools/tiers/run jig browser`, profile
  `browser-jig`, the bundle built as `tools/tiers/bundles.toml` says
  ([the tiers](../../../../../tools/tiers/README.md)). jig's gate builds the
  client's crates for wasm32 with clippy.

## Decisions

- No page, bundle or path of jig's: the origin is the application's;
  jig gives parts and an example, not a server that reserves paths.
- The credential in an HTTP-only cookie, not the page: no script reaches
  it. A page holding a bearer takes on what HTTP-only kept.
- Guards as example code in the transport, with no switch: they protect
  the transport's credential, so they are its owner's to use, wrap or
  replace.
- Approvals under the cookie alone: a program holding the person's
  bearer could otherwise approve a client of its own.
- Invariants held by parts, not by documented order or types: a part
  that holds its invariant asks nothing of the loop.
- Stories checked, never mandated: an application with its own
  transport or sign-in runs them if they suit.
- The browser tier keeps what only a browser shows (reloads, origin and
  framing rules, the bundle booting from the printed link); `Host`
  admission, the header refusal, the policy's fields and the words are
  lower tiers'.
- The `web` release profile (size, fat LTO, abort, overflow checks); the
  tier's module builds with the dev profile, as code under test.

## In the code

- `jig-client-shell-web`: `adapter` (`Asked`, `Heard`, `Exchanges`,
  `requests`), `sign_in` (`take`, `show_once`), `look` (`NAMES`,
  `PICTURES`, `phrases`, `restart`), `jig.css`.
- `jig-protocol-engine-clients-http`: `guards`, `credential`'s `cookie`
  and `cleared`, `claims`, `link_page`, `server::policy`, `bundle`.
- `jig-client-view`'s `address`: `Codec`, `REFERENCE`.
- `jig-client-test-shell-web`, the reference shell to copy, and
  `jig-test-service`'s `server`, the reference server.
- `jig-client-fake-person-browser`: `stories`, `attacks`; the tier,
  `jig/tests/client-browser`.

## Contracts

- [`serving.md`](serving.md): what the application's server serves, the
  page's policy, the example guards, and where jig's promise stops.
- [`sign-in.md`](sign-in.md): the cookie, the browser header, the
  printed link and the credential shown once.

## Open questions

- What was asked and isn't built, and the questions left:
  [`unbuilt.md`](unbuilt.md).
