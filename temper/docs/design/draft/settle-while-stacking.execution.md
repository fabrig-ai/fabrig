# settle-while-stacking: execution

2026-12-01. How [settle-while-stacking.md](settle-while-stacking.md) gets carried out. It designs nothing: each milestone writes its own design from the draft as it runs, and lands whole. Plans use the focused and fuzzy suites alone. The figures are read after landing, and belong to no plan.

## 1. The milestones

| Milestone | Draft parts | Needs | Its figure after landing | State |
|---|---|---|---|---|
| W1, the image rebuilt by the hook. In `tools/merge/merge.py`: the image rule, last and alone, its test selected through `worlds-temper` with exactly one run required, the directory staged whole, renames across it left, its own timer, every process stopped and the directory restored on failure, the kept images left alone. The `[merge]` time in `.temper/hooks/config.toml`. `tools/merge/test_merge.py` covering each case in `settle-while-stacking.md`, section 3, with a generator standing in. The image's README command corrected, and `tools/merge/README.md` and `../protocol/tooling.md`, 4.1 updated. | 3 | nothing | merge jobs that settle an image conflict, and their time | not started |
| W2, the stack runs the hooks. The prepare job merges a conflicting member as its change's merge job would: `pre-merge`, the prefix merged in, `merge`. The settled index is committed by the member's `combine`; left, none, failed and deadline are skipped as today with their reason. The longer deadline goes to this build's workers alone, with one clock per attempt. A recovered prefix counts as settled. `settled` goes in the result, in the history's new event and in `landing show`. Focused tests: clean and conflicting members, settled and left; merge and squash parent order; a member bringing its upstream's commits; `pre-merge` settling alone; a hook failing or out of time; the deadline cutting hooks short; a retry after a partial delivery without its report; fresh judgement at a settled and at a recovered prefix; a worker of the build before. | 4 to 7 | W1 landed | the figure in `settle-while-stacking.md`, section 8 | not started |

## 2. Order

- **W1 first.** It helps a resolution's merge job as soon as it lands (`settle-while-stacking.md`, section 3).
- **W2 after W1,** as a milestone of its own that depends on W1.
- **The figures after landing** are read over a week of dev.fabrig.ai's landings, W1's once it runs there and W2's once it does, against `settle-while-stacking.notes.md`, section 2.
