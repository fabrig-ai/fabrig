# A tab shown again: the goal's contracts

The Rust names the changes of the goal "A tab looked at again draws at
once" share where skein's hidden tab, jig's link and temper's shell
meet, binding until the goal lands, when this document goes. The design
they build is skein's `ui/web/effects.md`, section 1 and
`ui/web/README.md`, 4.1 and 4.2; jig's `client/domain/client/watches.md`,
2, `protocol/client/wire.md`, 2.3, `protocol/client/default-http.md`, 2
and `protocol/browser/README.md`, section 10; `shell.md`, 1 and
`../pages/work.md`, 1, *Its budget*, *Shown again*. No lasting document
cites this one.

## 1. skein's browser part

In `skein-ui-web`:

- **`fetch::Report::StreamLetGo`,** a unit variant beside `StreamEnded`:
  the stream the hidden tab let go, raised in place of `StreamEnded` for
  that closing alone. An application's own `StreamDuty::Close`, a
  replaced opening and every failure still report `StreamEnded`. Every
  exhaustive match on `fetch::Report` takes it: the worker bridge's codec
  and the text log carry it as they carry `StreamEnded`; jig's
  `jig_client_shell_web::adapter::read_on_exchange` gives it `None`, and
  `jig_client_shell_web::adapter::fetched` maps it to
  `Heard::StreamEnded` until section 3's change maps it to
  `Heard::StreamLetGo`.
- **`hidden::Report`:** `pub enum Report { Hidden, Shown }`, deriving
  `Clone, Copy, Debug, PartialEq, Eq`: a change of the tab's visibility.
- **`platform::Browser::with_visibility(self, wrap: fn(hidden::Report) -> R) -> Self`,**
  on wasm32, beside `with_loopback_navigation`: from the call on, the
  hidden tab part raises each change of the tab's visibility in the
  inbox the platform's fetch was made with, wrapped by `wrap`; a page
  hidden at the call raises `Hidden` once. A platform made without it
  raises neither, and its application draws as before.
- **Kept or let go:** the hidden tab part keeps the stream where the
  page's load names HTTP/2 or later, and lets it go after its delay
  otherwise (skein's `ui/web/effects.md`, section 1); the decision is
  skein's alone and crosses no change.

## 2. jig's link

In `jig-client`, `jig-client-protocol-link` and `jig-client-protocol-http`:

- **`jig_client::Event::StreamLetGo` and `jig_client::Event::StreamResume`,**
  unit variants among the events from the transport, beside
  `StreamGone` (jig's `client/domain/client/vocabulary.md`, 1): the link
  rests, then resumes (jig's `client/domain/client/watches.md`, 2). The
  link's own input event takes the two as it takes `StreamGone`.
- **`jig_client_protocol_http::Heard::StreamLetGo`,** a unit variant of
  the link's `Heard`, which `jig-client-protocol-http` re-exports, beside
  `StreamGone`; a host maps it to `jig_client::Event::StreamLetGo` as it
  maps `StreamGone` to `jig_client::Event::StreamGone`.
- **`jig_client_protocol_http::Stream::let_go(&mut self, out: &mut Queue<Heard>)`,**
  beside `Stream::ended`: on an active stream, ends it as `ended` does,
  with no refusal read, and pushes `Heard::StreamLetGo`; on one already
  ended, nothing. A piece after it is dropped, as after `ended`.
- `StreamResume` has no `Heard` of its own: a host steps the client with
  `jig_client::Event::StreamResume` itself, at the tab shown.
- Every exhaustive match the new variants reach, in jig's tree and
  temper's (the native shell's `Connections::hear`, temper's hosts and
  test kits), takes them: a native host never hears either, and passes
  each on as its neighbours are passed.

## 3. The browser's glue

- **`jig_client_shell_web::adapter::Heard::StreamLetGo`,** a unit variant
  beside `StreamEnded`, which `fetched` gives for
  `fetch::Report::StreamLetGo`. A host gives it to the mapping's
  `Stream::let_go`, as it gives `StreamEnded` to `Stream::ended`.
- **A shell's hidden tab:** jig's reference shell,
  `jig-client-test-shell-web`, and temper's, `temper-client-shell-web`,
  each make their browser platform `with_visibility`, wrapping
  `hidden::Report` into a report of their own; at `Shown` their host
  steps the client with `jig_client::Event::StreamResume`; their turn
  draws nothing while hidden and draws at the turn that takes `Shown`.
  temper's journey records carry the new adapter report as they carry
  `StreamEnded`.
