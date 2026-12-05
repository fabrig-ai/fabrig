# fuzz-targets: status

2026-12-05. Where the design lags or departs from [fuzz-targets.md](fuzz-targets.md).

- **Design departs:**
  - 5.5: the `state` target checks a third case beside the draft's two. Its nonce is the rest of the input, which no bound limits, so a long one takes the query past `request_bytes`, and that query is refused `Malformed` before its state is read (`skein/docs/design/oauth/issuer.md`, 4). The draft's two cases hold for a query within the bound. An empty state or nonce is an absent one, as that section says, so the authorization holds none. Decided by the issuer goal's designer, 2026-12-05: the draft's input bounds no nonce, and its intent, that a state survives, holds.
  - 6.2: the run calls `cargo fuzz build` alone of cargo-fuzz's commands, and runs the binaries it builds itself, with the flags `run`, `tmin` and `coverage` give them (`tools/fuzz/design.md`, 2 and 4): those three make `artifacts/<target>/` or `coverage/<target>/` in the package, against 6.1's "writes nothing in the worktree". A crash is minimised by libFuzzer's `-minimize_crash`, as `tmin` does, and coverage measured by a build with `-Cinstrument-coverage`, as `coverage` makes. Decided by the run goal's designer, 2026-12-05: the draft's two lines conflict, and its intent, a run that leaves the worktree as it was, holds.
  - 6.3: a leak is a kind of its own beside the draft's crash, timeout and out-of-memory, as libFuzzer writes it (`leak-`), since LeakSanitizer runs with AddressSanitizer (`tools/fuzz/design.md`, 5). Decided by the run goal's designer, 2026-12-05.
