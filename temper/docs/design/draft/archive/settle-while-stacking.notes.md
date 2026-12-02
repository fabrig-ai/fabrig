# settle-while-stacking: notes

The data behind [settle-while-stacking.md](settle-while-stacking.md), read on 2026-12-01.

## 1. How it was read

- **The history:** dev.fabrig.ai's landing history of project 2 (fabrig), read whole with `temper ctl landing history --json`: 79,954 events, complete from 2026-11-17 18:09Z, since older ones had been swept (`../../domain/landing-history.md`, 4.5).
- **Main's train:** a change whose `turn` or `landed` head is on main's first-parent line counts as a change into main: 865 of them. Changes into goals' branches are left out, since each goal's branch is a train of its own.
- **Conflicted files:** each `conflict` with the branch was replayed with `git merge-tree --write-tree --name-only BASE HEAD`, from the event's base and head. All 375 replayed in conflict. All 89 conflicts with an earlier member alone replayed clean against the base, as they should.
- **Which rule knows each path:** each replayed conflict's files were sorted by the rule that knows them. This shows which paths the rules know, not what the hooks would have done: no hook was run, and the replay used the round's base, not the prefix below:
  - today's hook: the codec list, the journeys' files, the counted baselines and story A's log (`tools/merge/README.md`);
  - the image: anything under `temper/tests/one-process/golden/`;
  - other derived files: `Cargo.lock`, `.layouts` and `.bounds`;
  - status documents: `.status.md`, `.execution.md`, `.notes.md` and `../../STATUS.md` under `temper/docs/design/`;
  - source: the rest.
- **Not read:** why the top's reds failed, flake or real; dev's `batch`, though rounds of up to 4 members were seen.

## 2. The line

| Day | Ready, mean / max | Landed | Ready to landed, p50 / p90 (min) | Train busy | Conflicts |
|---|---|---|---|---|---|
| 11-18 | 7.1 / 17 | 88 | 80 / 267 | 77% | 50 |
| 11-19 | 3.5 / 12 | 83 | 47 / 269 | 65% | 58 |
| 11-30 | 2.6 / 8 | 82 | 25 / 131 | 76% | 130 |
| 11-26, a calm day | 0.3 / 3 | 42 | 8 / 30 | 23% | 8 |

- **Where a change's time went,** for the 805 changes that landed with their whole history:

  | | 11-18, 11-19 and 11-30 | Other days |
  |---|---|---|
  | Mean, ready to landed | 88 min | 59 min |
  | Waiting in line | 52% | 38% |
  | In rounds | 21% | 23% |
  | Resolving | 15% | 8% |
  | Checks and repairs | 12% | 31% |

- **The train:** rounds don't overlap, and each took about 10 minutes, most of it the gate. Of 148 hours in rounds, 36% ended without a turn: `left` 17%, `cut` 11%, `cancelled` 6% and `stale` 2%. 165 of the 167 `left` rounds ran their gate in full, and 129 of them had one member, so they were reds at the top. 173 members left with a failed gate and 65 were blamed by a search, against 805 that landed.
- **Prepare jobs:** for members of main's train, prepare jobs ended done 842 times and in conflict 732 times. 417 members left for a conflict with the branch and 96 for a conflict with an earlier member.
- **Resolutions:** 228 of the 805 landed changes needed at least one, 82 needed two or more, and 43 needed three or more (mean 302 minutes to land). From a conflict to ready again took p50 6 and p90 56 minutes, 173 hours in all. Their merge jobs ended done 61 times and left files for an agent 383 times.
- **Files most often in conflict,** out of 375 conflicts, p50 2 files each:
  - `temper/tests/one-process/golden/settled/state/generations/1/store/` files: its first log in 97 and its `snapshot` in 38. A golden file appears in 144 (38%).
  - Generated codecs: the store's in 36, the client wire's in 27 and jig's client's in 15.
  - Status documents: `../slow-tests-down.status.md` in 28, `../../STATUS.md` in 13.
  - The TUI journey `launchpad-drawn`'s pages, in 11 each.
  - `Cargo.lock` in 11.
  - Hand-written tables: the forge route in 18 and the words table in 16.
- **What each conflict needed:**

  | Settled by | Conflicts | Share |
  |---|---|---|
  | today's hook alone | 7 | 2% |
  | today's hook and the image | 56 | 15% |
  | status documents alone | 49 | 13% |
  | other derived files, with or without the image | 8 | 2% |
  | source | 255 | 68% |

- **The image's move:** of the 144 conflicts with a golden file, 140 were under `settled/`, all before 11-30, and 4 under `settled-current/`, since. The test now writes `settled-current/`.
- **Repeats:** 80 changes conflicted with main two or more times. That is 230 of the 375 conflicts. 94 of the 150 repeats shared a file with the previous conflict of the same change.

## 3. A reservation, replayed

- **The rule tried:** a change that conflicted keeps the paths it conflicted on. No other landing touching them turns until it lands, ends or conflicts again, for at most a bound. Landings are timed by their `turn`, and the paths each touched are its first-parent diff on main.
- **With the image settled by the hook first** (so its paths are reserved by no one):

  | Reserving from | Bound | Repeats spared, of 112 | Landings held |
  |---|---|---|---|
  | the first conflict | 30 min | 37 | 149 |
  | the first conflict | 60 min | 44 | 219 |
  | the first conflict | none | 56 | 340 |
  | the second conflict | 30 min | 13 | 51 |

- **What it means:** each landing held touches a path the reserving change touches, so after the reserving change lands, many of them would conflict in turn. The reservation chooses who resolves more than it resolves less. With several landings held behind one change, it can make more conflicts, not fewer.
