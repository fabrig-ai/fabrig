# playground-laying: status

2026-12-06. Where the tree's code lags or departs from [playground-laying.md](playground-laying.md).

- **Not yet:** 2, 3 and 5: no seed type beside the story, and no laying: no numbers taken for it, no forge's part built from them, no rows, no commit, in the engine's playground code or `tests/engine`'s world. [in flight: change 36474]
- **Not yet:** 6: no world lays a seed, opens on it by the restart and reads it back, and no diagnostic times the laying and the opening. [in flight: change 36474]
- **Not yet:** 6: no test has a laid change's pending check end and the change land. [in flight: change 36476]
- **Not yet:** 6: no test answers a laid question, lands its goal and runs its dependent. [in flight: change 36477]
- **Not yet:** 6: no test has a laid chat answer new words with its script's next turn. [in flight: change 36478]
- **Not yet:** 4: the playground's row has no *laid* state, and a restart resets every row reading *starting* or *running* (`temper-engine-domain-forge/src/playground.rs`, `restart`), so a laid playground opened by the restart would be removed. 5: the browser's world and the box's serve neither lay nor open on laid rows; the playground's start still makes its project, uses and adoption by acts and plays the prelude (`playground.md`, 2). Both are the hosts' milestone's (`../../draft/playground-seed.md`, 6, its fourth): the engine's small seed lays no playground row, so nothing laid yet reads the state.
