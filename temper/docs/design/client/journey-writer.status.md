# journey-writer: status

2026-11-27. Where temper's code lags or departs from [journey-writer.md](journey-writer.md).

- **Not yet:**
  - 2: `temper-client-walk pages` selects directories whose `walk`
    starts with `walk 2` and leaves other directories untouched. It
    does not remove a directory's numbered pages when it has no `walk`.
    The selection is `temper/crates/temper-client-walk-tool/src/lib.rs`'s;
    `pages_removes_recording_and_preserves_unmoved_and_stopped_journeys`
    in that crate's `tests/suite/main.rs` holds the preservation.
  - 3, 4.1 and 7: the run is `temper/scripts/journey-pages.sh`, a `cargo run` wrapper, and the binary's tests run the wrappers through a fake cargo [in flight: change 24617].
