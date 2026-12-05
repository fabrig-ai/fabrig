# design: status

2026-12-05. Where the fuzz run's code lags or departs from [design.md](design.md).

- **Departs:**
  - 2: the runner requires Linux x86-64, caps `--seconds` at 600, and caps builds and tool calls separately. It checks out-of-tree tool caches and uses an external temporary output directory with a `fuzz-` prefix. Refusals do not all use one line or identify the mismatched versions, missing tool path, or invalid table row as specified.
  - 3: the table uses explicit package-relative paths, not checkout-relative globs, so only reviewed committed blobs can become inputs. Staging caps each input at 64 KiB including its lead; targets are keyed by package and binary name, not by a globally unique binary name.
  - 4 and 5: one external AddressSanitizer build also instruments source coverage, so each target sees its listed files only once. The runner stages individual numbered files rather than a deduplicated corpus, runs the binary in file mode, and collects profiles from that same check. It reads LLVM coverage totals but not libFuzzer's execution, coverage or feature counts.
  - 5 and 6: the runner uses broader owner-review categories and stops the entire run at the first fixture failure. A wall timeout in the fixture check is treated as an owner-review outcome rather than a target error.
  - 7: the runner publishes its own status, outcome counts and issue fields, including rows for targets not run. It does not publish the specified run metadata, target fields or process return codes. Build errors use fixed labels so process output is not retained.
  - 8: the offline suite uses inline synthetic output and exercises the runner's current behavior. It has no separate fixture reader or tests for all the specified refusals, count extraction and continuation after a flagged target.
