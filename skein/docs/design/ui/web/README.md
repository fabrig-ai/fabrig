# The browser parts

## Purpose

skein's parts for an application in a browser: `skein-ui-web` shows a
skein-ui tree as elements and carries the platform's work,
`skein-ui-bundle` packs the module into a bundle any server can serve,
and `skein-playground` runs an application's simulated world in the
same tab, for a visitor with nothing installed. They serve an
application's browser shell (temper's web client and playground,
skein's UI example) and its tests. What was designed and isn't built is
in [`unbuilt.md`](unbuilt.md).

## Ideas

- **A toolkit, not a framework:** each part is ordinary Rust, usable
  alone, taking and giving plain data; none runs a loop or holds an
  application. A part's pure half builds and is tested on the host; its
  platform half builds for wasm32 alone.
- **The browser shell** is the application's crate, copied from the
  reference, `skein-ui-example-shell-web`: its start makes the parts with
  its look and starts its state machine; its loop, the turn, orders the
  parts' work and decides nothing. It may replace any part, taking that
  part's invariant with it.
- **The turn:** the inbox calls it while a report waits; each report
  steps the state machine, the transport carries the step's requests,
  history shows its address; then the page applies the build's patches
  and the shell sets links, title, closing warning and timer. While the
  tab is hidden it steps and builds nothing.
- **A report** is one platform happening as data, wrapped into the
  application's report type by a function each part is given. An
  effect (clipboard, full screen, files, a tab of the page's own) gives
  exactly one, and one the platform allows only in a person's gesture
  is asked in the turn the act started.
- **The page** maps each node to an element by one default table, which
  an owner overrides for its nodes by an element or a component; applies
  patches in place, so focus, caret, selection, composition and scroll
  stay; routes acts by node id; reads logs (near, following, the view
  kept across an apply); and draws scenes as SVG over a kept fallback.
- **The transport** carries a step's requests whole: the small store's
  writes, then exchanges and the stream by fetch, then a navigation away.
- **Fetch:** exchanges to paths on the origin, each answer bounded, read
  whole or in pieces; one stream, read a piece per turn. The
  application's wire is its own: skein reserves no path or header.
- **The stores:** the small store, session storage, survives a reload;
  the kept store, local storage, holds what a person chooses for every
  tab. **The hidden tab** keeps the stream over HTTP/2 or later and
  lets it go after a delay otherwise.
- **Addresses** are the application's codec's; history keeps each
  entry's scroll, and back, forward and a page resumed from the
  back-forward cache are each a step.
- **Restart:** a panic is fail-stop; the restart part reloads, three
  times a minute by default, then says the application failed.
- **`skein-ui.css`,** loaded first: fallbacks hidden from sight only,
  scenes' and flows' defaults, a progress's width by 101 rules, focus
  outlines, light or dark and reduced motion; no owner's token.
- **The bundle:** a page beside one directory named by its digest, under
  the application's prefix; with a placeholder, a loader paints progress
  before the module arrives.
- **The playground:** the world runs in a Web Worker, a second module of
  the same bundle, stepped in slices paced by the browser's clock and a
  speed. The page's platform is then the worker's, carrying the
  transport's work over the bridge to the visitor, a process of the
  world that speaks HTTP to the application's listener with a cookie
  jar, and a tab for a page pointing one elsewhere. The page keeps a
  session log, which a native test replays.

## Invariants

- A step's writes are kept before its exchanges leave, and its
  navigation leaves after them; a failed write fails its exchanges and
  cancels the navigation.
- No turn runs inside a turn; a report raised during one is taken by it,
  in order.
- A patch naming a node the page doesn't hold panics, so patches apply
  only to the tree they are diffed from.
- Text is never read as markup; an override keeps its node's role and
  name.
- Nothing inline: the parts and the bundle run under `script-src 'self'
  'wasm-unsafe-eval'; style-src 'self'`, with no `style` attribute.
- A navigation goes only to a path on the origin or an `https` address,
  plaintext loopback only where the shell turns it on for a test.
- The same inputs give the same bundle, byte for byte; a changed file is
  another directory.
- In a playground the client's clock is the world's and never goes back;
  each input enters between steps, stamped; the page holds no cookie.
- A panic in a playground ends the visit, never reloading; the log
  survives a worker's.

## Edges

- **Reads:** skein-ui's tree, patches, scenes and looks
  ([ui](../README.md)); the glue crates, pinned exactly; skein's gzip;
  `wasm-bindgen-cli-support` in the bundler; the simulated world, io and
  HTTP in the playground ([testing](../../testing/README.md)).
- **Read by:** applications' shells and servers; the face, harness and
  stories in `skein-fake-person-browser`, which find roles through the
  same mapping; skein's [foundation](../../../foundation/programming-model.md)
  names these parts for a client in WebAssembly.

## Decisions

- Invariants in parts, not types: a typestate loop would make every
  application's loop the framework's shape.
- No wasm-pack, npm or binaryen: the bundler calls wasm-bindgen's
  library, locked with its macros in one `Cargo.lock`.
- Gzip forms alone, at the best level with no time or name, since every
  browser takes them, on plain http too; Brotli waits.
- A strict policy and a closed list of types, so any server can send
  the policy and nothing a browser would run lands on the origin.
- A bundle's files never change under their digest; only the page
  revalidates, so a page loads one coherent bundle.
- A progress's width by 101 rules on an attribute, not inline style or
  typed `attr()`, so goldens see all of the mapping.
- The primary modifier is Meta on Apple's platforms, Control elsewhere,
  read once.
- The bridge is unversioned, its two modules from one bundle; the
  session log is versioned text that stands alone.
- Two modules and no shared memory: no cross-origin isolation, and a
  reset is a worker ended.
- A slice's budget is steps, with no catch-up; a speed is in thousandths,
  the world having no floating point.
- A native replay runs a build with larger slots, so applications keep
  stories below each bound counted by `size_of` on 64-bit.
- A progress's value text is its `aria-valuetext` alone, for an empty
  track that names its value.
- Graphics beyond a scene are an application's component, never a part.

## In the code

- `skein-ui-web`: `inbox::Inbox`, `page::Page`, `mapping`, `svg::draw`,
  `transport::carry`, `fetch`, `store::Store`, `hidden`, `history`,
  `restart`, `platform::{Platform, Browser, Worker}`, `bridge`, `log`;
  effects in `clipboard`, `screen`, `files`, `tab`.
- `skein-ui-bundle` (`bundle_with`, `Inputs`, `types`, `loader.js`);
  `skein-ui-css`'s `STYLESHEET`.
- `skein-playground`: `visitor::Visitor`, `slices::Slices`,
  `replay::replay`, `memory::Memory`, `tab::Tab`; `worker` on wasm32.
- The reference: `skein/examples/ui`, its shell and its server.
- Tests: goldens in the crates; `tests/ui-web`, its `browser_*` in
  Chromium under `browser-skein`; `tests/playground`.

## Contracts

- [`bundle.md`](bundle.md): a bundle's files and serving them.
- [`session-log.md`](session-log.md): the playground's session log.
- [`store.md`](store.md): the stores' records in browser storage.

## Open questions

- What was designed and isn't built, and the questions it left:
  [`unbuilt.md`](unbuilt.md).
