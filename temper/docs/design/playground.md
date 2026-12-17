# The playground in the browser

Provisional, 2026-10-26, with the user.
The box's playground served as static files and run whole in a
visitor's browser: temper's engine and worker, jig's store, smith's
agents and the fake LLM, forge and git on skein's simulator in a Web
Worker, and temper's web client on the page. skein's kit runs the world
in the worker and carries the client's transport to it (skein's
`playground.md`); this document is what temper composes on it. Its bar
is a desktop browser: nothing here is for phones, which wait until
desktop browsers are well supported (the user, 10-26).

## 1. In one page

- **The box's playground, with no box.** The playground a person meets
  in `temper box` runs in the visitor's browser: "Try the playground"
  makes its ordinary records, the Playground forge, the Scripted model
  and the project `whiteboard`. Its arrival, `playground/whiteboard`
  adopted and the project's work already done, is laid in memory, and
  the world's service started again on it; reset removes the project,
  account and forge (`protocol/setup/playground.md`;
  `protocol/setup/playground-laying.md`).
  Nothing to install, no account, no server, no real model.
- **Product code on fakes, with no fake branch.** The engine, the
  worker, the store, the agents and the client are the shipped crates.
  Only the composition differs: the simulator's machine for the
  operating system, skein's visitor and bridge for the network, and
  documents of its own for the configuration (section 3).
- **One composition, two users.** `temper-playground` composes the
  world; the one-process world composes it with its harness, so the gate
  runs the world the browser runs (section 3).
- **The visitor signs in by the printed link,** which the world's
  service prints as `temper-box serve` does; the page puts it in the
  address and the client spends it as a person's browser does
  (section 6).
- **One story for both hosts** (section 5): the Whiteboard screenplay
  gives the project history and two pieces of work to try, at a pace a
  person can follow.
- **A world that lives while the page does,** paused and sped by the
  page's frame, reset by starting it again, and nothing saved (section
  6). A failure offers the session's log, which replays natively as a
  test (section 9).
- **Nothing leaves the browser.** Once loaded, the page fetches nothing:
  no model, no analytics, no telemetry (section 7).
- **Bounded by its documents** (section 8): capacities just big enough
  for its stories, the simulator's trace off, no captures.
- **Its bar for v0.1.0** (section 10): Whiteboard walked in desktop
  browsers, published with the release.

## 2. What the visitor sees

- **A loading line,** then the client as the box's person sees it after
  following the printed link: signed in as the deployment's owner, on
  the welcome. The visitor chooses "Try the playground", which sends
  `StartPlayground`: the playground's ordinary records are made, the
  fake forge's, the scripted account and the project `whiteboard`, and
  its arrival is laid, `playground/whiteboard` adopted among it
  (`protocol/setup/playground.md`, 2). The page shows Starting while the
  world's service lays and starts again, and reconnects. The person
  finds a project already at work: the seven landings and in-flight
  work show in the same project reads as any other project.
- **Only what the deployment can do is offered.** While the playground
  runs, its pages offer nothing to add, no forge and no model, as on
  any deployment (`client/forge/family.md`, 7). The playground's world can
  set nothing up, so the client should offer neither the welcome's Set
  up temper nor the panel's "Exit playground", which resets the
  playground (`EndPlayground`) and opens the welcome's Forge step. That
  is the client's rule for every deployment that can set nothing up,
  never a branch for the playground (`client/README.md`). Until `playground.md`, section 11
  's question is answered, the welcome offers Set up temper beside
  Try the playground, and the panel its exit, as on any deployment,
  and the playground's stories press neither.
