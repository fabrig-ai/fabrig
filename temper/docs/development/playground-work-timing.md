# Native scripted work timing

Measured on 2026-12-05, following [playground testing](../design/playground.md#9-testing).
These figures describe the native simulator, not browser, model-provider or real box CI latency.

## Results

Five isolated passes per way, all from one native test build, with world seed **23**.
Wall and CPU figures are seconds (median and observed range); simulated time and
step count were identical on all five passes of each path.

| Stock way | Passes | Simulated time | World steps | Host wall, median (min–max) | Test-thread CPU, median (min–max) |
|---|---:|---:|---:|---:|---:|
| `change` | 5/5 | 0 s | 4,681 | 1.705 s (1.675–1.773) | 1.692 s (1.670–1.770) |
| `goal` | 5/5 | 21 s | 9,034 | 3.413 s (3.277–3.622) | 3.415 s (3.274–3.611) |

Wall/CPU seconds, in sample order:

| Sample | Change wall | Change CPU | Goal wall | Goal CPU |
|---:|---:|---:|---:|---:|
| 1 | 1.705 | 1.705 | 3.319 | 3.318 |
| 2 | 1.773 | 1.770 | 3.622 | 3.611 |
| 3 | 1.712 | 1.692 | 3.277 | 3.274 |
| 4 | 1.675 | 1.670 | 3.505 | 3.498 |
| 5 | 1.683 | 1.683 | 3.413 | 3.415 |

Adjacent phases, excluded from work timing (median host wall): setup took
479 ms for change and 499 ms for goal (both 0 simulated seconds, 1,577 steps).
Readback took 0.15 ms and 4.30 ms respectively (no world steps). Drain took
15.82 ms and 14.44 ms (0 simulated seconds, 61 and 47 steps respectively).

Linux x86_64 `6.12.115+deb13.1-cloud-amd64`, AMD EPYC-Genoa (8 visible CPUs),
Rust `1.101.0-nightly (19833af72 2026-10-20)`, nextest `0.9.148`. The native
`test` profile was unoptimized with debuginfo and both bundles disabled.
Cargo reported 11.45 s for the separate incremental build with cached
dependencies (12.98 s host elapsed including the launcher). Nextest reused
that build for every sample. Wall is host monotonic elapsed; Linux
`/proc/thread-self/schedstat` gives CPU for the thread driving the whole
simulation, not the nextest launcher or runner. These clocks are sampled
separately; scheduler accounting can put CPU slightly above wall.

## What the timer and assertions cover

Each test starts its own calm simulator and fresh disk, fake Forgejo and
model peers. Hosted ctl signs in as the synthetic owner, runs `playground
start` to `running` and checks that `way list` shows stock ways. Both paths
use the same deployment, repository and README edit (append “Widget prints
a table.”). The experiment gives both paths the same task and authority
capacity: Story A's smaller carriers cannot hold the stock goal's
repository authority and task tree. Story A itself, the stock ways, the
stock review floor, the product waits and the gate budgets are unchanged.
The fakes use their normal document readers with `reply_ms` and `ci_ms`
both `{ "min": 0, "max": 0 }`, including an explicit zero script override
for the goal. The simulator still honours the product's scheduling waits;
zero injected pace does not imply zero simulated time.

The timer starts just before enqueuing hosted `work start --way change`
or `work start --way goal`. It includes the accepted start, hosted agent and
worker execution, fake wire traffic (including model query recording), and
the ctl wait and its answer: `change show --until landed` for the change,
`task show --until ended` for the goal. It stops at receipt of that answer,
before checking the proof or signalling shutdown. No peer setup, proof
readback, drain, build or launcher time is part of the work sample.

- **Change:** ctl showed the stock review gate approved and the change
  landed. The fake forge's PR #1 merged head object 2 into `main` at object 3
  (`1d0b14e4db018fed000000000000000300000000`). CI was green on the PR head
  and on the final `main`; the latter contained the exact edited README.
- **Goal:** the goal delegated its `change` recipe instead of starting one
  directly on `main`. The goal's ruled script used the captured system task
  number in a numeric note scope; the recorded model query carried back
  the host's successful note-write reply. The script writes the note
  before parking: this stock closer can end the goal as soon as the child
  has landed, without another goal agent turn. The forge showed child PR
  #2 merged into `temper/1/g1` at object 3. That same edited object was the
  head of closer PR #3 from `temper/1/g1` into `main`. The goal ref can be
  removed on close, but its head remains in the closer's pull record. PR #3
  merged to object 4 (`6e73e372e2338aca000000000000000400000000`), the final
  green `main` with the exact same README. The goal wait returned
  `result: Completed`.

This measures the stock closer, not a direct-to-main proxy or the later
whiteboard screenplay. It does not measure a second coordinator wake or
anything above the simulated tier.

## Reproduce

From the repository root, build the two ignored library diagnostics once
and run one exact selection at a time (each invocation should report one
pass). The diagnostics are ignored in regular runs; they have no timing
assertions and do not replace any gated tests.

```sh
export TEMPER_BUNDLE=none TEMPER_INTERNAL_BUNDLE=none
tools/tiers/test -p temper-one-process-world --lib \
  -E 'test(=work_timing::stock_change) | test(=work_timing::stock_goal)' \
  --run-ignored only --no-run
for sample in 1 2 3 4 5; do
  for way in change goal; do
    printf '\n-- %s sample %s --\n' "$way" "$sample"
    tools/tiers/test -p temper-one-process-world --lib \
      -E "test(=work_timing::stock_$way)" --run-ignored only \
      --success-output immediate || exit
  done
done
```

Use the `timing change` and `timing goal` lines, not nextest's whole-test
elapsed. The `setup`, `proof` and `drain` lines report the excluded phases.

## Whiteboard tour pace

The existing native simulator walk `walk::whiteboard_walks_the_milestone_then_the_pair_tour`,
seed 7 at 1×, runs the shipped web host and Whiteboard worker world, with
its ordinary Forgejo deliveries and the scripted model. Measure from
Send to the last of the four goal landings on `main`, excluding the wait
for the person's answer. Sample just before the world clock advances:
a task counts only in `Running`, and only in the tour's chat or milestone
tree. Pending CI alone does not count. Neither run spent simulated time
waiting for the answer.

| On the simulated clock | Before | After |
| --- | ---: | ---: |
| Send to last landing | 257.277 s | 142.040 s |
| At least one tour task running | 32.195 s (12.5%) | 113.031 s (79.6%) |
| Longest gap with none running | 92.000 s | 9.000 s |
| Threads landed | 51.000 s | 48.041 s |
| Pins landed | 181.694 s | 92.484 s |
| Mentions landed | 121.694 s | 71.532 s |
| Resolution landed | 257.277 s | 142.040 s |

Before, the threads and resolution home landings each followed their
child landings by 30 s; the pins home landing followed its child by 62 s.
The playground forge now caps fallback checks at 2 s without changing
hinted reads or real forge timing. Jobs still run in sequence, with the
milestone's own jobs drawn from 0.8–1.2 s each, including the pins failure
and repair. Milestone script replies took 3.75–4.65 s; the browser's
demo endpoint derives its first-reply watchdog from the longest scripted
reply plus one second. Pair's scripts and CI pace are unchanged. The
before walk stopped at the old milestone timing assertion; the after
walk passed the milestone and then Pair, whose leg took 39.280 s simulated.
These are clock readings, not browser-tab or box wall times. The default
gate selection is unchanged.

On a box (2026-12-12, one run each, Send to the guide's Done, the question
answered at once), the same tour took 200 s before this pace, 269 s with
3.75–4.65 s replies, and 234 s and 248 s with 1.6–2.4 s and 1.2–1.8 s
replies: on a box the runs' own overhead outweighs the scripted pace. At
1.2–1.8 s two goals' runs rarely overlapped, which left the guide on Work
starts; Side by side now passes while two of the milestone's goals are
active, started and not ended, and milestone replies take 1.2–1.8 s.

## Whiteboard laid

### Browser

Seed 7 at 1×, measured natively on Linux on 2026-12-06 using the optimized
`release` profile. The native web host uses the native walk's composition
with a numbered forge peer; the worker measurement drives the shipped
worker's composition through the same page host. Neither is browser-tab
wall time. Timings use the host's monotonic clock. Every sampled world
boundary below, including the first clone, occurred at **0 ns simulated
elapsed**; 1× does not advance the clock through ready work.

| From Try the playground to the first Home brief | Native web host | Worker world |
| --- | ---: | ---: |
| Press to first laying step (start acts, drain, header read) | 2.81 ms | 3.26 ms |
| Expand arrival | 3.58 ms | 3.73 ms |
| Number arrival | 0.03 ms | 0.03 ms |
| Lay forge and read adoption facts | 0.39 ms | 0.42 ms |
| Render conversations | 2.99 ms | 3.09 ms |
| Build rows | 0.63 ms | 0.61 ms |
| Rows built to service submission (including encoding) | 4.16 ms | 3.83 ms |
| Submission through durable commit and service end | 7.33 ms | 7.81 ms |
| End through admission of the replacement process | 7.70 ms | 7.74 ms |
| Admission through the engine reporting ready | 16.34 ms | 14.13 ms |
| Ready through forge connection and `running` | 31.70 ms | 16.39 ms |
| `Running` through the page's first Home brief | 40.33 ms | 31.37 ms |
| **Total** | **118.00 ms** | **92.41 ms** |

For the first run, the person adds words to the laid Bump dependencies
chat. From Send to the successful remote clone's exit was **12.22 ms**
in the native world and **12.73 ms** in the worker's. The interval from
the Git program's first turn to its exit was 3.89 and 4.38 ms,
respectively. The longer span includes dispatch and checkout preparation.
World construction, sign-in and final teardown are outside the table.

The shared drain repair removes the wait for the originating client's
30 s exchange timeout. With that repair alone, the page still waited
861 ms of simulated time to reopen the stream. A start in progress now
retries the stream promptly once; a failed retry still backs off.

From the repository root, take one sample of each composition (the ignored
diagnostics report boundaries, with no timing assertion):

```sh
TEMPER_BUNDLE=none TEMPER_INTERNAL_BUNDLE=none tools/tiers/test --release \
  -p temper-playground-world --test suite \
  -E 'test(=walk::whiteboard::timing::native_arrival_and_clone) | test(=walk::whiteboard::timing::worker_arrival_and_clone)' \
  --run-ignored only --no-capture </dev/null
```

### Box

The ignored `whiteboard_box_laying_timing` diagnostic samples the stock
box with fresh directories and its own scripted model and forge. It
records the ctl dispatch just before the runner launches ctl, the host
handoff and laying stages in serve, the planned restart and group facts,
and the engine's first open and connected passes. The harness enables
serve's timing marks with the
[playground timing test switch](../../testing/temper-test-env/reference/test-env.md#temper_test_playground_timing).
The group and exit facts are observations of the box and serve logs,
sampled every 2 ms. The first chat's clone is observed when the landed
TypeScript version appears in its new working tree; this span includes
ctl dispatch and worker preparation, not just the git request. No secret
is sampled.

To take one sample from the repository root:

```sh
TEMPER_BUNDLE=none TEMPER_INTERNAL_BUNDLE=none tools/tiers/test \
  -p temper-box --test process -E 'test(=whiteboard_box_laying_timing)' \
  --run-ignored only --ignore-default-filter --no-capture
```

One successful sample on 2026-12-06, Linux, debug build without a
browser. Build, initial box startup, sign-in and final teardown are
outside these figures.

| From `ctl playground start` to `running` | Elapsed |
| --- | ---: |
| Dispatch through start acts, drain and header read to the offer | 52.299 ms |
| Host offer to synced image | 74.921 ms |
| Synced image through durable commit, close and observed exit | 118.115 ms |
| Observed exit to box's next start | 8.002 ms |
| Start again through restored engine open | 348.922 ms |
| Open to fake group start | 6.196 ms |
| Group start until the fake serves | 94.207 ms |
| Fake serving through reconcile and connection | 162.689 ms |
| Connected to ctl's `running` | 13.422 ms |
| **Total** | **878.775 ms** |

| Inside the 74.921 ms host handoff | Elapsed |
| --- | ---: |
| Read place, expand forge document, seed domain | 28.014 ms |
| Expand arrival | 21.581 ms |
| Number arrival | 0.342 ms |
| Lay forge and read adoption facts | 2.029 ms |
| Render conversations | 18.459 ms |
| Build rows | 2.615 ms |
| Encode image (180,390 bytes) | 0.700 ms |
| Write, sync, rename and sync directory | 1.056 ms |

The first chat's dispatch through its cloned checkout took **1,548.456
ms** after arrival. Reopening serve was the largest start layer in this
sample (about 40%); neither the image nor the planned restart dominated.
Before the shared client-drain repair, `take_lay` arrived only after the
caller's 30 s link timeout: an unanswered exchange held the old serve
open. The shared stop now closes that exchange without waiting for an
answer from the root that just drained.
