# Fuzz targets: the HTTP machines and the OAuth issuer under coverage-guided fuzzing

Draft, 2026-12-05, with the user. An independent review of fabrig found no coverage-guided fuzzing in the tree, and named the hand-written HTTP parser and the OAuth issuer as the two components a sceptical team reviews first: both read bytes from whoever connects, before anyone signs in. The testing strategy already asks for it: each machine, and each of a service's decoders, "is fuzzed alone with `cargo fuzz`" (`skein/docs/foundation/testing-strategy.md`, 6), and the HTTP testing design says fuzz targets run beside its fuzzy suite (`skein/docs/design/net/http/testing.md`, 6); neither is built. This draft puts it in place for those two components, in one milestone: the targets, what each checks, their seeds, and one command that runs them and reports what it found and what it never reached. Running it on a schedule, filling the gaps a run lists, and publishing a run as evidence come after (section 10).

## 1. In one page

- **A search beside the sample** (section 2). The fuzzy suite draws cases from grammars and seeds; it never learns which branch it missed. libFuzzer keeps each input that reaches new code and mutates from there. The sweeps, transcripts and step tests stay as they are.
- **The targets live in the world they fuzz** (section 3): in `skein/tests/http` and `skein/tests/oauth-issuer`, each target's body a public function of the world's library and its libFuzzer binary one line under the package's `fuzz/`. No package outside a world may depend on it, and the HTTP targets need the world.
- **The HTTP targets run the machine worlds on the fuzzer's bytes** (section 4): `server`, `client` and `events`. The first eight bytes of an input seed the world's draws, the rest is the stream. Every check the world makes is the target's check, the reference reader's reading among them, so a request the server reads otherwise than the reference is a finding, as a crash is.
- **The issuer's targets check its security properties** (section 5): `authorize`, `token`, `bearer` and `state`, against a fixture issuer. A refusal sent back goes only to the registered redirect URI; an authorization names a registered client and its own redirect URI; a confidential client's request passes only with its secret; a state comes back as it was sent.
- **One command runs them** (section 6): `tools/fuzz/run` builds the targets, seeds each corpus, runs each target for a time, replays and minimises each crash, measures what the corpus reached, and writes a report. It writes nothing in the worktree.
- **A finding is pinned where the tiers pin** (section 7): fixed in the lowest tier that shows it, as a hostile transcript or a step test. A crash file is never committed.
- **Off the gate:** no target runs in the gate or the delivery check, whose tests do the same work at every run (`skein/docs/foundation/testing-strategy.md`, 1). The gate's clippy compiles the targets, so they don't rot. No figure in `tools/tiers/budgets.toml` moves.
- **New tools** (section 8): `cargo-fuzz` at a pinned version, the `llvm-tools` component for the pinned nightly, a C++ compiler on every builder, and `libfuzzer-sys` in the one `Cargo.lock`.
- **One milestone, three goals** (section 9): the issuer's targets, the HTTP targets, then the command and the design.

## 2. What it adds, and what stays

- **What coverage guidance adds.** cargo-fuzz builds every crate of a target with coverage instrumentation; libFuzzer runs inputs, keeps each one that reaches an edge no earlier input reached, and mutates its corpus toward the code still unreached. A sweep's grammar reaches what its author thought of, weighted as they weighted it; libFuzzer digs past that, guided by the code itself, and with a dictionary it learns the protocol's words.
- **What it can find in this code.** The strict subset (`skein/docs/foundation/programming-model.md`, 10) keeps memory errors out of the step crates: no `unsafe`, no indexing, checked arithmetic. What remains is what an attacker could still reach from bytes:
  - **a panic:** each `assert!` and `expect` the code holds is a crash a peer could cause. The workspace's release profile keeps `overflow-checks` and `panic = "abort"`, and the crates assert with `assert!`, never `debug_assert!`, so a release build checks everything a test build checks;
  - **a hang or a slow path:** a world that doesn't settle within its iteration budget fails, and libFuzzer's timeout catches an input whose cost runs away;
  - **an allocation past its bound:** libFuzzer's malloc limit fails an input that makes one allocation far beyond what the machine's limits allow;
  - **a reading that differs:** a request the server reads otherwise than an independent reader is request smuggling's class. The HTTP world's reference reader (`skein-http-kit`) already judges every call; under a target it judges the fuzzer's inputs too.
