# The playground world's native heap

These are native counting-allocator bytes, not browser memory or resident size.
The playground binary's test holds the service and prepared schema bounds
from "Prepared worker wires at start" below, with a quarter's margin without
loosening the service's start peak. The fake disk's start bound uses the
2026-12-06 "Chat cards at start" table. The other nonservice regression bounds
retain their 2026-11-12 figures with a quarter's margin
([playground.md, section 9](../design/playground.md)). Sections 8 and 11 leave
the memory's bar itself to the user.

## Commands and scope

From the repository root, with seed 7, the epoch wall clock, calm simulator,
and trace off:

```sh
TEMPER_INTERNAL_BUNDLE=none tools/tiers/test -p temper-playground-world --test memory -E 'test(=story_as_world_at_its_first_step_and_start)' --no-capture </dev/null
cargo nextest run -p temper-one-process-world --test memory --run-ignored only --no-capture </dev/null
```

The playground measurement passes. The first step is one world step, including
one turn of every admitted process. Start is the first idle boundary with
nothing due now: 179 world steps in the status charter measurement. The two snapshots
use separate identical worlds, so each disk can be destroyed and its retained heap
measured separately.
The service process contains both engine and worker; they are not separate
process measurements. The visitor is admitted at both snapshots; no agent
runs before the visitor acts.

The test's `skein_sim_world::Meter` uses `skein_heap::Span` for admission,
process calls, release and restart. Held bytes accumulate signed net growth;
peak bytes are the largest held amount plus a call's transient growth.
Story A constructs peers before admission. A disposable identical `Start`
measures the bytes freed by each peer, while retaining the shared forge, and
charges those retained bytes once to the corresponding process at admission.
The shared forge is reported separately. Construction transients before
admission are outside the reported process peaks.

The fake disk is retained outside the world, then its last owner is dropped
under a span after the world is dropped. Its figure includes filesystem
metadata, file contents, durable copies and pending writes, rather than just
logical file lengths. Simulator bookkeeping, shared forge state and the
composition's standard-output capture stay outside process spans. Trace is off;
the composition still captures the sign-in line as its normal `step` does.

## Measured bytes

Measured 2026-11-03 (`date -u +%F`), on a builder, at commit
`79d1b7c27b20bce64fcc5e6b3e75c3db3732948e`. This historical table is retained
for comparison; the active service bounds follow the tables named above.

| Process | First step held | First step peak | Start held | Start peak | Story A high water |
|---|---:|---:|---:|---:|---|
| 0: service (engine + worker) | 122,754 | 160,247 | 186,163 | 190,459 | unmeasured: story A does not walk yet |
| 1: fake LLM | 27,219 | 27,219 | 27,955 | 27,955 | unmeasured: story A does not walk yet |
| 2: fake forge HTTP | 29,570 | 29,570 | 30,311 | 30,355 | unmeasured: story A does not walk yet |
| 3: hosted git | not admitted | not admitted | 3,050 | 8,215 | unmeasured: story A does not walk yet |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 8,778 | 43,539 |
| Shared forge before start | 6,981 | not separately measured at start |

Measured 2026-11-08 (`date -u +%F`), on a builder, at trunk commit
`2c7e0d079e92266a03d667dba08dca3fd52ca062`. This historical table is retained for comparison; the service's bounds now follow the
2026-11-13 table below. Start took 147 world steps. The visitor is process 3, so four processes are measured at
the first step and five at start, with hosted git now process 4. The bounds
are keyed by the test's process names, including `visitor` and `git`.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 144,717 | 226,963 | 239,146 | 285,982 |
| 1: fake LLM | 27,449 | 27,449 | 28,185 | 28,185 |
| 2: fake forge HTTP | 30,002 | 30,002 | 30,743 | 30,787 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,410 | 5,952 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,393 | 124,117 |
| Shared forge before start | 6,981 | not separately measured at start |

Measured 2026-11-12 (`date -u +%F`), on a builder, from the stock-charter
source at commit `a983a9a0aff2d8d51333bd917164fedeefe61e35`. This table is
retained as history. All figures came from one run of the focused
`story_as_world_at_its_first_step_and_start` test, with its regression
comparisons suspended for measurement and then restored against this table
at `figure + figure / 4`. Start took 150 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 206,908 | 340,891 | 341,137 | 450,031 |
| 1: fake LLM | 27,449 | 27,449 | 28,185 | 28,185 |
| 2: fake forge HTTP | 30,130 | 30,130 | 30,871 | 30,915 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,450 | 5,989 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,393 | 216,638 |
| Shared forge before start | 7,061 | not separately measured at start |

