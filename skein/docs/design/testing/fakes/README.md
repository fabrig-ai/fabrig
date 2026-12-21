# skein's fakes

## Purpose

Fakes for skein's and other trees' worlds: an LLM provider, Forgejo and
GitHub, a browser's push service, and a checkout's files and git. Some ship
in products, such as temper's demo forge and `temper fake git`. Each fake
checks its client and keeps what its neighbour keeps, no more. The
[testing strategy](../../../foundation/testing-strategy.md) sets the rules.

## Ideas

- **One domain, every tier.** The LLM and forge domains know no HTTP or
  JSON. Protocol layers translate the wire; peers host them on loopback
  or simulated sockets, in plaintext by default.
- **The scripted LLM.** Provider-neutral scripts answer a query by turns,
  chosen by a cue in the system text or the latest request, or
  `otherwise`. A turn may reply in pieces, hold, fail as a provider does,
  cut its stream, or take a value from the conversation. Strikes fault an
  account, not a turn. A cache table and usage are counted as providers
  count them. Strict mode fails a turn no script answers.
- **The drawn agent.** Where no script answers, the fake draws an answer
  from the application's menu: slots filled from the conversation, each
  answer drawn by its key (conversation, logical turn, attempt) apart from
  faults and timing, captured, and replayed by key. A script's stretch
  plays a bounded run of drawn answers between two scripted turns.
- **The byte peer** decodes each provider dialect into the neutral query,
  checks credentials by bytes, records heads (and bodies on request), and
  serves a configured model list.
- **The forge store** follows Forgejo's rules, including a shared issue
  and pull number space. Tree or pull cues drive CI with seeded pace,
  reruns, ordered sequences and faults.
- **Raw face:** for HTTP layers, setup plans and fixtures. Raw and its
  hosts also expose typed git transport, seeding, laying, inspection,
  repository copy and administration, Apps and installations, hooks, queue
  writes, wiki, dependencies, label administration and pending reviews.
  Extra calls include run cancellation, job and artifact listings, and
  comment deletion.
- **Neutral face:** domain worlds can speak `skein_forge::api` at the
  step, addressing a live repository by forge-scoped ID after `Locate`.
  Forgejo-shaped views project pages and byte bounds, keys and revisions,
  combined CI, job attempts and log windows. `Excess` can report measured
  overflow; raw `TooLarge` carries no figures. `InvalidAnswer` guards
  projection; `BaseMoved`, `Busy`, `NotConnected` and `NotInstalled` are
  neutral API errors the fake step does not simulate. `Remarks`
  checks the pull but returns no rows; protection can report a queue rule,
  but the neutral step does not enqueue.
- **Git commits** live in the forge store, numbered from 1. A shared
  handle or private route carries the typed transport, not Git's wire.
- **Forgejo and GitHub's HTTP layers** share a connection core and git
  route types. GitHub's adds App credentials, redirects, rulesets, a
  delivery log and signed job-log blobs.
- **Laid, not played.** An owner may lay a repository's state straight
  from facts (commits, branches, items, comments, a head's checks) with no
  call of the boundary, then hand it to another process by image.
- **Kept state.** The domain and each layer give an image of what lasts
  and are built again from one; timed work keeps its time left.
- **Observed and judged.** Every change and refused write is observed;
  written out as JSON lines, a judge in another process rules on the
  client's promises (once, forced, foreign, order).
- **The real Forgejo.** A throwaway runs the pinned binary on loopback and
  SQLite in a scratch; the conformance records each fact the dialect
  relies on as `holds`, `fails` or `unchecked`, with masked transcripts.
  GitHub's conformance runs the same cases on the fake, and on github.com
  opt-in, from its owner alone.
- **The push service** checks a Web Push request's form, VAPID token and
  sealed body's header, records it, and answers by a per-target script.
- **The checkout,** a dependency-free kit, keeps byte-path files, scripted
  commands and local git mechanics; the caller's `git::Remote` owns
  policy and the remote store.

## Invariants

- Every fake is bounded by configured limits; past one it refuses or says
  it is full, and a full queue counts what it drops.
- A seed replays a run: names, replies, draws, observations. Time moves
  only by the owner's clock; nothing sleeps.
- A forge call gets exactly one reply; hooks are best effort.
- A laying draws nothing, observes nothing and starts no CI; a laid domain
  then goes on as a played one.
- A restored image answers every read as before; a build refuses an image
  it cannot read, by name, and builds nothing from it.
- No fake's library reads an environment variable or reaches past
  loopback; a hook posts only to a loopback literal, signed.
- No conformance writes a secret to a file: each is registered first and
  every output scanned.

## Edges

- **Reads:** `skein-forge`'s vocabulary, dialects and pins; `skein-llm`'s
  codecs and credentials; skein's HTTP server and client, JSON and TLS;
  and the simulator through the peers' faces.
- **Read by:** skein's worlds (`skein/tests/fake-forge`, `fake-peers`,
  `fake-checkout`, `llm`, `forge/*`); smith's, jig's and temper's worlds
  and real loops; temper's box, which runs the forge and LLM fakes as
  programs, keeps their images, and judges the observation file.

## Decisions

- One forge store so a story runs on either dialect; neither HTTP layer
  names the other's crate.
- A private JSON git route rather than packs: cheaper until a story needs
  a real git bridge.
- A merge queue groups one entry at a time, not batched as github.com does.
- An LLM answer is keyed by its conversation's opening, not an id the
  caller passes, which the byte peer would read from each dialect.
- Pin a captured agent, not a seed: a seed draws another agent once a menu
  changes.
- Stretches live in the script, since only the fake sees each request.
- The push fake cannot open a sealed body, so its words are the sender's
  to test.
- The checkout ships in `crates/` because temper runs it as a program.

## In the code

- LLM: `skein-fake-llm-domain` (`Domain`, `Script`, `Turn`, `Line`,
  `Capture`), `skein-fake-llm-protocol` (`Service`, `Server`).
- Forge: `skein-fake-forge-domain` (`Domain`, `neutral`, `lay`, `promises`),
  `skein-fake-forge-forgejo`, `skein-fake-forge-github`, `skein-fake-forge-http`
  (`Connection`), and `skein-fake-forge-setup` (`FakeHost` runs setup plans
  without HTTP).
- Peers: `skein-fake-peers` (`forge`, `llm`, `oauth`, `push`), with
  `skein-fake-peers-kit` for fixtures.
- `skein-fake-push`, `skein-fake-checkout`.
- Real Forgejo: `skein-throwaway-forgejo`; the conformance tools
  `skein/tests/forge/conformance` and `skein/tests/forge/github`; the
  committed corpus `skein-forge-conformance`.
- Neighbours' fakes mapped with the testing area: `skein-fake-machine`,
  `skein-fake-oauth`, `skein-fake-person`, `skein-fake-person-browser`,
  `skein-fake-channel`.

## Contracts

- [`observations.md`](observations.md): the forge's observation stream.
- The live GitHub run's fixtures, secrets and limits: the tool's
  [`README.md`](../../../../tests/forge/github/README.md).

## Open questions

- A bridge for real git; default none.
- GitHub's speculative merges batched; default one at a time.
- An organization's hooks routing deliveries; default stored only.
- Forgejo's conformance against its fake layer; default not run.
- Recorded live transcripts for the decoder tests, once reviewed for leaks.
- Providers' cache granularity, and the reset as `retry-after`; default
  as now until a capture shows otherwise.
- Whether the Forgejo runner's start moves into the throwaway.
- Unbuilt work and questions awaiting the user: [`unbuilt.md`](unbuilt.md).
