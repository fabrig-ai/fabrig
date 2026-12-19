# LLM calls

## Purpose

skein's kit for calling a model: OpenAI's public Responses API and Anthropic's Messages API. `skein-llm` drives one call over a stream its owner supplies; `skein-llm-connection` runs calls end to end for a protocol layer: it connects, runs TLS, pools connections, arms deadlines and makes calls wait their turn. It serves smith's, jig's and temper's protocol layers, which translate their own vocabulary and write no connection code. It knows no service's domain, tools or credentials store, and ships no model catalogue.

## Ideas

- **One call, one terminal:** `Completed`, `Failed` or `Cancelled`. The owner asks with `Next` for one delta, block or completion; nothing is read past what was asked for.
- **A neutral vocabulary:** prompts, messages, blocks, tools, tool choice, affinity, speed and usage name no provider; two dialects render it. A provider's metadata travels as tagged opaque `Replay`, which an application keeps as an envelope.
- **A credential** is a value and its scheme, bearer or key, with no account id, and is optional for an endpoint that takes none. The caller obtains and renews it; sign-in is skein's oauth area's.
- **Per-call outcomes are not failures:** a call too large to keep (`Oversize`), one the provider cut at its output cap (`Cut`), a reasoning item dropped under the owner's opt-in (`Dropped`). The completion completes; neither of the first two is a call, and the caller tells the model.
- **Typed failures:** a class, evidence of how far the call went (unsent, possibly sent, a response with its status), the provider's report (code, request id, field) and a clipped detail. A local limit names itself and its bound; a timeout names its deadline; a cut exchange is `Unavailable`.
- **A rate limit's wait** is the head's `retry-after`, else the error's reset fields, else the figure the message gives after `try again in` (a Go duration, or one number and a spelled unit), else the window it names after `per` (`per min` is a minute), else zero. Never a guess; `Exhausted` takes a reset from the fields alone.
- **Admission names its cause:** `prepare` measures the whole request before allocating its body and refuses `Invalid`, `Unsupported` or `Limit`, each by a fixed cause name (lowercase letters and hyphens, at most `CAUSE_BYTES`, none given twice) that owners report.
- **Limits are derived** from a few declared quantities, per route, with checked arithmetic ([`wire.md`](wire.md)).
- **Retained, not buffered:** events decode as they stream, keeping only what the dialect reads; echoes are scanned and counted.
- **A stable prefix:** encoding is byte-deterministic, so a conversation that only appends sends requests that only grow; OpenAI routes by the prompt's affinity, Anthropic's cache markers sit where the prompt's shape puts them.
- **The connection component:** endpoints are configuration (address, TLS or loopback plaintext, route, limits); a bounded pool per endpoint, one call per connection; an admitted call waits for a connection and for room in one memory pool, in arrival order; five deadlines (connect, handshake, head, idle, whole) armed by phase; each terminal carries the call's measures.
- **A list** of a route's models is one request on its own connection (`list::Exchange`), no call.

## Invariants

- Every accepted call ends with exactly one terminal; a refused one starts nothing and gets none. A component says `closed` once, last.
- The client keeps no timer and retries nothing, and never moves a call between a plan's token and a key.
- A credential lives no longer than its call: never on a connection, in a `Debug`, a report or a replay.
- Usage never fails a completion: `None` is unreported, zero a report of zero.
- Each call reserves its measured request and its receiving bound at admission; a full pool makes it wait, a reservation past the whole pool is refused.
- A wait counts against the whole deadline alone. Pings and unknown events re-arm neither idle nor the largest gap.
- The owner's close drains: new calls refused, idle connections closed, busy ones after their call; abort cancels every call. A closing connection has no deadline of the component's own.

## Edges

- **skein:** `skein-http` (client, SSE), `skein-json` (tokenizer, selective collector, documents), `skein-deflate` (gzip), and for the component `skein-io`, `skein-tls` and `skein-link`.
- **Owners:** smith's LLM protocol layer and replay codec, jig's transcripts, temper's box and fakes; smith's shell and temper's fakes read a route's list.
- **skein's fake LLM peer** answers the client in worlds; it derives the same limits and decodes requests with the dialects' own decoders and bounds.

## Decisions

- A composition crate over HTTP, SSE and JSON, not one primitive machine.
- Counts are declared: tables allocate their capacity, and derived counts reached a million items.
- The encoder writes from borrowed values, no compact copies.
- Response-head bounds are four times the largest capture, at least 16 KiB and 128 fields; error body and report bounds are policy.
- `Only` renders `Auto` on both routes: Anthropic's forcing choices mean something else.
- Anthropic's thinking is always adaptive and sampling settings never sent: current models refuse the rest.
- Responses sends the whole context with `store:false`, one rendering for key and plan, the affinity also in `session_id`, which kept a run's cache hits.
- Responses sends `text.verbosity` `low` on every request: no reason recorded.
- gzip only while both copies fit the request bound, so the largest reservation is the same on every route.
- A rate limit reads the provider's words: OpenAI's tokens-per-minute refusal comes inside a 200 stream with no field to tell its wait.
- `wire::Output<P>` is the one generic item: the dialects' `Part`s differ.
- `Client` matches its state inside one function per event and keeps its machines, upload and outcome beside `State`; a connection keeps `waiting` and `reservation` beside `Phase`: both stand until a debt item names them.
- Rendered bodies may be kept on request for a development deployment.

## In the code

- `skein-llm`: `client` (`Client`, `prepare`, `down`, `up`), `types`, `derive`, `dialect`, `openai`, `anthropic`, `translate`, `wire` (`failure`, `limits`), `replay`, `list`.
- `skein-llm-connection`: `Component`, `Endpoint`, `call`, `deadlines`, `limits::valid`, `list::Exchange`.
- Worlds: `skein/tests/llm` (`skein-llm-world`: focused, fuzzy and live suites) and `skein/tests/llm-connection` (protocol and simulated worlds); `skein-llm-kit` holds their fixtures and faces of the fake.

## Contracts

- [`wire.md`](wire.md): the bounds, both routes' wire forms and failure classes, a provider's list and the replay envelope.

## Open questions

- Whether Responses counts `cache_write_tokens` within `input_tokens`.
- `TOKEN_BYTES` and the smallest items, against fresh captures.
- The public route's head bound, until a capture sets it.
- `Only` on OpenAI with a plan's token, awaiting a live test.
- Whether the plan's usage limit gives a reset; Anthropic's spent-credit shape.
- Anthropic's lookback (a third marker) and cache lifetime.
- Calls past the declared count as per-call outcomes.
- Reading the head's rate-limit reset headers.
- Sharing `list::Exchange`'s shape with oauth's; resolving names again; proxies and HTTP/2; fairness in the memory pool.
- Unbuilt work: [`unbuilt.md`](unbuilt.md).
