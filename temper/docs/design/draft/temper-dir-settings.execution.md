# temper-dir-settings: execution

2026-11-30. How [temper-dir-settings.md](temper-dir-settings.md) gets built. It designs nothing: each goal writes its own design from the draft as it runs, and lands whole, with its own tests. Plans use the focused and fuzzy suites alone, world tests among them; walks come after landing, on the user's word. Main stays redeployable to dev.fabrig.ai at every landing.

## 1. The goals

| Goal | Draft parts | Needs | State |
|---|---|---|---|
| S1, gates and tiers from `.temper/ci.toml`: an owned repository's own `.temper/` read and kept as its revision, by the home's rules, verified absence told from no read; `ci.toml`'s form, its landing check and format 1; an owner's approval of every change touching it; a repository holding it running its gates and tiers by it alone from the revision stored at each start, kind 5's entry ignored and refused for it naming the file, the project's record naming a revision that waits for a start; a removed tier's findings kept; gates', tiers' and landings' records naming the revision; kind 4's retries and times overridden per repository; the settings page's and `settings show`'s file-held rows | 3, 4.1, 6's first point, 8 | none | landed |
| S2, areas, `combine` and the triager's words: `areas.toml`, in order, its check and its owners kept as settings by name, kind 14's areas refused where it holds them; `[defaults] combine`; `.temper/charters/triager.md` read at each of the triager's wakes | 4.2 to 4.4, 6's other points, 8 | S1, whose repository revision and refusal it shares | landed |
| S3, fabrig's own `ci.toml`: project 2's gates and tiers on dev.fabrig.ai, and their retries and times, written out as they stand when it starts, given in its words, a change of fabrig's that the user approves as an owner | 7 | S1 | not scheduled: on the user's approval |

## 2. Order

- **Each on the user's approval.**
- **S1 first,** beside [triager-acts.execution.md](triager-acts.execution.md)'s T1 if both are approved, since neither touches the other's code. S2 and S3 after S1.
- **After landing:** a walk, on the user's word, covers a gate changed by a landing the owner approves and taken at the next start, a change touching `ci.toml` waiting for its owner, and a refused read holding the last good revision; for S2, an `areas.toml` landed on a home and Team showing its areas with their owners kept by name, a kind 14 change of an area's words refused naming the file, a train combined by `[defaults] combine`, and a live triager taking a landed `.temper/charters/triager.md` at its next wake. S3's file is read by dev.fabrig.ai at the first start whose build carries S1, at a redeploy the user approves; until then the build there ignores it, as it ignores any file of `.temper/` it doesn't read ([../protocol/temper-dir.md](../protocol/temper-dir.md), section 1).
