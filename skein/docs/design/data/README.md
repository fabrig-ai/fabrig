# skein's data

## Purpose

The representations a service reads and writes, and the store it keeps
them in: JSON streams, TOML files a person writes, DEFLATE and gzip, and
an in-memory key-value store made durable on io's files. All of it is
step code under the strict subset, `no_std`, so a service's own steps
use it where no outside crate may run. Schemas and their codecs are the
[`codec/`](codec/README.md) sub-area.

## Ideas

- **JSON as tokens, by demand.** The tokenizer turns a stream into
  tokens, one per demand: `Next`, `Text(cap)` to keep a string up to a
  cap (past it, a `Long` token with the length alone), and `Skip` to
  scan a value unkept. An application decodes its own documents from the
  tokens with small state machines; nothing decodes into a generic tree.
- **The selective collector** keeps what a static filter names by path
  (`Value`, `Text`, `Into`, `Tagged` by a tag field's value, `Dispatch`,
  a lossy `Supplement`) and scans the rest. What it keeps goes up as a
  **compact document**: one text buffer and fixed-size tokens pointing
  into it, walked as the whole would be. `parse` and `Feed` read one
  whole buffer.
- **The sized writer:** the caller's one function runs twice on an
  `Encoder`, measuring, then writing escaped into a box of exactly that
  length. There is no value to build.
- **TOML 1.0, whole, in one shot:** a borrowed input to a `Document` of
  tables, keys and values, each with its line, or one `Refusal` with its
  line; nothing partial. Floats and dates stay checked text.
- **DEFLATE and gzip as pure functions:** `bound`, then `encode` (the
  fast level: one candidate, greedy) or `encode_best` (chains and lazy
  matching, near zlib's best) into room the caller sets aside; `decode`
  of exactly one stream or member into a list whose capacity is the most
  it grows to.
- **The store:** ordered byte keys to byte values, held in memory. A
  commit is a numbered batch of puts and erases, answered once durable;
  reads come from memory and see only durable commits. On disk: an
  append-only commit log in segments and **fuzzy snapshots**, written a
  chunk per step from a cursor while commits go on, the log replayed from
  the snapshot's start fixing what changed behind it. Its stored form is
  [`kv-files.md`](kv-files.md).
- **Around the store:** **payload logs**, large append-only records on
  disk beside it, their committed length a row of the map; the **census**,
  counts by keyspace and by a value's version head, kept as the map
  changes; **holds**, which keep the files naming a commit while an owner
  links or copies them; an asked **snapshot** before a settled stop;
  `Store::memory` for tests, which may keep checked reads.

## Invariants

- Every input is bounded by its caller's limits: nesting in a bounded
  stack, never recursion; strings, numbers, documents, entries, keys,
  values and commits under maxima. Past one is a refusal that says which,
  never a partial result.
- A JSON value skipped is still checked: a filter changes what is kept,
  never what is accepted. A field the filter names, given twice, fails.
- Errors at one byte are decided in a fixed order, so the outcome does
  not depend on how the bytes were cut. A position (offset, line, column)
  is asked for, and names where the fault starts.
- No floats: JSON numbers go up as validated text. The writer refuses
  text that is not UTF-8.
- One input, one output: each DEFLATE level and gzip member is
  deterministic, within `bound`. gzip reads no flags: a name, comment,
  extra field or header CRC is refused.
- A commit is applied to the map only once synced; a failed sync stops
  the store, which recovers from the disk as at a start. Numbers are
  contiguous from one.
- The store pays for what it holds, not for its limits: reads follow what
  a file holds up to `CHUNK_TARGET`, chunks pack to it, and the snapshot
  trigger follows the live map (twice it, at least `SNAPSHOT_FLOOR`, at
  most `Limits::snapshot_after`). Limits are ceilings and admission.
- Refusals happen at the entrance, before anything is written, as bounded
  data, never a key's or a value's bytes.
- `Close` starts no snapshot; nothing of the census or a hold is written.

## Edges

- **lib** gives the stack, queues, streams and `Intake`; **io's file
  requests** (`skein_io::file`) carry the store's disk work, and its fake
  machine models what a crash keeps.
- **JSON** sits in a connection's stack over HTTP bodies and server-sent
  events: skein-llm, skein-forge, skein-mcp, skein-oauth, the fakes, and
  smith's, jig's and hearth's protocol crates.
- **TOML** is read by temper's `.temper/` and ways readers, which own
  what each key means.
- **DEFLATE** compresses payload log records and request bodies, the
  bundler's forms (best level, gzip) and skein-forge's ZIP entries.
- **The store** serves jig's store (checkpoints by holds, task logs as
  payload logs, the census) and temper's engine; the census reads a
  value's first two bytes as a codec's version head.

## Decisions

- Tokens, not documents: an application's types come from its own small
  machines; serde, traits and procedural macros stay out.
- Selection by a static path filter, decided as each value arrives:
  collecting all and discarding later sizes memory by what a peer echoes.
- One text buffer allocated at the limit, held for the tokenizer's life.
- A string past its cap is a length, not a failure, so a caller can tell
  a value was too large without holding it.
- UTF-8 checked by the tokenizer's own code in the pass that unescapes;
  a plain run moves whole, never a call per byte.
- One JSON document per stream, read to its end.
- Two DEFLATE levels as two functions: one level would make the store or
  the bundle pay; the outside `flate2` was dropped at the user's ask.
- The store is the dataset in memory with a log and snapshots, not redb
  on the loop: redb would need a virtual file and a persistence machine
  replaying its calls, with crash safety resting on redb's call
  patterns, where a log and snapshots are tested by crashing at every
  operation.
- A fuzzy snapshot, not a frozen copy, so memory never doubles; the
  snapshot ceiling bounds a crash's replay, at the price of rewriting a
  map far past it many times.
- `CHUNK_TARGET` (1 MiB) is the store's constant, not a limit: it sizes
  a working buffer, not what a deployment admits.
- A snapshot is its own request, not a close that snapshots: an upgrade's
  close must leave its files as they are.
- Keep checked payload decodes only in the memory store: a directory's
  bytes can change under it. On disk, read hits protect open payload log
  handles from one-pass scans without skipping frame checks.

## In the code

- `skein-json`: `tokenizer` (with `Feed`), `collector` (`Filter`, `Keep`),
  `Document`, `parse`, `writer::Encoder`, each with its `*_bound`.
  `skein/testing/skein-json-kit`: the reference reader and the generator;
  the world is `skein/tests/json`.
- `skein-toml`: `parse`, `Document`, `Limits`, `without_root_keys`;
  `skein/tests/toml`.
- `skein-deflate`: `bound`, `encode`, `encode_best`, `decode`; its `gzip`
  module the same four.
- `skein-kv`: `Store` (`down`, `up`, `fire`), `Request`, `Event`,
  `Refusal`, `Limits`, `KeyWriter`, `CensusRule`, `LogRule`; the world
  is `skein/tests/kv`, with its golden files.

## Contracts

- [`kv-files.md`](kv-files.md): the store's directory, commit frames,
  snapshots, payload log frames and recovery.

## Open questions

- JSON codecs generated from schemas, as `codec/` writes binary ones, if
  decoding by hand hurts; the same schema could write a collector filter.
- Whether the JSON writer offers to replace what is not UTF-8.
- Whether a collector over one whole buffer gets a feed of its own.
- Further cost work on borrowed JSON's per-byte path.
- TOML 1.1 forms are refused until a reader needs one.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