- **AddressSanitizer stays on,** cargo-fuzz's default: `skein-lib` and io hold `unsafe` where their modules say why, and the worlds link them.
- **What stays:** the sweeps, their seeds and counts, the transcripts, the step tests, the gate, the campaigns, and every budget.

## 3. Where the targets live

- **In the world package of what they fuzz:** `skein/tests/http` (`skein-http-world`) and `skein/tests/oauth-issuer` (`skein-oauth-issuer-world`). A world's library is its own: no package depends on a package under `skein/tests/` (`tests/boundary/src/skein_worlds.rs`), and the HTTP targets run the world's machinery. The strategy's "fuzzed alone" is the machine world's shape too: one machine in one loop with its two neighbours (`skein/docs/foundation/testing-strategy.md`, 2.4).
- **A target's body is a library function,** in the world's module `fuzz`: `pub fn server(input: &[u8])`, one per target, naming no libFuzzer type. It panics on a failed check, as the world does, with the world's replay line.
- **Its binary is one line,** `fuzz/targets/<name>.rs`: `fuzz_target!(|input: &[u8]| skein_http_world::fuzz::server(input));`. Each is a `[[bin]]` with `test = false`, `doc = false` and `bench = false`, and the manifest carries `[package.metadata] cargo-fuzz = true`, so that `cargo fuzz --fuzz-dir skein/tests/http` finds them.
- **Beside them:** `fuzz/seeds/<target>/` where a target's seeds aren't the transcripts (section 4.5 and 5.6), and `fuzz/<name>.dict`, its dictionary.
- **`libfuzzer-sys`** joins the root's `[workspace.dependencies]`, its features chosen there (`skein/docs/foundation/cli.md`, 3); the two world packages name it `libfuzzer-sys.workspace = true` in `[dependencies]`, since a binary sees no dev-dependency. The issuer world moves `skein-oauth-issuer` from its dev-dependencies to its dependencies, which its library now calls.
- **Lints:** the bins and bodies are the package's, on its `harness` profile. That profile forbids `unsafe_code`; `fuzz_target!` expands to an exported function. The first goal confirms the lint doesn't fire in the macro's expansion; if it does, it stops and asks, since `forbid` takes no `#[expect]`.
- **In the gate:** `cargo clippy --workspace --all-targets` compiles the bins and bodies, so a change that breaks a target is red. A workspace build compiles libFuzzer's C++ once per cache, through `libfuzzer-sys`'s build script: every machine that builds the workspace needs a C++ compiler, the macOS workflow among them, since it builds the packages `tools/tiers/packages.toml` lists. The user took that cost (2026-12-05), with the targets in the workspace and its one lock: the first goal measures it, and the crates figure (`tools/crates/design.md`, 4) follows it after. Two fuzz directories outside the workspace, with a lock of their own, would depart from one `Cargo.lock` (`AGENTS.md`, 1) and leave the targets unlinted by the gate.

## 4. The HTTP targets

### 4.1 An input

- **The first eight bytes seed the draws,** little-endian, read as zero where the input is shorter; **the rest is the stream** the machine reads. From the seed, as the sweeps draw them (`skein/tests/http/tests/suite/fuzzy/server.rs`): the limits, the settings (`Settings::chaotic`, its cuts, delays, ends and failures), and what the side above does. Then the world's `check` runs.
- **The world's checks are the target's:** both sides' contracts as it goes, the world settling within its budget, each exchange held to the reference reader's reading, and what the machine wrote held byte for byte to the test's own writer (`skein/docs/design/net/http/testing.md`, 1). A failure panics with the world's replay line: the seed, the settings and the stream.
- **A target and a sweep share their world:** the same seed and bytes run the same world either way.

### 4.2 `server`

The stream is the client's: one to four requests, the side above following four plans drawn from the seed (`server_world::plan`), through `server_world::check`. It is the code a deployment exposes first.

