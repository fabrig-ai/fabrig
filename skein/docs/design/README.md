# skein's design

## Purpose

skein is fabrig's io and protocol kit, and the home of the rules every crate in fabrig
follows. It gives a service the parts below its own domain: the building blocks every step
crate shares, io over the kernel, the loop a binary's `main` runs, the transports and
protocols it speaks, the data it reads and keeps, sign-in, LLM calls, a code forge's calls,
a semantic UI with its shells, and the simulator, harnesses and fakes its tests stand on. It
serves smith, jig, temper and hearth, and whoever writes a service on skein; it names none
of them.

Its areas, one line each:

- [Runtime](runtime/README.md): `skein-lib`, the kernel boundary and its backends, and
  `skein-shell`, the kit a binary's `main` starts, loops and ends with; a reach's helper.
- [io](runtime/io/README.md): `skein-io`, the lowest step layer: sockets, pipes, files,
  children and the service's signals, and the only layer that sees a descriptor.
- [Data](data/README.md): JSON tokens, TOML, DEFLATE and gzip, and the key-value store made
  durable on io's files.
- [Codecs](data/codec/README.md): records described by schemas, their generated codecs and
  bounds, fingerprints, and plans that convert a value between layouts.
- [Network protocols](net/README.md): TLS, the link, the framed channel, Web Push and MCP.
- [HTTP](net/http/README.md): HTTP/1.1 client and server and server-sent events, as step
  machines over a stream.
- [OAuth](oauth/README.md): the sign-in client, the accounts driver that keeps and lends
  tokens, and an OpenID issuer.
- [LLM calls](llm/README.md): one provider-neutral call over OpenAI's and Anthropic's
  wires, and the component that runs calls end to end.
- [The forge kit](forge/README.md): a code forge's calls in a neutral vocabulary with
  Forgejo's and GitHub's dialects, the component that runs them, and the client domain.
- [Forge setup](forge/setup/README.md): making a forge ready for a service, its identity,
  credentials, repositories and hooks.
- [The UI kit](ui/README.md): a semantic tree of an application's state, its diff and acts,
  words, Markdown and scenes; the text and full-screen shells.
- [The browser parts](ui/web/README.md): the tree as elements in a browser, the bundler,
  and the playground that runs a world in a tab.
- [Testing](testing/README.md): skein's strategy applied to the kit; the simulator, the
  simulated world, the harness, sweeps, conformance, the browser kit and the examples.
- [Fakes](testing/fakes/README.md): an LLM provider, a forge, a push service and a
  checkout, each a step machine with faces for every tier.
- [The foundation](../foundation/programming-model.md): the code's rules,
  `programming-model.md`, `testing-strategy.md`, `cli.md` and `notes.md` in
  `skein/docs/foundation/`, a contract as it stands.

## Ideas

- **A kit, not a framework:** a service calls skein's parts by name and decides everything
  itself. There is no scheduler, no async and no callback into a step: a process is a
  `Host`, one turn of reap, iterate and submit, and `drive`, the simulated world and the
  harness run that turn alike. Nothing in skein holds a service's policy.
- **Step machines, sans io:** a part that holds a conversation is a machine with `down` for
  requests and `up` for events, its own vocabulary and `Limits`, holding no clock and doing
  no io; its owner keeps time, deadlines and policy. What holds no conversation (TOML,
  DEFLATE, a codec) is a pure function. Machines stack by lib's stream vocabulary, so one
  cannot tell a body, a TLS plaintext or a socket apart.
- **io_uring is the kernel interface:** io submits records that carry their memory and gets
  them back with their result. The ring runs them, the readiness backend (epoll, kqueue)
  emulates them where io_uring is refused and on macOS, and the simulator plays them;
  nothing above the records changes.
- **Limits at the edges, growth inside:** each part checks admission limits and derives its
  capacities from a few declared quantities; inside, containers grow with admitted work.
  Worlds hold measured peaks under named scenario ceilings.
- **Components for a protocol layer:** where a service needs a whole conversation run for
  it (LLM calls, forge calls, sign-in, forge setup), skein ships a component that owns its
  connections, TLS and deadlines under the owner's loop, beside a pure machine an owner can
  drive alone.
- **Neutral vocabularies, dialects beneath:** LLM providers and forges are named by what a
  service asks, rendered by a dialect per provider; what one provider adds is optional in
  the vocabulary.
- **Fakes check their client:** each neighbour a service meets as bytes has a fake that
  refuses what the real one refuses, a step machine with faces for every tier, so one fake
  serves step tests, worlds, the real loop and a product's demo.
- **One seed, every choice:** the simulator draws every choice from one seed and traces
  every submission and completion, so a failing seed replays; a sweep splits its seed into
  independent streams.