- **The frame around the client** is the page's own, not the client's:
  what this is ("temper's playground: a scripted model and forge,
  running in your browser"), the world's controls (pause, speed, reset,
  the story), the world's time, how big and how quick the world is
  (its memory's high water and its longest slice, which the world says:
  skein's `playground.md`, 5), temper's version, the way to the real
  thing (the download), and the session's log. It has temper's look and
  a mockup of its own, which the user chooses as every page's.
- **A pace a person can follow.** A story's replies and CI take time,
  set in its documents (5.1), so a delegate's phases show at 1×; the
  speed control shortens them.
- **A reload starts over.**

## 3. The crates

| Crate | Where | What |
|---|---|---|
| `temper-playground` | `crates/` | the world's composition and its stories' documents, with the kept arrival log (section 9) and the laid Whiteboard kept (`protocol/setup/playground-laying.md`, 6) beside them; on wasm32, the worker's start |
| `temper-playground-page` | `crates/` | the page's entry, a `cdylib` for wasm32 with a bundle of its own: skein's worker platform for the shipped shell's loop, the starter, the frame with each story's description, the failure page and the page's files (`index.html`, `playground.css`) (section 6; `client/web/shell.md`, 1); the build takes the page's `headers` from temper-engine-service-component, beside the policy it writes out |
| `temper-fake-git-hosted` | `crates/` | moved from `testing/`, its fixtures staying with the tests: the fake git program the world hosts ships in it; what the composition takes from `tests/fake-checkout` moves to it too |
| `temper-playground-world` | `tests/playground` | the stories walked natively, through the client's host (section 9) |

- **`temper-playground` depends on product crates alone,** on every
  target: what the one-process world takes from test kits (jig's channel
  world's documents, smith's process world's profile, limits and error
  pipe, skein's LLM world) becomes the playground's own documents, or is
  taken from the product crates that hold it (skein's simulated world's
  pipe capture). Its build for wasm32 proves it.
- **The composition,** moved out of `tests/one-process`: the service,
  the engine and one worker in one `iterate`, started from configuration
  bytes as `temper-box serve` starts them; jig's store on skein-kv over the
  fake machine's disk, handed the schemas of `OWNER_SETS`' texts, prepared
  once in the process and kept across its services' starts, as are the
  stores the one-process world rehearses over its disks (jig's
  `protocol/store/opening-owners.md`, 1); smith's agents hosted (smith's `shell/README.md`, 2.5);
  the fake LLM and fake forge peers on simulated sockets; the fake git
  program; skein's visitor (skein's `playground.md`, 4). Its process
  type and its program registry are the composition's; the harness's
  processes (the fake person, the terminal client) join them in the
  one-process world.
- **What stays in `tests/one-process`:** its referee, its fake person in
  front of the terminal client, its captures, its faults, its kills and
  power losses, its fixtures' scenarios, all over the composition.
- **A library on every target and a module on wasm32:** natively,
  `temper-playground` is the composition the one-process world, the
  stories' tests and a log's replay build; on wasm32 its start, the
  worker's module's entry, makes the world from the start message's
  story, seed and start, and hands it to skein's slices.

## 4. The world

- **What runs** is the one-process world's composition
  (`testing/tiers.md`, 1.5) without its harness: no referee, no fake
  person, no terminal client, no captures and no fault schedule.
- **No box.** The fakes are the world's processes, as for a deployment
  without the box (`protocol/setup/box.md`, 4), at the fakes' places the
  document names: the forge whose record `StartPlayground` makes, its
  setup entry the playground's, whose handover the composition lays on
  the disk, and the model the scripted provider, at the fake LLM's
  endpoint (`protocol/setup/playground.md`). `StartPlayground` asks no group
  of a pipe: the fake forge connects as its process answers, and its
  reset removes no group.
- **Laid, then started again:** the world's service lays the arrival
  on the world's forge domain, in memory, which the fake forge then
  serves as laid, and on its store, jig's durable store on the world's
  in-memory disk; then it ends, and the world starts its process again
  on the same disk, as often as the visitor starts the playground, and
  the engine opens on the laid rows
  (`protocol/setup/playground-laying.md`, 5). The fakes and the visitor
  run on; the page reconnects as after any loss of its connection.
- **Calm at every layer:** no fault in the simulator, the fake LLM or the
  fake forge.