### 4.3 `client`

The stream is the server's response bytes, through `client_world::check`, with exchanges drawn from the seed. The client sweep draws its exchanges in its test file (`tests/suite/fuzzy/client.rs`, `scenario`); the drawing moves into the world's library, where the sweep and the target both call it (`tools/crates/design.md`, 3.2). The bytes of the server it generates beside them stay the sweep's.

### 4.4 `events`

The stream is an event stream, through `sse_world::check`, held to the reference's reading of it as the reader's world holds it.

### 4.5 Seeds and dictionary

- **Seeds:** `server`'s are the request transcripts, `skein/tests/http/transcripts/requests/*.http` (36); `client`'s are the response transcripts, `skein/tests/http/transcripts/*.http` (47); `events`' are a handful of event streams in `fuzz/seeds/events/`, the LLM transcripts' event bodies written out once by the goal that builds it. The run leads each with eight zero bytes (section 6.2): the transcripts stay where they are.
- **`fuzz/http.dict`:** the methods, `HTTP/1.1` and `HTTP/1.0`, CRLF, `Host`, `Content-Length`, `Transfer-Encoding`, `chunked`, `Expect`, `100-continue`, `Connection`, `close`, `keep-alive`, `Trailer`, a chunk's `0\r\n\r\n`, and the event stream's `data:`, `event:`, `id:` and `retry:`.

## 5. The issuer's targets

### 5.1 The fixture issuer

Two issuers, built once per process, from RFC 7515's Appendix A.2 key, a published test key, never a secret (`skein/docs/design/oauth/issuer.md`, 9), compiled into the world's library. Each has the step tests' limits and two clients: `client`, confidential, and `public`, each with its own redirect URI. The two issuers differ only in the confidential client's secret. Building one signs nothing; none of the targets signs either.

### 5.2 `authorize`

The input is an authorization's query, given to `Issuer::authorize`. Beyond running to an answer:

- **an `Authorization`** names a registered client, carries that client's redirect URI exactly, a challenge of 43 URL-safe bytes, and a state and a nonce within `state_bytes`;
- **a refusal sent back** (`Refusal::Back`) has a location that begins with the named client's registered redirect URI, followed by `?` or `&`: no input sends a person anywhere else;
- **the same query** gives the same answer twice.

### 5.3 `token`

The input is three parts: the `Authorization` header's value up to the first LF, the `Content-Type` up to the second, and the body; an empty part is an absent header. Given to `Issuer::token_request`:

- **a `TokenRequest`** names a registered client, and its code is within `token_bytes`;
- **the secret is checked:** the same input is given to the second issuer, and a `TokenRequest` for the confidential client from both is a failure, since one of them holds another secret. A public client's from both is right.

### 5.4 `bearer`

The input is the `Authorization` header's value, given to `Issuer::bearer`. A token returned is non-empty, within `token_bytes`, and is the header after `Bearer`, in any case, and one space.

### 5.5 `state`

A round trip, the one target that writes its own query. Its first byte n splits the rest: the state is the next n bytes, the nonce the remainder. The target builds a valid authorization query for `client` with them, each value percent-encoded by an encoder of its own, and gives it to `authorize`:

- with both within `state_bytes`, the authorization carries exactly that state and nonce, and `Issuer::redirect` with a fixed code gives a location whose query, read back by the target's own decoder, holds that code and that state;
- with either past it, the answer is a refusal sent back with `invalid_request`, its state echoed only as section 4 of `skein/docs/design/oauth/issuer.md` says.

### 5.6 Seeds and dictionary

- **Seeds** in `fuzz/seeds/<target>/`, small text files written once from the step tests' fixtures (`skein/crates/skein-oauth-issuer/src/tests.rs`): a valid query and its refusals; a token request by Basic and by the body, a public client's, and their refusals; bearer headers; and state pairs.
- **`fuzz/oauth.dict`:** each parameter's name with its `=`, `&`, `%2F`, `%3A`, `S256`, `code`, `openid`, `authorization_code`, `Basic `, `Bearer `, `application/x-www-form-urlencoded`, and the fixture clients' ids.