The stock's five files contain 31,630 bytes. Their assembled instructions,
including the parts' joining blank lines, hold 33,185 bytes across the goal
and implementer charters, up from 11,451 bytes. Service held growth is
62,191 bytes at the first step and 101,991 bytes at start, much more than the
21,734-byte text growth: this points to multiple owned copies of the text,
not one copy. These snapshots do not attribute each allocation to a copy.

The earlier service table was measured 2026-11-13 (`date -u`), on a builder, from source commit
`157d31cc0c709e45cd720859f78706992c613e6c` on `temper62287/c2316`.
Every figure below came from one run of
`story_as_world_at_its_first_step_and_start`, with comparisons suspended
only for measurement and restored afterwards. First step takes one world
step; start takes 159 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 264,685 | 419,385 | 478,318 | 605,314 |
| 1: fake LLM | 27,585 | 27,585 | 28,321 | 28,321 |
| 2: fake forge HTTP | 30,394 | 30,394 | 31,135 | 31,179 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,450 | 5,990 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,393 | 249,617 |
| Shared forge before start | 7,229 | not separately measured at start |

The service's parsed bridges and roots at both ends add 20,518 held bytes
at the first step (244,167 to 264,685), isolated against an opaque-Application
control. Nonservice drift from the 2026-11-12 table came with the prerequisite
changes and is identical in that control: LLM +136, forge +264, shared forge
+168, git start peak +1, disk start +32,979 bytes. Only the service's ceilings
move: each measured figure plus a quarter, rounded up to two significant
digits, giving 340,000/530,000 bytes at the first step and 600,000/760,000
at start (held/peak). Every nonservice ceiling stays unchanged.

### Earlier service table: worker-wire v7

Measured 2026-11-13 (`date -u`), on `temper62476/c2513`, with
`temper-worker-wire` 7, keeping versions 5 and 6 and their bridges. Every
figure in this table came from one run of
`story_as_world_at_its_first_step_and_start`, with only the service's
regression comparisons suspended for measurement and restored afterwards.
First step takes one world step; start takes 159 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 335,856 | 551,403 | 552,917 | 676,965 |
| 1: fake LLM | 27,585 | 27,585 | 28,321 | 28,321 |
| 2: fake forge HTTP | 30,394 | 30,394 | 31,135 | 31,179 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,450 | 5,991 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,393 | 250,419 |
| Shared forge before start | 7,229 | not separately measured at start |

The same opaque-Application control, with temper's parsed bridge and roots
removed but its wire statement unchanged, measures service held/peak at
245,460/461,007 bytes at the first step and 462,521/586,569 at start. Parsed
bridges and roots account for 90,396 bytes in each figure. Against the
earlier control's 20,518 first-step held bytes, that is 69,878 more bytes
for the additional kept version, forward/reverse plans and roots. The
remaining 1,293 bytes of first-step held growth also occur in the opaque
control. The measurement control is removed after the comparison.

Only the exceeded service first-step peak ceiling moves: 551,403 plus a
quarter is 689,253.75, rounded up to two significant digits gives 690,000
bytes, replacing 530,000. The service's first-step held and start held/peak
ceilings remain 340,000 and 600,000/760,000. Nonservice figures are identical
in the opaque control. Against the earlier table, git's start peak is one
byte higher and the fake disk's start retained heap is 802 bytes higher;
both remain within their unchanged ceilings. No runtime limit changes.

### Earlier service table: worker-wire v8

Measured 2026-11-14 (`date -u`), on `temper62476/g2476` after main's
landing-history H1 merged into it, with `temper-worker-wire` 8, keeping
versions 5, 6 and 7 and their bridges, where main keeps 5 and 6 under 7.
Every figure in this table came from one run of
`story_as_world_at_its_first_step_and_start`, with comparisons suspended
only for measurement and restored afterwards. First step takes one world
step; start takes 159 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 368,044 | 583,291 | 586,129 | 710,081 |
| 1: fake LLM | 27,585 | 27,585 | 28,321 | 28,321 |
| 2: fake forge HTTP | 30,394 | 30,394 | 31,135 | 31,179 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,450 | 5,991 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,393 | 250,451 |
| Shared forge before start | 7,229 | not separately measured at start |

Against the v7 table, the service grows 32,188 held and 31,888 peak bytes at
the first step and 33,212/33,116 at start; this run isolated no control, so
the growth is attributed to the further kept version and its bridge and
roots by the version count alone. Nonservice figures are unchanged but the
fake disk's start retained heap, 32 bytes higher.

Only the exceeded service first-step held ceiling moves: 368,044 plus a
quarter is 460,055, rounded up to two significant digits gives 470,000
bytes, replacing 340,000. The service's first-step peak stays 690,000 and
its start held/peak 600,000/760,000. No runtime limit changes.