- **One seed:** every seed of the world (the simulator's, the
  service's, the agents', the fakes') derives from the visit's one
  seed, which the page draws and the log keeps.
- **The printed link** reaches the page by the service's standard
  output: the composition's host of the service drains its links each
  iteration and writes each as a line, as `temper-box serve`'s host does,
  to a pipe the world captures (skein's `testing/world.md`, 2), whose lines the
  bridge brings (skein's `playground.md`, 5).
- **The clients' listener** is at the address the deployment's document
  names, and the visitor sends that address as its Host, so jig's guards
  hold as on a deployment.
- **A start for a journey's walk** (`client/journey-walks-world.md`, 1.1):
  the composition starts at a forge address of its caller's, every part
  that names the forge taking it from that one address, and may hold a
  fake OAuth issuer among its fakes, with the service given its
  accounts' runtime. The page's start keeps
  `documents::FORGE` and holds no issuer.

## 5. Stories

### 5.1 What a story is

- **One screenplay** (`temper-fake`'s `stories/whiteboard.json`): the
  repository and issues, work and its dependencies, each piece's state
  at arrival with the chats and Home's brief, and the
  tours. `temper-fake` expands it into the checked model and forge
  documents (`protocol/setup/playground.md`, 4 and 9) and the typed
  arrival (`protocol/setup/playground-laying.md`, 2).
  The deployment names listeners and a scripted provider; it contains
  no project or adopted forge. A story needs no generated files.
- **The settings boundary:** the box and the browser worker carry the
  screenplay. They give the engine the same typed story: project and
  repository, and tour descriptions and steps; and their service's
  laying the same seed, the arrival's facts. The engine gets neither
  fake documents nor scripts. The same identity
  names the seeded repository, the adoption and the playground read.
  The page and the client do not link the screenplay. The old Widget
  documents can still be used by tests that explicitly run that fixture.
- **Exported for tests:** `temper_playground::stories` exposes the
  Whiteboard composition, the separate arrival log (section 9) and the
  laid Whiteboard kept for `tests/engine`'s tests that start from it
  (`protocol/setup/playground-laying.md`, 6), both of which stay out of
  the worker's module. The Widget fixture still gives
  tests that name it their original documents. Another package reads
  them through this API, never by path (`draft/archive/own-files.md`, 2).
- **Its pace** is the fakes' latencies from their documents
  (`protocol/setup/playground.md`, 9), on the box too. The model takes
  a seeded delay before each reply, inheriting the document's range
  unless the script supplies its own. The forge draws a delay when
  each CI job starts; a sequence waits for each predecessor and can
  set pace by job and by changes in the head's tree. A fixed or zero
  delay is a range with equal ends. The delegate's phases show at 1×.
- **One world per story.** A story's scripts rely on its repository's
  state, so a story is chosen in the frame, and a reset starts the same
  story again on a fresh world.
- **Compiled into the worker's module:** nothing is fetched after the
  load.
- **Checked as data:** a cue matches its own brief apart from the
  other briefs; a way's full chain expands, and both fake readers
  admit the documents within their bounds. The shipped composition is
  also walked through temper (section 9).

### 5.2 Whiteboard

- **One root commit, about sixty placeholder files and three issues**
  from #12, in `playground/whiteboard`. A TypeScript canvas client and
  Rust sync server give the agents something to read and edit; no code
  in the seed is built or run. The fake owns each CI verdict.
- **A project already at work:** seven pieces landed, three in flight,
  one conflict question, three chats and a brief. They are laid as their
  ordinary admissions, work and landings would leave them
  (`protocol/setup/playground-laying.md`). The owner requested the cursor
  fix; it and the translations are still checking at arrival.
- **No standing roles:** Whiteboard starts with one member, its owner.
  With no second member or standing role, the ordinary rail has no Team
  link (`client/view-navigation.md`, 1).
- **Two requests for further work:** snap shapes to a grid in the pair
  tour; add comments to boards in the milestone tour. The screenplay
  carries both, with a reviewer asking for one change in the pair,
  and concurrent goals, one repaired CI failure and a question in the
  milestone. After the four comments goals land, the project brief
  reflects the completed work from its ordinary inputs. The story's
  delays belong to scripts and CI jobs, not to a switch that slows
  down the whole world.

### 5.3 From the ladder

- **B0 to B2 become stories as their rungs pass,** each from its passing
  live transcript, which serves as the rung's fake twin, the
  playground's story and the help's example at once. A story is added
  as data, with no code.
- **A visitor's answer** in B0 is free text: the delegate's script goes
  on whatever it says, or branches on cue words by the fake's turn rules
  (`inputs`).

### 5.4 Off-script

- **The scripted model says what it is:** the playground's, answering
  only the story's requests, which it names again, and that a real
  model comes with the download. Agents never go off-script: each is
  cued by the brief a script gave it.

## 6. The page

- **Built on the shipped shell,** `temper-playground-page`, a crate of
  its own on `temper-client-shell-web`'s library, holds skein's worker
  platform where the shipped page holds the browser's (skein's
  `ui/web/README.md`, 15): the page gives the shell's loop its platform
  through the shell's public seam. The playground draws the shell only
  when the view needs a build, including when its time words come due
  (`client/view.md`, 6). It still carries every report and finishes
  non-drawing duties, and sets the client's timer at most once per turn.
  `scripts/bundle.sh --playground` builds its bundle from it.
- **The starter:** it shows the frame and the loading line, starts the
  worker with the story, the seed it draws and the browser's time, waits
  for the printed link among the lines the world prints, puts the
  link's path and query in the address, and starts the client, whose
  sign-in part spends it as a person's browser does (jig's
  `protocol/browser/sign-in.md`, section 1). No credential is made by hand.
- **The frame** wires its controls to the bridge's pace, the worker's
  restart and the story's choice, shows the world's time from the
  platform's clock, and offers the session's log by a key. It writes only
  the figure texts and selected-pace attributes that change at their
  displayed precision.
- **One life per page.** A reload, a reset or a new story ends the
  worker and starts a fresh world; nothing is saved. The guide's Start
  over, also in the panel, starts a fresh life for the same story, choosing Try the
  playground once after the new sign-in. Keep the restarting frame until that
  world's Home and fresh guide are ready; never expose setup or an empty project on the way. The frame's Reset still opens the welcome.
  The ended life cannot report to its replacement. Exit playground
  ends the playground's records and opens Forge without choosing
  Try the playground again (`client/forge/family.md`, 7).
- **A failure** in either module stops the playground: the page says it
  failed, offers the log and a start over, and does not reload by
  itself.
- **The playground forge's links,** a pull request's among them, are
  shown as text for a forge that serves no pages.

## 7. Served

- **Static files:** the page, its starter, the two modules and their
  glue, the stylesheets; each but the page under its digest's name and
  cached for good, the page with a short lifetime (skein's `ui/web/bundle.md`,
  4). Any path answers with the page, which always starts at the
  printed link. The tier's static host reads a request head in bounded
  chunks, retaining at most 8192 bytes. It ends the head at the first
  `CRLF CRLF`, even across reads, or uses the prefix at the limit; an
  earlier EOF without a complete head gets no response. It serves only
  one request per connection.
- **At the site's playground address,** which the site's design names.
- **The page's policy** is temper's (`client/web/serving.md`, 1) with
  `worker-src 'self'`, and no `connect-src` beyond `'self'`: after the
  load, nothing is fetched. One function of temper's gives it, for the
  service and the playground alike; the build writes it beside the
  files as `headers`, one `path: header` line each (the policy on every
  answer, the digest directory cached for good, the page `no-cache`),
  for whatever host serves them to map. The lines are a file beside the
  policy in temper-engine-service-component, whose test holds the two
  equal (`draft/archive/own-files.md`, 3.5). How the site's host takes them is the site's design.
- **The public playground** uses the engine's placeholder while both modules
  download (skein's `ui/web/bundle.md`, 3). The bundle carries their gzip
  forms and the plain modules for browsers without streaming decompression.
  It enters the default story as the Welcome button does, under the site's
  mount, with the arrival guide and timeline on Home. The standalone guide
  and panel offer Start over. The diagnostic bundle keeps its top frame and
  its loading line and leaves compression to its host.
- **Built by `scripts/bundle.sh --playground OUT`:** temper's web shell
  with `playground`, in the `web` profile, and `temper-playground` for
  wasm32 in a profile of its own, `playground`, which inherits `web` and
  optimizes for size: the world's module is most of the download, and
  built so it is smaller and its slices no slower. Both bundled by
  skein's bundler with the worker's module (skein's `playground.md`, 7);
  two builds at one commit are identical.
- **The tier may reuse its assembly** with `--playground --reuse`. Cargo
  prepares its modules and bundler first. The output's receipt records the
  bundler, options, inputs and output contents by hash. A match reuses the
  bundle. Otherwise assembly and headers finish in a sibling directory
  before replacing the output. A lock serializes assembly at that path.
- **Released with temper,** built at each release tag from the commit
  the download is built from, by the release's own build calling
  `bundle.sh --hosted-playground MOUNT OUT` beside the binary's, and linked
  from the site and the help.
  Between releases, a preview of `main` is private, for the user and QA.
- **Nothing is collected.** A log reaches us only as a file a visitor
  attaches to an issue.

## 8. Bounded

- **Its documents bound it:** the engine's and worker's memory, jig's
  capacities, smith's windows and the fakes' limits. Size Whiteboard for
  its laid arrival and both tours in either order, including retained tasks,
  branches and items, two concurrent goals with their agents and checkouts,
  and the largest edited tree. The box uses its own deployment limits.
  Whiteboard's world sets the forge client's `forge.client.rate` to 800
  debits per window: its arrival's busiest 10 s window debits 607 on both
  hosts at seed 7, and the rest is room for the paced tours. The stock
  and Widget configurations keep 100 (decided 2026-12-05).
  The trace is off (skein's `testing/world.md`, 7) and nothing is captured.
- **Clear of the bounds that count slots:** a bound that counts what it
  holds by its slots' size (jig's and temper's byte bounds that add
  `size_of` of a row, a record or a box to its owned bytes) holds more
  in the browser's wasm32 world than in a log's native replay. So a
  story reaches none of them natively: its deployment gives each byte
  bound it comes near room past its native high water, so its walk and
  its replays decide nothing at a byte bound on either build (section
  9; skein's `playground.md`, 6, *Another build's slots*; decided
  2026-11-09).
- **Measured first:** what reserves the world's memory at its first step
  and through each story, and which of it the documents control.
- **Its figures,** the world's memory at its high water and the download
  compressed, are measured by the browser tier and reported. The
  download's bar is 8 MB gzipped (the user, 2026-11-06); the
  memory's, set for a phone at 256 MiB in the draft, is the user's for a
  desktop browser, once measured (section 11).
- **The first paint does not wait for the world:** the frame and the
  loading line come first, and the world's module compiles as it
  streams, in the worker.

## 9. Testing

- **Natively, in the gate,** `tests/playground` (`temper-playground-world`)
  drives the shipped web host with skein's fake person. Walk Whiteboard
  from the welcome through arrival: check the repository, seven landed
  and three in-flight pieces, three chats, the question and the saved brief,
  by title as well as count. Check that the Team link is absent on arrival
  and after Start over. After landing, in
  two fresh starts, walk Pair on a change and Run a milestone on their timelines
  in both orders, with no reset between tours. Observe the pair's home
  landing; for the milestone, observe the two overlapping runs, the
  pins change's failed and repaired checks, the Needs you answer and
  all four goals landed. Check about 85 s on the world clock from Send
  to the last goal's main landing, excluding time to answer. After both
  tours the browser still shows the panel and offers the scripted model
  for a new chat, with no request for an account. The Widget fixture
  continues to witness its own operations.
- **A terminal beside the browser, in the one-process world** (`testing/tiers.md`, 1.5):
  a fake person drives both hosts against one simulated service. The
  browser sends the pair request, accepts it and observes its landing on
  `main`, then sends the milestone request. The terminal stays on its
  ordinary project with no tour at either step. That walk checks its
  wiring alone; each behaviour it passes is a scenario of the lowest world
  that shows it. Start over on the web opens a fresh playground for both
  clients (`client/tui/box.md`, 6): `tests/playground` checks it beside
  its native terminal, the terminal following Start over to the fresh
  project and reopening its stream.
   - The hosted walk uses the same service across Start over, not a new
     worker. Its simulated box supplies the numbered fake forge's handover
     and serves the screenplay's fresh seed on each start; on removal it
     retires that fake before the next start. The forge's HTTP and Git
     see the same state. The original clients see the new project through
     their ordinary watches and reads.
- **Arrival timing:** start at the signed-in visitor's Try the playground
  and stop at the page's first read of the arrival on Home, the
  playground *running*. Measure the native walk and the browser
  worker's world composition at 1×, reporting host elapsed separately
  from simulated time, and within it the laying's layers, the
  service's start again and its open
  (`protocol/setup/playground-laying.md`, 6). Wake, sign-in and drain
  are not part of arrival. A native run of the worker's world measures
  that world, not a browser tab's wall time.
- **Native work timing:** measure a scripted stock goal and a standalone
  scripted change from identical ready worlds, with zero injected model
  and CI delay. Use a fixed seed and the same small edit. Stop the change's
  clock when it lands; stop the goal's when its child has landed into the
  goal branch and the closer has landed that branch and ended the goal.
  Verify the forge's landing head and edited file. Record native host
  elapsed time apart from simulated time, setup and teardown; this is a
  measurement, not a timing assertion.
- **The documents' memory bounds** are checked at start as any
  document's are, so a story past them fails its walk.
- **The native heap at start, in the gate:** `tests/playground`'s `memory`
  binary holds each process's held and peak bytes at the first step and at
  start, and the fake disk's, the shared forge's and the prepared schemas'
  retained bytes, each at most its figure in `../development/playground-memory.md`
  and a quarter more. This bound catches a regression; it is not section 8's
  bar, which stays the user's. Story A's high water in the one-process world
  (`tests/one-process`'s `memory`) is bound the same way.
- **The wasm32 builds,** in the gate: `temper-playground`, and the web
  shell with `playground`, with clippy's lints as errors for
  `wasm32-unknown-unknown`.
- **A log replayed:** the Whiteboard arrival recording supersedes Story
  A's kept log. It lives in `temper-playground` at
  `stories/whiteboard/arrival.log`, separate from the worker module (5.1).
  The arrival walk can record it; replay uses the same story and world
  composition and reaches the same end. A change that makes it differ
  requires a new recording or a finding.
- **Clear of its byte bounds:** replay the kept log both with the world
  as recorded and with its slot-counted byte overrides doubled. The
  story should not decide at those limits (section 8). State by name
  with its reason any limit counted by payload alone or whose doubling
  makes startup refuse.
- **In a browser, outside the gate:** the browser tier walks Whiteboard's
  pair tour through its landing on the built playground in headless
  Chromium (`client/web/testing.md`). It checks arrival at Home, the
  arrival dialog's dismissal, the timeline sending the request and a fresh guide
  after Start over; Exit playground opens Forge. It measures the download
  from the bundle's files (raw,
  and each compressed alone by the machine's `gzip`, a tool beside the
  code under test; one invocation emits an independent gzip member per
  file and the test counts their concatenated bytes), and the memory's
  high water and the longest slice
  from what the frame shows, reported against their bars.
- **By hand, before the release:** Firefox and Safari on a desktop,
  walking Whiteboard.

The calm-start check keeps the service, the fake model peer and the fake
forge running. A hosted git command may have ended successfully, including
the worker's startup version probe: the world retains completed programs.
The service's end at its laying, the world starting it again, is no
process end it counts. Every other process end, and a git command's
nonzero exit, signal or kill, fails this check. Calm does not require a successful command to remain
running (decided 2026-11-03).

## 10. Its bar for v0.1.0

- **Whiteboard walks in the browser,** from welcome through arrival and
  the pair tour to its landing: in the browser tier, and by hand on
  Firefox and Safari on a desktop.
- **Within its bars,** once the user sets them for a desktop browser
  (section 8), and a page that answers while the world steps.
- **A failure offers its log,** and a log replays natively.
- **Published** at the site's playground address with the release.
- **B0 to B2 are not in the bar.**

## 11. Open questions

- **What the welcome and the playground guide offer on a deployment
  that can set nothing up:** the client tells nothing of it, and the
  welcome is the user's page. Default: both as they are, Exit playground
  unpressed, until the user says what replaces it.
- **The memory and slice bars for a desktop browser:** the draft's
  256 MiB was a phone's, and a page that answers while the world steps
  has no figure. The browser tier measures both
  (`temper/docs/development/playground-figures.md`). The user sets
  them, at about 1.5 times what Whiteboard measures with the tier failing
  past them, or keeps them reported until a second story exists.
  Default: reported, no bar enforced.
- **The frame's download link:** no document names the download's
  address: `release.md` leaves it to the site, whose design is not
  written. Default: the frame says it in words, with no link, until
  the site's design names its download page.
- **The welcome, or straight in.** Default: the welcome, the product's
  path.
- **The address,** and the crate's name `temper-playground`: the site's
  design decides the address; the name is provisional.
- **The frame's mockup,** the user's.
- **A hidden tab:** paused (skein's `ui/web/README.md`, 15), the default.

## 12. Later

- **Pull the plug:** a button that kills the service or cuts the power
  at a chosen moment, then shows temper recover on the fake disk: the
  one-process world's kill and power loss (skein's `testing/world.md`, 3).
- **Saving across a reload,** in IndexedDB.
- **The playground forge's pages:** a pull request's diff in the page,
  shared with the box's playground.
- **The reference case's acts as stories,** once rung C passes; **journeys
  recorded on the browser playground,** with no box behind it.
- **Phones,** once desktop browsers are well supported.
- **The client's placeholder on its page,** in place of the frame's line
  (section 7; `client/web/look.md`): to take once the wait
  asks for more than a line.
- **What the start's heap grew by before its bound** (9):
  `../development/playground-memory.md` keeps two measured tables, and
  the bound holds the later; the service's peaks and the fake disk at
  start grew past a quarter between them, and nothing has profiled why.
  Default: the later figures stand as the bound; whether the growth
  stands is the user's, with the memory bar (11).
- **Byte bounds counted alike on every build:** jig's and temper's byte
  bounds add `size_of` of a slot, so the wasm32 world and a native
  replay count the same content apart, and section 8 keeps the stories
  clear of them. Counting each slot at one size on every target would
  let a story come near a bound and still replay alike, but it touches
  most of jig's and temper's step crates (decided 2026-11-09, with
  section 8).
