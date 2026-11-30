# README: status

2026-11-30. Where temper's code lags or departs from [README.md](README.md).

- **Design lags:** 4: a run ending with an accepted landed finish, or whose agent never started, isn't saved as it ends: jig's hosted run asks no step 7 save on those exits (`jig/crates/jig-domain-host/src/hosted.rs`), so edits after its last delivery stay on that worker.
- **Not yet:** 2, 3, 4, 5, 8 and 11: no work's documents start at an offer's commit, with the chat's ref their source, and no change is handed a chat's documents by parameter 23 [in flight: change 26533].
