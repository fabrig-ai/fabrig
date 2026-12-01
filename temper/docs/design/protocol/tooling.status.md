# tooling: status

2026-12-01. Where temper's code lags or departs from [tooling.md](tooling.md).






- **Not yet:** 1, 3 to 6: the `prepare` and `key` commands and their
  contract (`../domain/worker/jobs.md`): no project names one, and the
  worker's prepare kind is temper's own alone, with no key kind,
  though the job capability that would run them is built
  (`temper-worker-domain-tooling`). 2: the project's `prepare_timeout`
  bounds no command: a command's time is its job's deadline. 6:
  `conflict_files` is no limit, on `files`, `settled` or `left`.
- **Not yet:** 1, 4 (SETTLED, a conflict's `left`), 4.1 (*In a prepare job*) and 4.3: temper's own prepare running `pre-merge` and `merge` on a conflicting member and writing what they settled or why they left it [in flight: change 29780]
- **Not yet:** 4 (`hooks`, and the result's `settled` and `left` read): the engine asking for the hooks and keeping what the job reports [in flight: change 29782]
- **Departs:** 2: every command's `PATH` is `/usr/local/bin:/usr/bin:/bin`, and 6:
  `tooling_file_bytes` and `tooling_log_bytes` are 1 MiB and 64 KiB, the
  small profile's constants with no override
  (`temper/crates/temper-service/src/limits.rs`, `tooling`), because the
  worker's configuration has no member for them (`configuration/worker.md`, section 1 and `configuration/limits.md`
  ), which `tooling.md`, section 7 leaves open: the merge kind, the
  first built, keeps the profile's constants. 3: a job's
  directory is its checkout's, each repository at `<name>/`, the home
  the repository its items name `home`, and none under `repos/`
  (`temper/crates/temper-worker-domain/src/jobs.rs`), because the
  checkout lays a workspace's repositories out by name
  (`../domain/worker/checkouts.md`) and no kind built needs `repos/`.
