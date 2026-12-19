# temper's client

## Purpose

temper's own presentation, built on jig's client (`jig-client`): the
pages a person uses to direct, decide and know, drawn once and shown by
every shell: a line terminal (`temper-box open`), the TUI (`temper`,
`temper box`) and the browser. Agents use the same root through
`temper ctl`. Its sub-areas: [the agents' tools](ctl/README.md),
[the forge's client side](forge/README.md), [the pages](pages/README.md),
[the TUI](tui/README.md) and [the browser](web/README.md).

## Ideas

- **The client root** (`temper-client-domain`) holds `jig-client` as a
  component, in jig's one shape (`new`, `step`, `fire`, `next_deadline`,
  `take`, `shown`). It has two children, each an asker: temper's pages
  and the forge's side. What `jig-client` says of a handle or a key goes
  to the child that asked; an unknown asker is a fact, not a route.
- **Pages on jig's API alone:** a page watches jig's subjects, reads, and
  sends jig's operations, through jig's helpers where they fit. The
  pages, words, cards, confirmations and navigation are temper's; temper
  copies nothing of jig's reference UI.
- **One act, one keyed request,** kept by `jig-client` until its answer is
  durable: a double press joins the pending one, and nothing shows done
  before its answer. An act that can't be undone says what it will do,
  from the document's facts, before it is sent, and names the revision
  the person was shown.
- **The amendment editor** is one pure function from a task's document
  to jig's `Amendment`, shared by every page and command that amends.
- **One view, every shell:** `temper-client-view` builds the pages as
  skein-ui's tree with temper's phrasebook over jig's words. The line
  terminal prints that tree with skein's text shell; the browser maps it
  with skein's browser parts. The TUI draws its own screens, saying what
  the view says through the view's shared surface (`shared`).
- **A fact both views draw is the root's;** words both say are the
  vocabulary's, said through the shared surface. A view keeps its own
  layout, keys, look, fitting and the words only it says.
- **Signed in by jig's printed link** on loopback, or a terminal approved
  by the person's browser; the bearer credential is a private file, and
  the small store holds only jig's records of pending work
  ([`sign-in.md`](sign-in.md)).
- **The server's side:** temper's server owns the clients' listener,
  mounts jig's clients' component under `/jig`, routes its own forge
  paths, and decodes the forge family's requests before the engine's
  root ([`engine.md`](engine.md)).
- **Unreleased pages** ("What temper remembers about you", "Telling you")
  are off in every shell; only tests and the gallery turn them on.
- **Journeys:** each is a `walk` of version 2 under the browser's or the
  TUI's `journeys/`, walked in one process on the playground's
  composition with no box, browser, terminal or network, each mark
  printed as a page. Main's pages have one writer, run after landings
  ([`journey-writer.md`](journey-writer.md)); a look request is judged
  against that print
  ([`journey-writer-requests.md`](journey-writer-requests.md)).
- **QA drives the shipped clients a line at a time:** a drive session
  over one box or one deployment, its lines the walks' words; a recipe
  is such lines with a check, after at most eight parents, hashed with
  them.

## Invariants

- The domain, the forge's side, the view, the TUI's state and view, and
  the wire are step code; the hosts and loops are ordinary Rust.
- The domain and the view link no io, HTTP, smith or engine crate:
  `jig-client` emits messages, never HTTP.
- The client reads no configuration; its limits are constants, and a
  bound narrower than the wire's covers the engine's admission for the
  same quantity, which a focused check holds.
- The bearer credential is never printed, never an argument, and never
  kept by the root or the view; a request carrying a pasted value is
  never kept.
- Plain HTTP reaches an engine on loopback alone.
- Retained state is bounded by the domain's limits; internal hand-offs
  are uncapped and settle each step.
- Only the journeys' writer commits a journey's pages; a walk prints the
  same bytes from the same tree every time.

## Edges

- **jig:** `jig-client` (the link, watches by handle, the request table,
  kept work, families), its native and browser transports, its words and
  facts, and its clients' component on the server.
- **skein:** skein-ui and its text, screen and browser shells, the
  simulator the journeys' world runs on, the fake person.
- **temper's engine:** the FORGE requests, reads and watches, through
  `temper-client-protocol-wire` at both ends; the playground's
  composition for walks.
- **Readers:** `temper ctl` and the agents' tools, the gallery, and the
  journeys, drive and recipe tools.

## Decisions

- temper's pages over jig's reference UI: the product's look and words
  are its own; jig's are a reference.
- The root and the view are each split into step crates (forge side,
  pages, root; words, parts, work, setup, view), so a change rebuilds
  less and a piece's tests build alone; the pages reach the root through
  `pages::Root` and `pages::Routing`.
- Journeys walked in a world, not recorded from a live box: no browser
  or network, and the same bytes every time.
- One writer for main's pages, after landing, so no change conflicts on
  printed files.
- `temper box` runs a `temper-box` whose version line matches its own:
  beside it, cached by commit, or downloaded and checked; never from
  PATH, and never downloaded by a dirty build.

## In the code

- Root: `temper-client-domain` (`Domain`), over
  `temper-client-domain-pages` (`pages::Root`, `pages::Routing`, the
  pages and acts) and `temper-client-domain-forge` (addresses, owners,
  limits, the forge's side, `amend`, `sign_in`, words);
  `temper-client-protocol-wire`, the forge family's records.
- View: `temper-client-view` over `temper-client-view-words`,
  `-view-parts` (with `shared`), `-view-work` and `-view-setup`;
  `temper/testing/temper-client-view-kit`.
- Shells: `temper-client-shell-terminal` (the line client),
  `temper-client-tui` and `temper-client-shell-tui`,
  `temper-client-shell-web`, `temper-client-web-page` and
  `temper-client-bundle`; `temper-client-shell` (`temper`),
  `temper-box-shell` (`temper-box open`), `temper-fetch` and
  `temper-fetch-shell` (finding `temper-box`).
- Journeys and QA: `temper-client-walk-lines`, `temper-client-walk-world`,
  `temper-client-walk-tool` (`temper/bin/temper-client-walk`),
  `temper-client-journeys-tool` (drive, recipes, look requests, the
  writer), `temper-client-redaction`, `temper-client-gallery-tool`;
  recipes under `temper/crates/temper-qa-tool/setups/`.
- Worlds: `temper/tests/client` (the client joined to the engine's
  root) and `temper/tests/client-browser`.

## Contracts

- [`engine.md`](engine.md): the clients' listener and the FORGE family's
  meaning, over
  [`client-wire-v1.schema`](../../../crates/temper-client-protocol-wire/schema/client-wire-v1.schema)
  and
  [`public-v1.schema`](../../../crates/temper-client-protocol-wire/schema/public-v1.schema).
- [`sign-in.md`](sign-in.md): signing in and the credential.
- [`journey-writer.md`](journey-writer.md) and
  [`journey-writer-requests.md`](journey-writer-requests.md): the
  journeys' writer and look requests.
- The wires' versions are [the protocol's](../protocol/README.md).

## Open questions

- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