## 6. A run: `tools/fuzz/run`

### 6.1 The command

`tools/fuzz/run [--target PACKAGE:NAME]... [--seconds N] [--jobs N] [--corpus DIR] [--out DIR]`, from the checkout root. Its targets, their packages, seeds, dictionaries and longest input are its table, `tools/fuzz/targets.toml`; by default it runs them all.

- **`--seconds N`:** each target's time, 600 by default.
- **`--jobs N`:** how many targets run at once, one process each; 1 by default.
- **`--corpus DIR`:** the corpora a run starts from and grows, `DIR/<target>/`, the caller's to keep between runs; a fresh one under `--out` by default.
- **`--out DIR`:** absent or empty; by default a fresh `fuzz/<UTC time>-<pid>` beneath Cargo's target directory, printed first.
- **Refused, exit 2, before anything runs:** an invalid invocation; `cargo fuzz` absent or of another version than the one its design pins; `llvm-tools` absent for the pinned toolchain; a checkout whose tracked files differ from its commit, since a finding must replay at its commit, as a campaign refuses one (`tools/tiers/campaign.md`, 2).

### 6.2 What it does

1. **Builds** each package's targets with `cargo fuzz build --fuzz-dir PACKAGE`: release, AddressSanitizer, the pinned nightly.
2. **Seeds** each corpus: each seed file read from its directory, the HTTP targets' led by eight zero bytes, written under `--out`.
3. **Replays the seeds** through each target before fuzzing. A seed that fails is a **seed failure**, reported apart from findings: the target or the code beneath it has drifted.
4. **Runs** each target for its seconds with its dictionary and libFuzzer's limits: `-max_len=65536`, `-timeout=10`, `-malloc_limit_mb=256`, `-rss_limit_mb=2048`, and `-artifact_prefix` under `--out`. cargo-fuzz's own corpus and artifact directories, inside the package, are never used. These limits and the default 600 seconds are the draft's proposals, which the user took until the first runs give measurements (2026-12-05); the figures are the user's.
5. **Replays each crash, timeout and out-of-memory alone** at the same build. Failing again, its input is a finding's; it is minimised with `cargo fuzz tmin`. Passing alone, it is reported as a target that doesn't replay.
6. **Measures coverage:** `cargo fuzz coverage` over each target's final corpus, read with `llvm-cov` from the pinned toolchain's `llvm-tools`, restricted to the fuzzed crate's sources (`skein-http`'s for the HTTP targets, `skein-oauth-issuer`'s for the issuer's). Each function no input entered is listed by file and name: the target's **gaps**.

### 6.3 Findings

A finding is one signature: the target, the kind (crash, timeout, out-of-memory), and the failure's first line with its digits read as `N`, the campaign's rule (`tools/tiers/campaign.md`, 5). It keeps its smallest input and how to replay it: `cargo fuzz run --fuzz-dir PACKAGE NAME INPUT`.

### 6.4 Its files and exit

- **`fuzz.json` and `summary.txt`** under `--out`, rewritten as each target ends, so that a run cut short keeps the targets it finished. For each target: its seconds, executions and executions per second; its corpus's size; libFuzzer's last coverage and feature counts; its findings and seed failures; and its gaps.
- **`artifacts/<target>/`** holds each finding's inputs, beside the corpus when it is fresh.
- **Exit:** 0 with no finding and no seed failure, 1 otherwise, 2 refused.

### 6.5 Its tests

`tools/fuzz/test_run.py`, as `tools/tiers`' tests: the table's checks, the refusals, the signature of recorded failures, and the reading of recorded libFuzzer and `llvm-cov` output, kept as fixtures. They run no fuzzer.

## 7. A finding, pinned