### Earlier service table: worker-wire v9

Measured 2026-11-14 (`date -u`), on `temper62811/c2819`, with
`temper-worker-wire` 9, keeping versions 5, 6, 7 and 8 and their bridges.
Every figure in this table came from one run of
`story_as_world_at_its_first_step_and_start`, with comparisons suspended
only for measurement and restored afterwards. First step takes one world
step; start takes 159 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 412,064 | 627,215 | 630,245 | 754,101 |
| 1: fake LLM | 27,585 | 27,585 | 28,321 | 28,321 |
| 2: fake forge HTTP | 30,394 | 30,394 | 31,135 | 31,179 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,450 | 5,991 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,417 | 250,507 |
| Shared forge before start | 7,229 | not separately measured at start |

Against the v8 table, the service grows 44,020 held and 43,924 peak bytes at
the first step and 44,116 held and 44,020 peak bytes at start. This run
isolated no control, so the growth is attributed to the further kept
version, its bridge and roots, and the new results/kept shapes. Nonservice
figures are unchanged but the fake disk's retained heap, 24 bytes higher at
the first step and 56 bytes higher at start.

Only the exceeded service start held ceiling moves: 630,245 plus a quarter,
rounded up to two significant digits, gives 790,000 bytes, replacing 600,000.
Every other ceiling stays as it is. No runtime limit changes.

### Earlier service table: store-shape S4 merge

Measured 2026-11-14 (`date -u`), on `temper62826/g2826`, at saved commit
`088057bdab8395f39a98734e9fdeeed24fe6b8d1` with the merge resolutions.
Every figure came from one run of
`story_as_world_at_its_first_step_and_start`, with only service comparisons
suspended for measurement and restored afterwards. First step takes one
world step; start takes 159 world steps. The run reached both snapshots,
then failed the fake disk's start-retained comparison.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 444,564 | 724,525 | 3,806,964 | 4,260,593 |
| 1: fake LLM | 27,585 | 27,585 | 28,321 | 28,321 |
| 2: fake forge HTTP | 30,394 | 30,394 | 31,135 | 31,179 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,474 | 5,991 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,417 | 507,303 |
| Shared forge before start | 7,229 | not separately measured at start |

The merge combines registered layouts and jobs at open with the landed
schemas and bridges. This run isolated no control. Only exceeded service
ceilings move: first-step peak 724,525 plus a quarter rounds up to 910,000;
start held 3,806,964 plus a quarter rounds up to 4,800,000; start peak
4,260,593 plus a quarter rounds up to 5,400,000 bytes. First-step held
stays 470,000. No runtime limit changes.

The following one-process observation is the unbound 2026-11-08 measurement;
its ignored test has no active figures to repin. The one-process binary takes the same entry as
`temper/tests/one-process/tests/suite/story_a.rs`:
`world::run(fixtures::calm(fixtures::SEED), world::Story::PlaygroundA)`, with
`Memory::Checked` and trace off. The story walks all three requests in
44.8 simulated seconds. The memory measurement reaches the same end, then
fails the exact ownership check at process 0's drop: it frees 1,200,446 bytes
against 1,828,886 metered bytes. Its observer allocates shared referee store
records within the service's spans; extracting those records before the
process drops leaves their heap outside that drop. No outcome or peaks return,
so the memory test remains ignored and its high water is not yet bound
(`temper/docs/design/protocol/setup/playground/README.md`).
Measuring that figure needs a skein mechanism for a service world's observer
to keep its storage outside the process's span first
(`skein/docs/design/testing/service-tiers.md`, 1).

Measured 2026-11-12 (`date -u +%F`), on a builder, on branch
`temper6684/c748`. R2's stock charters' prompts/settings and the expanded
inventory account for the growth. The focused playground test replaces
only the exceeded service rows and fake disk's start row with these figures
plus a quarter; every other bound keeps the 2026-11-08 baseline. Start
now takes 150 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 187,703 | 295,333 | 306,622 | 391,748 |
| 1: fake LLM | 27,449 | 27,449 | 28,185 | 28,185 |
| 2: fake forge HTTP | 30,130 | 30,130 | 30,871 | 30,915 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,450 | 5,990 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,393 | 178,778 |
| Shared forge before start | 7,061 | not separately measured at start |

The one-process memory binary was run once by name with `--run-ignored only`.
It completed the three requests at 45.8 simulated seconds, then failed the
same exact-release check: process 0 freed 1,287,344 bytes against 1,863,104
metered bytes. It returned no high-water row, so that row remains unmeasured
and the test remains ignored; no one-process bound changed.

### Prepared schemas before start

