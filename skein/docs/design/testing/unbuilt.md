# Testing skein: unbuilt

What skein's old testing documents asked for and the code doesn't build, one line each, with the document it came from: the testing README, the simulator, world, inspection, sweeps, conformance, service-tiers, layout and browser documents, and their status files. The examples document and the checks, world, sweeps, inspection and browser vocabulary and operations status files named no gap.

## The simulator and the fake machine

- The simulator's tree metadata records beyond hard links (modes, owners, times, attributes) and its filesystem records, with their disk faults and what a power loss keeps of them. (simulator document; its status file)
- Cgroups in the simulator: a hierarchy that follows the fork and that no process group escapes, a contained spawn handed to the fake machine with what it asked for, failing at a stage the world chooses, and their faults. (simulator document; its status file)
- The minimal fake machine's metadata: modes up to `0o7777`, each entry's group, its times and its attributes. (testing README; its status file)
- The minimal fake machine's answers off btrfs: every subvolume call refused `NotSupported`, and its filesystem's status naming a filesystem that is not btrfs, as Linux answers. (testing README; its status file)
- The minimal fake machine's tree programs: one that starts a descendant which leaves its group with `setsid` and outlives it, and one that forks a child each time it is signalled. (testing README; its status file)
- The reach probe's report of a contained tree from inside it, on the ring: its ids and groups, its hostname, its network's interfaces, the processes in its `/proc` and its rlimits. (testing README; its status file)

## Conformance

- Conformance scenarios for tree metadata, filesystem operations and btrfs subvolumes (run on the ring alone, and by a service whose fake machine models btrfs), cgroups and contained trees. (conformance document; its status file)

## Sweeps and inspection

- Moving the worlds that still seed their own way to the seed's independent streams, each with its own goal's sweeps. (sweeps document)
- Moving the fuzzy sweeps that still loop over their own seeds to the cases seam, world by world, so that campaigns run them. (sweeps document; testing README)
- Each world's digest of what its case drew, given to the sweep's `input` so that a replay at two commits tells whether the case drew the same input. (sweeps document)
- A sweep asking a campaign for more cases than its gate seeds, with the first sweep that needs it. (sweeps document)
- A replay naming one part of a test that runs several sweeps; today a replay runs its seed once in each sweep of the test. (sweeps document)
- A sweep's report of its coverage: each check's finding kinds over its seeds. (sweeps document; inspection document)
- A quiet-point hook in the world harness's own loop, for a world on it that calls the inspection checks. (inspection document)

## Costs and layout

- Counting allocations, never comparing addresses, in the reuse checks of lib's reused list and skein-ui's reused tree storage. (service-tiers document; its status file)
- The focused cost-saving proof and the suite's CPU-margin proof; selected instruction ratios establish neither. (testing README; its status file)
- Step tests moved into `src/tests.rs` and `src/tests/`: `skein-shell`'s listener tests loaded through `#[path]`, the other crates' sibling `*_tests.rs` files, and `skein-llm`'s and other crates' inline test modules. (layout document's status file)
- The debt-24 request's test lines brought below its plan's start: forge-connection's crate tests with their shared fixtures, its machine world with the forge kit, and `tests/boundary`. (layout document's status file)

## Questions

- Question: whether `skein-world` keeps fencing its items `cfg(unix)`, though the crate is native on Linux and macOS and no reason is recorded. (testing README's and service-tiers document's status files)
- Question: whether each caller's switch to one-process runs is followed by measuring suite CPU per process; per-test CPU in a shared process isn't measured. (testing README)
- Question: whether the further scenario and product costs (KV's CRC-32C and row copying, LLM replay conversion, real TLS and RSA, HTTP byte and chunk decoding, protocol and conformance pattern generation, GitHub transcript and secret checks, fail-stop symbolization, admission scans, LRU operations, KV duplicate-key scans, Huffman's reference sorting) are cut, each keeping the same bytes, refusals, reports, waits and ceilings, with a profile of its cause first. (testing README)
- Question: how to measure the process worlds' instructions completely, since the profiler leaves their process operations uncounted. (testing README)
- Question: how to isolate a test's process startup cost before its body. (testing README)
- Question: further folds of table tests and their row diagnostics; default, no fold weakens the rules to reach a suite-margin target, and a table stops at its first failing row. (testing README)
- Question: whether the counting allocator's remaining per-allocation cost is cut further, within the overcount its meter's merged highs allow. (testing README)
- Question: whether a build override takes on the deployment worlds' allocation-header and fork costs; it is the user's decision. (testing README)
- Question: what cost work follows for product work, a world's own fixtures and process startup, beyond the shared world helpers. (testing README)
- Question: how a world that joins two services' layers in one thread, handing a box from one to the other, counts the hand-off in each service's heap. (testing README)
- Question: whether a fixtures crate, `skein-forge-fixtures`, replaces the forge dialect world's copy of the crate's admitted fixture; default, the copy stays. (testing README)
- Question: whether the echo's end-to-end `ClientHost`, which repeats the process host's arms, moves to a kit; default, the copy stays. (testing README)
- Question: whether the forge machine world's fixed cut sweeps move to a binary of their own, so that its seeded shards take part in campaigns. (testing README)
- Question: whether the fake peers' and temper's forge protocol world's helpers that repeat the forge kit's fixtures join it; default, they stay until a debt item names them. (testing README)
- Question: whether the simulated world's crate keeps its name, `skein-sim-world`, beside the harness's `skein-world`. (world document)
- Question: whether the browser kit carries every content quad of a wrapped text node; default, a seen element's rectangle keeps the first. (browser document)
- Question: whether Chromium's own sandbox runs under a service's containment, or the real loop's sandbox stands in for it. (browser document)
- Question: whether the browser kit reports a page's frames' and workers' requests, and a request's headers, status or timing; default, none until a test needs them. (browser document)
- Question: whether the browser kit drives other browsers, which would need WebDriver BiDi, a second wire, if a bug ever shows only there. (browser document)
- Question: whether text is matched by pattern beyond words, case folded or a number or time by its shape, should words in a name prove too strict. (browser document)
