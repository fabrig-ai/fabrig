# The browser

## Purpose

temper's browser client: the second shell of temper's client, beside
the terminal, on skein's browser parts and jig's client adapter. It
serves a person who opens temper's printed link, or a public project's
page, in a browser. What each page shows and does is the client's
([`../README.md`](../README.md), [`../pages/README.md`](../pages/README.md));
this area is how it runs, is served, looks and is checked in a browser.

## Ideas

- **A second shell of the same client.** The client root, its view and
  the forge's side, step code under the subset, compiled to wasm32 under
  `temper-client-shell-web`. The shell decides nothing: it orders the
  platform's work and carries the root's requests to jig's adapter and
  skein's transport. No framework, no web wire of temper's own: records
  cross as jig's wire carries them.
- **One origin, one bundle.** temper's server serves the page and its
  bundle beside jig's mapping under `/jig`. The bundle is in the binary,
  or a configured directory's; a binary built without it serves a fixed
  page saying so, and the terminal works as before.
- **The placeholder paints first:** markup and one small stylesheet,
  then a small script counting real bytes of the gzipped module; after
  250 ms only, so a cached load never flashes.
- **Addresses.** Every page has a path the domain's codec reads and
  prints; a project's pages sit under its name, resolved from `me`. A
  path that is no page opens Home. Moving between them is skein's.
- **Signed in by the printed link,** spent by jig's sign-in part before
  anything is sent, then by jig's cookie on reload; the approval page
  `/terminal` signs a terminal in from a signed-in browser.
- **A sign-in opens a tab** in the press's own turn; temper's page
  stays, offers the paste, and moves on by its watch.
- **Public pages** under `/public`: no sign-in, no stream, jig's public
  reads alone, read again at freshness, shown no longer than it.
- **Push:** `/sw.js` shows a notification and opens Needs you; the
  manifest lets a phone add temper; the shell subscribes on a press.
- **The handed HTML reader:** an agent's HTML file shown as a static
  projection in an empty-sandbox child, never run on temper's origin.
- **The look:** `temper.css`, then `task-pages.css`, over skein's sheet,
  on `temper-` tokens the view sets; day and night by tokens, the
  person's choice or the local clock. Tuned on the journeys' prints.
- **The gallery** prints named states no journey reaches as static
  pages: no server, no script, no network. A state is a world stepped
  by acts, never set by hand.
- **Journeys** are walks printed in one process in a world by
  `temper-client-walk`; main's pages have one writer
  ([`../journey-writer.md`](../journey-writer.md)). A look request is
  drawn on a print with rules in the journeys' `overlay.css`, and
  `temper-client-journeys look-refresh` keeps the person's requests
  branch on main ([`look-requests.md`](look-requests.md)).
- **A person's recording** keeps the host's seam (facts, reports,
  clocks, events, marked pages); `print FILE OUT` redacts, proves its
  replay and scans before writing, by the build that recorded it.
- **The browser tier** runs headless Chromium through `skein-browser`
  against `temper-box serve`, only for what a browser alone shows.

## Invariants

- The page's policy is strict on every answer: no other origin, no
  frames but the reader's sandboxed child, no CORS.
- The printed link's secret leaves the address before any request.
- The page's internal settings are read once at start and taken out of
  the address; loopback navigation and the small window are honoured on
  a loopback origin alone. A recording leaves the browser only by the
  person's own save.
- The small store is session storage under `temper.`, holding
  `jig-client`'s records; each write is answered once the turn's
  storage has finished.
- A hidden tab draws nothing, keeps its stream where the connection is
  shared and lets it go otherwise; shown, it draws what it holds at once
  and resumes by digests.
- A static gallery page draws what the view draws; no view changes for
  a sample.
- No test depends on main's journey pages; no change commits them, nor
  a look request's pages or overlay.
- Every class `temper.css` selects is a name of the view's `look`.

## Edges

- **Reads:** skein's browser parts, bundler, browser kit and fake
  person; jig's client adapter, sign-in part, HTTP mapping and serving
  guards; the client's root, view and words; the engine's clients'
  listener and configuration (`application.clients.bundle`, its limits).
- **Read by:** the TUI, for `/terminal`'s address; the journeys' writer
  and look requests; temper's build and `CODING.md`'s
  `TEMPER_INTERNAL_BUNDLE=none` for fast builds.

## Decisions

- Embed the bundle by a nested cargo in `temper-client-bundle`'s build
  script, in `<target>/bundle/`: a plain `cargo build` is the whole
  install; a separate crate keeps the slow crate from rebuilding.
- A placeholder in HTML, CSS and a small script, not Rust: a module
  needs a script to start anyway.
- Both bundle forms whole in memory, no inflater.
- A project's address is its name, not its number: no old form kept.
- The root opens Home, never Needs you.
- Night from the clock at load, not the OS's colour scheme.
- Browser tests only where no world can show it.
- Recordings stay out of the repository; journeys are walks in a world,
  so the same tree prints the same bytes.
- The mock-ups that once led the look are folded into `temper.css` and
  the gallery's worlds: temper draws the truth.

## In the code

- `temper-client-shell-web`: the shell, host, records, limits,
  recorder and replay (`journey`), push, the reader, `temper.css`,
  `task-pages.css`, `loading.html` and `loading.css`.
- `temper-client-web-page`: the shipped page's entry;
  `temper-playground-page`: the playground's.
- `temper-client-bundle`: the embedded bundle; `scripts/bundle.sh`
  builds one apart.
- `temper-client-domain-forge`'s `address`: the codec.
- `temper-engine-service-component`'s `clients`: routes, `policy`,
  `sw.js`, the manifest.
- `temper-client-gallery` and `temper-client-gallery-tool` (`names.txt`).
- `temper-client-walk`, `temper-client-journeys` and their tools;
  `temper-client-redaction`; `scripts/look-compare.sh`.
- `temper/tests/client-browser`, run by `scripts/browser.sh`.

## Contracts

- [`look-requests.md`](look-requests.md): a look request, end to end.
- [`addresses.md`](addresses.md): each page's path and query.
- [`serving.md`](serving.md): the listener's routes and page policy.
- [`handed-preview.md`](handed-preview.md): the handed HTML reader.
- [`journey-redaction.md`](journey-redaction.md): what a recording's
  print takes out, refuses and leaves.

## Open questions

- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