Measured 2026-11-23 20:59:43 UTC (`date -u`), based on `temper613652/g13653`
at commit `48c8fa6549aea970a222bc91dce8efd89df4cf05` with the cache warm-up
and print in place. All existing comparisons stayed enabled for the focused
run of `story_as_world_at_its_first_step_and_start`. First step takes one
world step; start takes 171 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 308,974 | 703,789 | 781,983 | 1,107,604 |
| 1: fake LLM | 28,193 | 28,193 | 28,929 | 28,929 |
| 2: fake forge HTTP | 31,098 | 31,098 | 31,839 | 31,883 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,530 | 3,530 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 9,443 | 263,690 |
| Shared forge before start | 7,453 | not separately measured at start |
| Prepared schemas before start | 665,749 | not separately measured at start |

The test fills the process-wide cache under its own span before either world
is built, so the service's held bytes no longer carry the cache. Its retained
heap has a separate ceiling of 832,186 bytes (665,749 plus a quarter, using
integer division). No existing ceiling moves.

### Openings' kept wire texts

Measured 2026-11-24 21:48:45 UTC (`date -u`) at base commit
`bfabc197a419b8eae00cd0f40300a099ea8a15c1` in the focused run of
`story_as_world_at_its_first_step_and_start`. First step takes one world step;
start takes 174 world steps. Only the fake disk's start comparison failed.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 437,149 | 615,177 | 909,486 | 1,238,362 |
| 1: fake LLM | 28,193 | 28,193 | 28,929 | 28,929 |
| 2: fake forge HTTP | 31,098 | 31,098 | 31,839 | 31,883 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: git | not admitted | not admitted | 3,530 | 3,530 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 4,509 | 294,162 |
| Shared forge before start | 7,453 | not separately measured at start |
| Prepared schemas before start | 710,148 | not separately measured at start |

