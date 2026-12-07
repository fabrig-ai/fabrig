# playground: status

2026-12-05. Where temper's code lags or departs from [playground.md](playground.md).

- **Not yet:** 9: use the panel's real send and accept in the Whiteboard web witnesses, preserving the terminal leg. [in flight: change 38906]
- **Not yet:** 6: hold the browser playground through replacement of its worker. [in flight: change 38896]


Section 9's walk of story A in the one-process world, by the terminal
client, from the welcome to the CSV change landed and the three replies
seen, runs (`temper/tests/one-process/tests/suite/story_a.rs`): the
world lays the story's disk and handovers through the playground world's
`temper_playground::story::prepare` (section 4), and walks it in 44.8
simulated seconds, its person waiting up to 60 s for each line it
looks for.

**Departure, 2026-11-12 (the user):** the kept log is not checked at
 every landing, because engine or client wire changes require recording
 it again. The walk keeps its own checks and writes the log when asked;
 the replays run by hand after recording.

- **Not yet:** 1, 2, 4, 5.2 and 9: the world plays Whiteboard's history to its arrival and answers at adoption; its service neither lays nor is started again, and the arrival's timing is the played history's `[in flight: change 36824]`.
- **Not yet:** 9: the kept arrival log, and the walks outside `tests/playground`, start from the played start `[in flight: change 36826]`.
- **Not yet:** 5.1: the engine's typed story still carries the derived prelude and arrival marks `[in flight: change 36827]`.
- **Not yet:** 9: the hosted walk's fake forge starts fresh on each
  Start over `[in flight: change 35728]`.
- **Not yet:** 9: Whiteboard's two-client terminal tour walk, through
  the pair tour's landing, a web-started step, and reset
  `[in flight: change 35730]`.
- **Not yet:** 9 and 10: a passing run of the pair walk in Chromium, measured and reported after landing as the browser tier runs.
- **Not yet:**
  - 6: the playground forge's links shown as text.
  - 7: released with temper: no release's build calls
    `scripts/bundle.sh --playground`, `scripts/release.sh` itself being
    `release.status.md`'s 5; the site and the help link no playground,
    and no private preview of `main` is served.
  - 8 and 9: the browser's download, high water and longest slice for
    Whiteboard; the former Widget figures in
    `temper/docs/development/playground-figures.md` are not Whiteboard's.
    The focused walkthrough sizes capacity separately from those bars.
  - 9: Whiteboard's native heap at arrival is not held in the gate:
    `tests/playground`'s `memory` holds its first step alone, and its
    arrival is metered by hand from the kept log
    (`temper/docs/development/playground-memory.md`, *Whiteboard*).
  - 9: story A's high water in the one-process world:
    `temper/tests/one-process/tests/memory.rs` remains ignored: the
    story walks, but a service world's observer has no way to keep its
    storage outside the process's span (`skein/docs/design/testing/service-tiers.md`,
    1), so process 0's exact release check fails
    (`temper/docs/development/playground-memory.md`).
  - 10: the bar: Whiteboard by hand on Firefox and Safari, of which nothing
    records a walk; within its bars, the memory's and the slice's unset
    (section 11); and published.
    The page offers a failure's log
    (`temper/crates/temper-client-shell-web/src/playground/web.rs`), but
    no test fails a world in a browser: the tier downloads a whole
    walk's log from the frame, and that log replays natively.
- **Departs:**
  - 9: the kept log replays under the one-process world's forge referee
    alone (`temper/tests/one-process/src/replay.rs`, `Refereed`),
    because the referee's parts that watch the terminal client's person
    or keep the links have no place in a visit, and the log's digests
    prove the visitor's answers.
  - 9: the two tour orders' native walks, Pair on a change then Run a
    milestone and the reverse, run outside the gate: the default
    profile's filter in `.config/nextest.toml` leaves them out, because
    the walk with both orders took the focused run past its wall in
    `.config/gate/walls.toml` (the user, 2026-12-05). Whiteboard's walk
    to arrival stays in the gate; a later pass makes the tour walks
    cheaper and brings them back.
