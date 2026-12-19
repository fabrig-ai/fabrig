# skein's fakes

## Purpose

The kit's fakes of the neighbours a service meets as bytes: an LLM
provider, a forge (Forgejo and GitHub), a browser's push service, and a
checkout's files and git. Each stands in for its neighbour in skein's
worlds and in smith's, jig's and temper's, and some ship in a product, as
temper's demo forge and its `temper fake git`. A fake checks its client:
it refuses what the real neighbour refuses and keeps what it keeps, no
more. What a fake is for, and its rules, are the foundation's
(`skein/docs/foundation/testing-strategy.md`, its fakes' section).

## Ideas

- **A domain and its faces.** The LLM's and the forge's fakes are step
  machines on `skein-lib` with vocabularies of their own, knowing no HTTP
  or JSON; a protocol layer translates a neighbour's wire into one, and a
  peer in `skein-fake-peers` hosts it on loopback or the simulator's
  sockets, in plaintext by default. One fake, every tier: only the face
  changes.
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
- **The forge domain** is Forgejo-shaped: repositories, permissions, one
  numbering of issues and pull requests, reviews, statuses, Actions' runs
  and jobs, merges by style and a merge queue, a wiki, hooks. It refuses
  what Forgejo refuses. Its CI is driven by cues in the tree or the pull,
  with seeded pace, reruns, sequences in declared order, and faults.
- **Its git** lives in the same store, commits named by a count from 1,
  reached through a typed transport: a shared handle in one process, a
  private git route from another. Git's own protocol is never served.
- **Two protocol layers over one domain:** Forgejo's and GitHub's, each its
  own crate with its own quirks, sharing only a connection core and the
  git route's types in `skein-fake-forge-http`. GitHub's adds its App,
  installations and tokens, browser pages as redirects, rulesets, the
  delivery log and signed job-log blobs.
- **The setup host** plays the real setup plans over the forge's state
  with no HTTP, for an application's domain world.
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

- **Reads:** `skein-forge`'s dialects and pins, `skein-llm`'s codecs and
  credentials, skein's HTTP server and client, JSON and TLS, and the
  simulator through the peers' faces.
- **Read by:** skein's worlds (`skein/tests/fake-forge`, `fake-peers`,
  `fake-checkout`, `llm`, `forge/*`); smith's, jig's and temper's worlds
  and real loops; temper's box, which runs the forge and LLM fakes as
  programs, keeps their images, and judges the observation file.

## Decisions

- One domain behind two forge layers, so a story runs on both; neither
  layer names the other's crate.
- The domain knows no JSON; layers translate, so it stands on `skein-lib`.
- No git over HTTP: a private JSON route is cheaper than packs; a real
  git bridge waits for a story that needs one.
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
- Forge: `skein-fake-forge-domain` (`Domain`, its scenario functions,
  `lay`, `promises`), `skein-fake-forge-forgejo`, `skein-fake-forge-github`,
  `skein-fake-forge-http` (`Connection`), `skein-fake-forge-setup`
  (`FakeHost`).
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