The fake disk's retained heap at start grew from 263,690 bytes in the prepared
schemas table to 294,162 bytes because the openings v2 row keeps each worker's
wire texts on disk ([records.md, section 3](../../../jig/docs/design/protocol/store/records.md#3-the-format-row)).
Only the fake disk's start ceiling rises, to 367,702 bytes (294,162 plus a
quarter, using integer division). No other ceiling moves.

### Stored stock charters at start

Measured 2026-11-25 01:04:26 UTC (`date -u`), from `temper616964/g16966`
at commit `c51399b8ef6c9153e314813ec73b4c96b0d66441`. All comparisons stayed
on for the focused run of `story_as_world_at_its_first_step_and_start`.
First step takes one world step; start takes 181 world steps. The run
reached both snapshots, then failed the fake disk's start comparison.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 316,890 | 769,758 | 742,429 | 1,119,618 |
| 1: fake LLM | 28,193 | 28,193 | 28,929 | 28,929 |
| 2: fake forge HTTP | 31,098 | 31,098 | 31,839 | 31,883 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: hosted git | not admitted | not admitted | 3,530 | 3,530 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 4,509 | 270,963 |
| Shared forge before start | 7,453 | not separately measured at start |
| Prepared schemas before start | 711,824 | not separately measured at start |

The larger stock charters in the stored settings account for the rise past
the old bound: charter 5 grew by 550 bytes to 28,380, and the fake disk's
retained heap includes durable copies, not just logical file lengths. The
7,273-byte increase over the 2026-11-23 table is not a charter-only
comparison: the intervening fake-disk metadata packing commit
`fce5d990807ebb7b4fdc28f3d1e370046ea8ddab` reported 269,727 bytes at start
before the charter growth.

Only the fake disk's start bound moves: 270,963 plus a quarter, using
integer division, gives 338,703 bytes. The same focused test passes after
repinning, with the same measurements. No runtime limit changes.

With both the kept wire texts and the current stock charters, the focused
startup test measured 294,977 bytes of fake disk retention on 2026-11-25.
The tighter 338,703-byte bound still passes and stays in place.

### Fake disk at start after bounded waits

Measured 2026-11-25 UTC with the playground command above, comparing the
base `975bd2888e` with `78c985f0a4` before moving the ceiling. Both runs kept
all comparisons enabled and reached the first step after one world step
and start idle after 181. The base passed; only the disk's start comparison
failed on the branch.

| Snapshot | Measurement | Base bytes | Branch bytes |
|---|---|---:|---:|
| Before start | Prepared schemas retained | 711,346 | 716,053 |
| Before start | Shared forge retained | 7,453 | 7,453 |
| First step | Service held / peak | 315,274 / 768,108 | 315,530 / 768,108 |
| First step | Fake LLM held / peak | 28,193 / 28,193 | 28,193 / 28,193 |
| First step | Fake forge HTTP held / peak | 31,098 / 31,098 | 31,098 / 31,098 |
| First step | Visitor held / peak | 1,054 / 1,068 | 1,054 / 1,068 |
| First step | Fake disk retained | 4,509 | 4,509 |
| Start idle | Service held / peak | 740,363 / 1,117,706 | 741,734 / 1,122,422 |
| Start idle | Fake LLM held / peak | 28,929 / 28,929 | 28,929 / 28,929 |
| Start idle | Fake forge HTTP held / peak | 31,839 / 31,883 | 31,839 / 31,883 |
| Start idle | Visitor held / peak | 1,054 / 1,068 | 1,054 / 1,068 |
| Start idle | Hosted git held / peak | 3,530 / 3,530 | 3,530 / 3,530 |
| Start idle | Fake disk retained | 270,281 | 271,396 |

The disk gains 1,115 bytes as startup writes records with the bounded-waits
layouts, including the task record's optional hold-start instant. The people
layout also adds a defaulted stop reason, and the client wire moves to 45.
The measurement does not attribute bytes to individual fields. The fake disk
implementation is unchanged: sync trims spare file capacity, shares file
bytes with the durable view, and clears that file's pending writes. The
increase is consistent with larger stored records, not an extra retained copy.

On that branch, only the exceeded `DISK_START_RETAINED` ceiling moved:
271,396 plus a quarter is 339,245, which rounds up to 340,000 bytes at two
significant digits, replacing 270,797. The merged code kept the 338,703-byte
ceiling from the stored stock charters table. No runtime limit changed.

### Startup store commits

Measured 2026-11-29 11:12:21 UTC (`date -u`) at commit
`db1b8e10a1c17034565dd9db0535fe34043a4a84`. All comparisons stayed on in one
focused run of `story_as_world_at_its_first_step_and_start`. First step takes
one world step; start takes 178 world steps.

| Process | First step held | First step peak | Start held | Start peak |
|---|---:|---:|---:|---:|
| 0: service (engine + worker) | 460,691 | 666,464 | 955,842 | 1,295,376 |
| 1: fake LLM | 28,537 | 28,537 | 29,273 | 29,273 |
| 2: fake forge HTTP | 31,098 | 31,098 | 31,839 | 31,883 |
| 3: visitor | 1,054 | 1,068 | 1,054 | 1,068 |
| 4: git | not admitted | not admitted | 3,530 | 3,530 |

| Outside the processes | First step retained | Start retained |
|---|---:|---:|
| Fake disk | 4,509 | 305,014 |
| Shared forge before start | 7,501 | not separately measured at start |
| Prepared schemas before start | 736,025 | not separately measured at start |

The first-step service peak is back under the pre-11-14 ceiling of 690,000
bytes. To account for the start figures, local probes split the service's
turn spans into consecutive spans at call boundaries. Other probes dropped
owned fields under separate spans at the snapshots and just before the peak
turn. These measured bytes freed, not the sizes of the types. The probes
reproduced the table's figures and were removed afterwards.

| Service held bytes | First step | Before step 97 | Start idle |
|---|---:|---:|---:|
| Engine domain | 234,258 | 253,548 | 281,190 |
| Engine store | 19,286 | 634,649 | 361,098 |
| Engine side of the worker link | 142,286 | 142,592 | 180,044 |
| Worker | 41,581 | 47,121 | 55,073 |
| Other engine fields and its box | 9,326 | 11,515 | 19,782 |
| Not assigned by the drops | 13,954 | 16,659 | 58,655 |
| Total metered | 460,691 | 1,106,084 | 955,842 |

Start held exceeds the old 790,000-byte ceiling by 165,842. The largest
increase from the first step to idle is the engine store, up 341,812 bytes.
At idle, its main KV store keeps 312,983 bytes in the committed map (none at
the first step). That map alone accounts for more than the excess: the
other metered bytes total 642,859. This accounts for the current snapshot;
it is not a comparison of component sizes with the earlier build.

The start peak exceeds the old 760,000-byte ceiling by 535,376. Of that,
346,084 bytes were already over the ceiling entering step 97. The engine
store's carried bytes include 359,208 in the KV batch awaiting sync (with
its operations and encoded frame), 23,396 in projected admissions, and
225,591 in jig's layout registry. In step 97 the engine's store iteration
handles the main log's `Synced` completion. Inside `batch_synced`, the span
around `KvMap::apply` grew by 189,288 bytes as it put copies of the pending
keys and values into the committed map, before the pending batch was freed.
The span does not split key and value copies from map or census storage.
With the 4 bytes of net growth earlier in that turn (not assigned to an
allocation), the high water is 1,106,084 + 4 + 189,288 = 1,295,376 bytes.