- **Built when pulled:** a part is built when its first user needs it, and that user is its
  first test. A mechanism another tree lacks goes into skein first, with that tree as its
  first user.
- **Laid out by role:** step crates and the fakes and world a product ships in `crates/`,
  shared harnesses in `testing/`, worlds in `tests/`, the example services in `examples/`
  ([`layout.md`](testing/layout.md)).

## Invariants

- skein names no crate of smith, jig, temper or hearth.
- `skein-lib` depends on nothing, is `no_std` with `alloc` and builds for `wasm32`. Step
  crates are `no_std` with `alloc`; std belongs to the shell, `skein-fail-stop`, the
  simulator and its world, the browser parts' platform side, the bundler and the hosts of
  some fakes and kits.
- Code from outside skein is few crates, each an exception the programming model names:
  `io-uring` and `libc` for the shell's adapters, and `libc` in a few harnesses; `rustls`
  and `ring` behind `skein-tls`, the only step code that is not deterministic;
  `wasm-bindgen`, `js-sys` and `web-sys` for the browser parts and
  `wasm-bindgen-cli-support` for the bundler, pinned exactly.
- Every input is bounded by its owner's limits, and nothing recurses on a peer's choice.
- Every operation completes exactly once, and every request ends in exactly one terminal.
- `Secret` prints its length, never its bytes.
- One loop per process: no threads, no async. A service that needs more cores runs more
  processes.
- A crash closes nothing; a panic aborts at once through `skein-fail-stop`, which every
  binary's `main` installs first.

## Edges

- **smith, jig, temper and hearth** build on skein: their step crates on lib, io and the
  machines; their binaries on the shell's loop and table; their tests on the harness, the
  simulator, the fakes and the counting allocator.
- **Not in skein:** domains, and protocols only one application speaks (jig's engine and
  workers); what a service does with an LLM or a forge (its tools, its effects, its
  policy, what people see); a service's wiring, `main` and admission checks; what a
  simulated program does, which is the service's own fake machine.
- **The repository's tools:** the tiers (`tools/tiers/`) run skein's tests and read the
  checks' counts; the campaign and `tools/shapes` read the sweeps' lines; the lint profiles
  (`tools/lints/`) hold the subset; the citation check reads these maps and the foundation.
- **Outside services:** OpenAI's and Anthropic's APIs, Forgejo at its pin and GitHub at its
  API version, browsers' push services, OAuth issuers; each is held by a fake, and Forgejo
  also by a throwaway run of its pinned binary.

## Decisions

- A kit of parts called by name rather than a framework: a service's own short loop owns
  every decision.
- Records that carry their memory rather than calls: no other code can name a buffer the
  kernel holds, and the simulator and every backend implement the same contract.
- A readiness backend rather than refusing hosts without io_uring: containers on Docker's
  default profile, and macOS.
- One loop per process, no threads: determinism, replay from a seed, and no locks.
- rustls with ring, kept behind one crate, rather than writing TLS: the one non-deterministic
  step code skein admits.
- Generated codecs from frozen schemas, layouts named by fingerprint and converted by plans,
  rather than versions and code kept per layout.
- No serde, no traits for decoding and no procedural macros: an application's types come
  from its own small machines or generated plain code.
- Fakes are kits of their own, not test doubles: some ship in a product (temper's demo
  forge, `temper fake git`), and temper's box runs the forge and LLM fakes as programs.
- A playground runs an application's simulated world in a browser tab, for a visitor with
  nothing installed.
- The shell's table renders every binary's help, refusals and reference documents, so a
  command line and its document come from one source.

## In the code

- `skein/crates/`: the step crates (`skein-lib`, `skein-io`, the machines, components and
  fakes a product ships), `skein-shell` and `skein-fail-stop`, `skein-sim`, `skein-sim-world`
  and `skein-fake-machine`, the UI shells and the browser parts.
- `skein/testing/`: the harness `skein-world`, `skein-heap`, `skein-checks`,
  `skein-conformance`, `skein-codegen`, the browser kit, the fake person and each machine's
  kit.
- `skein/tests/`: the worlds; `skein/examples/`: the echo service and the UI
  example.

## Contracts

- [The foundation](../foundation/programming-model.md): the code's rules, with
  [`testing-strategy.md`](../foundation/testing-strategy.md),
  [`cli.md`](../foundation/cli.md) and [`notes.md`](../foundation/notes.md).
- Each area lists its own in its map: wire and stored forms (codecs, the store, HTTP, the
  channel, MCP, Web Push, LLM wires, OAuth's records, the browser stores and session log,
  a bundle), trust and security (TLS, a reach, a forge's access and keys, OAuth's client,
  accounts and issuer), and published surfaces (a binary's table, the test layout and
  sweeps, the forge's observations).

## Open questions

- Each area keeps its own in its map and its `unbuilt.md`; nothing unbuilt spans areas.
