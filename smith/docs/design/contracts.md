# smith's own files: contracts

Provisional, 2026-11-30. The shapes that the changes of smith's goal of `temper/docs/design/draft/own-files.execution.md`, section 1.2, share while they are built: the goal deletes this document as it lands, and no lasting document cites it. Where the corpus lives and who checks it is `protocol/events.md`, section 8, and `testing.md`, section 7.

## 1. The event goldens

- **Where they are:** `smith/testing/smith-events-fixtures/golden/v4/*.jsonl` and `smith/testing/smith-events-fixtures/golden/unsupported-v5.jsonl`, moved from `smith/crates/smith-events/golden/` with their bytes unchanged. smith-events keeps no `golden/` directory.
- **`smith_events_fixtures::golden`,** a public module of the kit:
  - `pub const V4: &[(&str, &str)]`: every file of `golden/v4/`, as its file stem (`failure_phase_head`) and its whole text, sorted by stem.
  - `pub fn v4(stem: &str) -> &'static str`: the text of `golden/v4/<stem>.jsonl`, from `V4`. A stem `V4` lacks panics, naming the stem.
  - `pub const UNSUPPORTED_V5: &str`: the text of `golden/unsupported-v5.jsonl`.

  A reader that wants bytes takes `.as_bytes()`. A test that embedded or read a golden by path takes it here, by the same stem.
- **`smith_events_fixtures::samples`,** a public module of the kit: the typed values the goldens are written from, moved whole from smith-codecs-world's `tests/suite/support/events.rs` and `tests/suite/support/events/`, each public function keeping its name and signature (`samples()`, `largest_samples(&Limits)` among them). smith-codecs-world's tests call them here.
- **The drift check** is the kit's own test: `V4` holds every file of `golden/v4/` and no other; each sample encodes to its golden's bytes at the frozen length and reads back to the same bytes, as smith-codecs-world's `event_records_and_every_listed_value_match_frozen_version_four_goldens` checked; with `SKEIN_CODEGEN_WRITE=1` it rewrites each sample's golden first. It finds its directory when it runs, `skein_scratch::paths::package()`, as the repository step's `fixture_paths` rule asks of a writer.

## 2. The shapes vocabulary

- `smith_shapes::VOCABULARY_TEXT: &str`: `smith/testing/smith-shapes/vocabulary.txt`, whole, in the form of `shapes.md`, section 5. `smith_shapes::VOCABULARY` stays the version, `"smith/3"`. A Rust test that read the file by path takes it here; `tools/shapes/` keeps its path.

## 3. The TLS root

- smith's packages take the public test root from `skein_tls_kit::pki::ROOT`, whose bytes are those of `smith/tests/protocol-llm/fixtures/root.der`. That file stays smith-protocol-llm-world's own, read by its own tests alone. A test that names the root by path writes these bytes into its scratch directory and names that file, keeping its path's form (absolute, or relative to the workspace it sets).