Only three service ceilings move. First-step peak 666,464 plus a quarter is
833,080, rounded up to 840,000. Start held 955,842 plus a quarter is
1,194,802.5, rounded up to 1,200,000. Start peak 1,295,376 plus a quarter is
1,619,220, rounded up to 1,700,000. First-step held stays at 470,000. No other
ceiling or runtime limit moves.

### Task names

Measured 2026-12-02 UTC at `31d8956e44169d336e613f7c03cacc559dd69346`
with the new test pin. The service held 470,504 bytes at the first step,
48 above the previous exact pin of 470,456. First-step peak was 794,111
bytes; at start idle (179 world steps), it held 995,014 bytes with a peak
of 1,382,269. On that branch only `SERVICE_FIRST_STEP_HELD` moved, to 470,504 bytes;
the other heap bounds and runtime limits stayed unchanged.

### Status charter at the first step

Measured 2026-12-02 UTC at `3019b0b9d9ee` with the playground command
above. With the full 1,521-byte status charter (stock charter 9), first-step
service held was 470,816 bytes, 360 above the 470,456-byte ceiling. The
first-step peak and the two outside-process measurements before start were
already within their ceilings. The 2026-11-29 table's 460,691-byte held
measurement is an earlier reference, not a charter-only comparison.

To isolate the charter's cost, a local probe shortened only its instruction
text by 512 bytes, leaving the schema, startup work and all comparisons
unchanged. The full-text column is the follow-up run after restoring the
charter and repinning first-step held; it passes all comparisons. Both runs
reach the first step after one world step and start idle after 179.

| Snapshot | Measurement | Shortened text (bytes) | Full text (bytes) |
|---|---|---:|---:|
| Before start | Prepared schemas retained | 740,878 | 740,878 |
| Before start | Shared forge retained | 7,741 | 7,741 |
| First step | Service held / peak | 469,792 / 792,373 | 470,816 / 794,933 |
| First step | Fake LLM held / peak | 28,809 / 28,809 | 28,809 / 28,809 |
| First step | Fake forge HTTP held / peak | 31,098 / 31,098 | 31,098 / 31,098 |
| First step | Visitor held / peak | 1,062 / 1,076 | 1,062 / 1,076 |
| First step | Fake disk retained | 4,509 | 4,509 |
| Start idle | Service held / peak | 993,831 / 1,381,745 | 995,367 / 1,382,769 |
| Start idle | Fake LLM held / peak | 29,545 / 29,545 | 29,545 / 29,545 |
| Start idle | Fake forge HTTP held / peak | 31,839 / 31,883 | 31,839 / 31,883 |
| Start idle | Visitor held / peak | 1,062 / 1,076 | 1,062 / 1,076 |
| Start idle | Hosted git held / peak | 3,578 / 3,578 | 3,578 / 3,578 |
| Start idle | Fake disk retained | 332,029 | 332,541 |

The full text accounts for 1,024 more bytes held at the first step in this
probe: jig keeps the configured charter and its resolved form. The status
instructions already use a right-sized allocation; shortening them changes
the specified charter, and removing one of the two owned forms would change
how jig keeps and resolves all settings. There are no Home reads from the
visitor in either snapshot. The prepared schemas grew to 740,878 bytes from
736,025 in the 2026-11-29 table, but are outside the service's measured span.

Only first-step service held moves to 470,816 plus a quarter, or 588,520
bytes. No other ceiling or runtime limit moves.

### Chat cards at start

Measured 2026-12-06 UTC with `story_as_world_at_its_first_step_and_start`,
with the same seed and snapshots. Only the fake disk's start comparison
failed before re-pinning.

| Snapshot | Fake disk retained (bytes) |
|---|---:|
| First step | 4,509 |
| Start idle | 338,756 |

Start retention grew from 332,541 bytes in the status charter measurement
with the stored layout descriptions for `ChatCard` and `NeedPart`'s card,
and the goal charter's added words. Only the fake disk's start ceiling
moves: 338,756 plus a quarter, or 423,445 bytes.

### Prepared worker wires at start

Measured 2026-12-16 UTC with `story_as_world_at_its_first_step_and_start`,
seed 7, on the prepared-wires change's checkout before and after the edit.
Start idle remains at 179 world steps. The cache keeps three more texts:
`jig-worker-wire`, `smith-pieces` and `smith-charter`. Each engine's plans
borrow all five worker wire schemas instead of keeping their own parses.