- **Fixed in the lowest tier that shows it** (`skein/docs/foundation/testing-strategy.md`, 9), and pinned there: an HTTP finding as a hostile transcript with its expectation, a request's under `transcripts/requests/` (`skein/docs/design/net/http/testing.md`, 2), or as a step test; an issuer finding as a step test in `skein/crates/skein-oauth-issuer/src/tests/`.
- **The nearest sweep is widened** where its draws couldn't reach the finding's kind, as an escape widens its world (`temper/docs/design/draft/fuzzy-campaigns.md`, 8).
- **The input's bytes go into the transcript or the test,** never as a committed crash file; the pinned case joins the target's seeds where they aren't the transcripts.

## 8. What it changes

- **Design:** `skein/docs/foundation/testing-strategy.md`, 6, gains where the targets live and that they run off the gate; its status's entry for section 6 narrows to the machines and decoders still without a target. `skein/docs/design/net/http/testing.md` gains a section for its targets, their inputs, checks and seeds. `skein/docs/design/oauth/issuer.md`, 9, gains its targets and their properties. `skein/docs/design/testing/layout.md`, 1, names each world's `fuzz/`. The command's design is new, a `design.md` beside it under `tools/fuzz/`: the command, its table, its pinned `cargo-fuzz` version, and its files.
- **Code:** the two worlds' `fuzz` modules, bins, seeds and dictionaries; the client sweep's drawing of exchanges moved into the world's library; `libfuzzer-sys` in the root's dependencies and the lock; `tools/fuzz/`.
- **Tools** a machine needs, which its operator installs: `cargo-fuzz` at the pinned version, wherever targets are built or run; `llvm-tools` for the pinned nightly, wherever a run measures coverage; a C++ compiler, wherever the workspace builds. AddressSanitizer's runtime comes with the pinned nightly's standard library on `x86_64-unknown-linux-gnu`, where runs happen.
- **Not changed:** the gate's steps, the suites, `tools/tiers/budgets.toml`, the campaigns, and every crate under `skein/crates/`.

## 9. The milestone

1. **The issuer's targets:** `libfuzzer-sys` in the workspace; the issuer world's `fuzz` module with the fixture issuer and four bodies; four bins; seeds and dictionary; the lint question of section 3 answered. Its check: the gate's clippy and the issuer world's suite, `cargo fuzz build --fuzz-dir skein/tests/oauth-issuer`, and each target over its seeds alone with `-runs=0`, which runs the seeds and nothing more. It measures the C++ build's cost.
2. **The HTTP targets:** the world's `fuzz` module and three bodies, the client's drawing of exchanges moved, three bins, the event seeds and the dictionary. Its check as the first's, over `skein/tests/http`.
3. **The run and the design:** `tools/fuzz/` with its table, design and tests, and the design text of section 8. Its last check is one short run of every target, 60 seconds each, about seven minutes in all, whose summary goes in the goal's report: nothing else shows the instrumentation, the sanitizer and the report working end to end. `AGENTS.md`, 5 runs only the focused and fuzzy suites while a plan is built; this run is the user's exception (2026-12-05), and the milestone runs no other. A finding it makes goes in the report for the user to route, as a campaign's do (`tools/tiers/campaign.md`, 5), and doesn't hold the goal back; a target that doesn't build, a seed failure, or a run that doesn't write its report does.

The goals run in that order: the second takes the first's dependency, and the third runs both's targets.

## 10. Not in this draft

- **Evidence for a sceptical reader:** a dated run with its commit, CPU-hours and findings, published once findings are fixed and pinned. The user's next step.
- **A schedule:** where runs happen, how long and how often, where the corpora persist between runs, and whether runs join the campaigns' builder (`tools/tiers/campaign.md`, 8).
- **Filling the gaps** a run lists: by widening seeds and dictionaries, by new targets, or by agents taking each gap as work.
- **More targets,** each in its world by this draft's pattern: `skein-oauth`'s callback, token answer and ID token; `skein-json`, against `skein-json-kit`'s reference reader; `skein-deflate` and gzip; the codec decoders behind the browser's connection; the HTTP client's compressed bodies.
- **Step functions fuzzed with recorded event sequences** (`skein/docs/foundation/testing-strategy.md`, 6), and structure-aware inputs that draw the side above's plans from the fuzzer's bytes.

## Open questions

None: the user settled the draft's three on 2026-12-05, as sections 3, 6.2 and 9 say.
