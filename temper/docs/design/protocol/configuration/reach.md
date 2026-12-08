# Run confinement is not a configuration input

A deployment owner chooses which projects require confinement with the live `run-confinement` setting (`settings-kinds.md`, section 1). The engine puts the choice on the assignment. The worker, whether in a box or on a socket, builds the reach locally; the engine sends the mode, not the reach.

## 1. No file keys

Neither box nor worker `temper.toml` takes a `[reach]` table, even an empty one. There is no machine-path list, toolchain, cache, external scratch parent or worker-wide opt-in or opt-out. `init` and configuration help emit none of them. The file's ordinary unknown-key refusal applies to retired pre-release keys, with no format change or seeding of policy (`file-formats.md`, sections 3–4).

## 2. Readiness is local

The stock machine paths, their resolution, protected-directory and size checks, and worker-local scratch are the worker's (`../../domain/worker/reach.md`, sections 2–5). Linux startup prepares and probes that fence before admitting work; a fence-only failure leaves the worker available for unconfined assignments. `[test] restrict` is not a file key: a worker world supplies a probe failure directly. An edit does not rerun it.

## 3. Which starts are confined

Only an assignment for a project on the live list requires the fence. The default list is empty; tasks in no project are unconfined. Neither box startup, setup nor a serve flag selects the mode. An old `--confine` invocation is invalid. A deployment that needs confinement removes the retired inputs from its files and launchers and sets its projects **before admitting new work**. Changing the list does not contain work already assigned.

## 4. The worker account and its environment

An unconfined agent has the worker account's access. For a confined agent, the worker's own environment can point to an installed tool without granting access to it. Only the stock paths and the attempt's own grants determine access (`../../domain/worker/reach.md`, sections 2 and 7); a home install or a shared build cache gains no grant by being named on `PATH` or in another variable.

## 5. Later

Custom reaches and per-worker policy are outside the live project setting.