| Snapshot | Measure (bytes) | Before | After | Bound |
|---|---|---:|---:|---:|
| Before start | Prepared schemas retained | 821,463 | 897,313 | 1,121,641 |
| First step | Service held | 476,424 | 342,278 | 427,847 |
| First step | Service peak | 779,641 | 645,495 | 806,868 |
| Start idle | Service held | 1,020,695 | 886,549 | 1,108,186 |
| Start idle | Service peak | 1,497,401 | 1,363,255 | 1,700,000 |

Service retention at start falls by 134,146 bytes, more than the cache's
75,850-byte increase. The schema cap and the three lower service bounds
use their new figures plus a quarter. The start peak keeps its existing
cap, which is already below the new figure plus a quarter. Fake disk,
shared forge and the other processes are unchanged.

## Halving the knobs

Each row below is a separate local, uncommitted edit at the 2026-11-03 commit,
followed by the playground command above, then `git checkout -- <edited-file>`
before the next edit. No changed knob is committed. The fake-limit rows each
halve a group of capacities together; they do not attribute effects to individual
fields within that group. The detailed groups below name every edited input.
All passing rows keep 147 steps, both fake-disk figures, and the shared-forge
figure unchanged. An unchanged peak here says nothing about the unwalked story.

| Knob and edited file (from repository root) | Baseline → halved | Effect on first-step/start peaks | Floor observed at startup |
|---|---|---|---|
| `STORE_KV.budget`, `jig/crates/jig-protocol-config/src/profile/small.rs` | 268,435,456 → 134,217,728 | none; passes | none reached; half passes |
| `STORE_KV.commit`, same file | 355,308,810 → 177,654,405 | no process snapshot; startup refused | half is below admission floor: validator requires map commit 300,905,662 bytes |
| `STORE_KV.queued_bytes`, same file | 1,065,926,430 → 532,963,215 | no process snapshot; startup refused | half is below admission floor: validator requires map queue 902,716,986 bytes |
| `engine.memory_bytes`, `temper/crates/temper-playground/stories/a/deployment.json` | 1,152,921,504,606,846,976 → 576,460,752,303,423,488 | service peaks 160,247 → 160,246 and 190,459 → 190,458; git start peak 8,215 → 8,214; others unchanged | none reached; half passes |
| `workers[0].memory_bytes`, same file | 1,152,921,504,606,846,976 → 576,460,752,303,423,488 | same one-byte peak changes as engine; others unchanged | none reached; half passes |
| `profile.declared.llm_pool`, `temper/crates/temper-playground/src/documents/smith.rs` | standard value 134,217,728 → 67,108,864 (append `/ 2` to the assignment) | none; passes | none reached; half passes |
| `agent_profile().declared.read_window`, `temper/crates/temper-playground/src/documents.rs` | 256 → 128 | none; passes | none reached; half passes |
| Fake LLM capacities, `temper/crates/temper-playground/src/fakes/llm.rs` | group below, each halved | none; passes | not exercised by Story A's peer construction |
| Fake forge capacities, `temper/crates/temper-playground/src/fakes.rs` | group below, each halved | none; passes | none reached on the startup path |
| `client_limits().connections.body_bytes`, `temper/tests/one-process/src/fixtures.rs` | 262,144 → 131,072 | none; passes | no client in the playground startup measurement |

The one-byte changes in both service held/peak snapshots and git's start peak
come from shortening one decimal literal in the retained deployment JSON by one
byte, rather than reserving half the declared memory. No other peak moves.
The store failures are startup validation of configured edges, not evidence
that startup allocated hundreds of megabytes. Only the half-value probes were
run; no minimum passing value was searched for, and these are not story floors.

The fake LLM group's baseline inputs, each divided by two in its run:

- `llm_config`: `calls=4`, `query_bytes=65_536`, `script_bytes=32_768`,
  `answer_bytes=32_768`, `cache_entries=16`.
- `llm_limits`: `calls=4`; HTTP `head=4096`, `headers=32`, `body=65_536`,
  `read=256`, `response=4096`, `send=128`; SSE `event=16_384`, `chunk=128`;
  document `model_ceiling=4096`; OpenAI overrides `request=65_536`,
  `strings=16_384`, `tokens=4096`, `output_items=256`; Anthropic
  `output_items=256`. The `bounds.answer.max(32768)` literal becomes `16384`;
  the derived bounds and the declaration used to derive them stay as written.
- `llm_peer_limits`: io `sockets=8`, `intake=32_768`, `output=65_536`;
  peer `connections=4`, `queue=256`, `plaintext=32_768`, `ciphertext=65_536`,
  `observations=256`, `observation_bytes=4_194_304`. Inherited io limits,
  timeouts, probabilities and response semantics stay as written.

The fake forge group's baseline inputs, each divided by two in its run:

- `peer_limits`: io `sockets=16`, `refusals=8`, `intake=65_536`,
  `receive=1024`, `output=65_536`, `sends=8`, `accepts=4`, `backlog=8`;
  peer `connections=4`, `queue=64`, `plaintext=32_768`, `ciphertext=32_768`;
  `STORY_OBSERVATIONS=1024`, `STORY_OBSERVATION_BYTES=2_097_152`.
- `forge_limits`: `calls=4`, `connections=4`, `raw_bytes=4096`;
  HTTP `head=4096`, `headers=16`, `body=25_165_824`, `read=1024`,
  `response=4096`, `send=1024`; document JSON `chunk=1024`,
  `string=25_165_824`, `number=32`, `depth=16`, `length=25_165_824`;
  writer `depth=16`, `length=25_165_824`; document `string_bytes=512`,
  `body_bytes=25_165_824`, `inner=256`, `target_bytes=4096`.
  Names remain zero; timeouts, retry, tokens and forge contents stay as written.

Story A's `Start` builds its LLM and forge peers through `temper-fake`, not
`fakes::scripted_provider` or `fakes::forge_peer`. Thus the measured peer peaks
are not governed by the composition's fake-limit groups above. The default
harness's `git_limits` does take `fakes::forge_limits` for routed git; that
halving still leaves every measured startup peak unchanged. No hosted agent or
native client runs at this boundary, so their knobs cannot establish a story
floor here.

## What these knobs do not bound

No document names a cap for the simulator's bookkeeping, the fake filesystem's
metadata and retained durable/pending copies, the shared forge's retained object
graph, or the composition's sign-in-output capture as a whole. Their containers
grow with use. Prebuilt peer construction transients, world setup/teardown,
allocator bookkeeping and the test runner are outside the reported process
peaks. The native figures do not measure the wasm linear-memory reservation,
browser runtime, module compilation, page/frame, or download.

The service's internal dynamic containers and startup parsing allocate as used;
its `memory_bytes` declaration does not reserve that many bytes. The measured
store budget likewise does not reserve its full amount at startup. As
`skein/docs/foundation/programming-model.md`, section 6.3 specifies, these
measurements neither sum capacities into a process-wide worst case nor compare
such a sum against a declaration at startup.

The standing-roles R2 merge with upgrades U1 measured the service at 232,223
held and 381,487 peak bytes on its first step, and 438,969 held and 565,289
peak bytes after the same 150-step start. R2 adds findings and routing state
and combines it with the newer stock instructions. The start held and peak
bounds use these measurements plus a quarter; the first-step measurements
remain within the existing bounds. The focused memory test passes with these
bounds.

## Whiteboard

Measured on 2026-12-05 at seed 7, in the shipped worker's composition, by
`tests/playground`'s `memory` binary. The Widget figures above remain the
bounds of the explicit Widget test.

| Process | First step held / peak | Arrival held / largest peak |
|---|---:|---:|
| Service (engine + worker) | 451,909 / 739,502 | 2,891,365 / 4,027,472 |
| Fake LLM | 112,128 / 112,128 | 115,568 / 1,429,363 |
| Fake forge HTTP | 63,827 / 63,827 | 602,775 / 655,322 |
| Visitor | 1,062 / 1,076 | 4,422,120 / 4,428,610 |
| Agents (35 retained at arrival) | none | 3,765,052 / 1,418,339 |
| Git (561 retained at arrival) | none | 17,097,673 / 162,963 |

Arrival is the kept log's end (`stories/whiteboard/arrival.log`, step
227,468, 52.513 simulated seconds). Its held column is retained bytes there;
its peak is the largest single process's peak in each class, not a
simultaneous sum. Outside process spans, the fake disk held 4,509 B at the
first step and 10,526,435 B at arrival, the shared forge 22,304 B and
444,382 B, and the prepared schemas 758,795 B.

`whiteboard_heap_at_its_first_step` holds the first step's figures, each
plus a quarter. `whiteboard_heap_at_arrival` meters a replay of the kept
log and runs by hand: it is ignored in the gate.

The doubled replay (`../design/playground.md`, 9) doubles
`tasks.batch_bytes`, `hub.transcript_bytes` and
`root.loads.{bytes,read_bytes,reply_bytes}`. Two stay as recorded because
doubling them makes startup refuse: `root.journal.transcript_bytes`, which
also gives core's resume bound, so `engine.limits` refuses before sign-in;
and `core.run_bytes`, which the startup store's codec refuses. Those
counted by payload alone stay as recorded too: `notes.party_bytes`,
`tasks.message_bytes`, `tasks.result_bytes`, `brief.brief_bytes`, and the
per-message tool and channel carriers' figures.
