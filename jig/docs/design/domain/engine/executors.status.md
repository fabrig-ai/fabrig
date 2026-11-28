# executors: status

2026-11-28. Where the tree's code lags or departs from [executors.md](executors.md).

- **Not yet:** 1, step 2: a run's workspace items are asked of its root once its brief completes (`Now::WorkspaceRequest`), not planned with its brief. [in flight: change 22617]
- **Not yet:** 1, steps 3 and 4: the claim waits for the root's `Event::ClaimPrepared`, and the assignment is put together from `Now::RunPrepared` before the claim. [in flight: change 22623]

- **Not yet:** 1, step 3: the run proof's `endpoint` (core-v6); a window resumed only on the endpoint it ran on, judged at the activation's check and the claim's, a proof with no endpoint judged by its main provider's source kind; a moved window's run started fresh with its tail. [in flight: change 8569]
- **Not yet:** 4: a standing task's finish parked (`../tasks/standing.md`, section 2).
- **Not yet:** 4: a standing task's runs resuming only within a session (`../tasks/standing.md`, section 5).

- **Not yet:**  engine slots, hello and placement remain `fleet.status.md` (Not yet, the whole document).  the point-load fences remain `vocabulary.status.md`, 1.2, and `decisions.status.md`, 1.3.
  1: the brief's missing sections remain `briefs.status.md`, 1.
   the restart-oracle gaps remain `../testing.status.md`, 9.
   the pending-reasons continuation gap remains `settings-proposals.status.md`, 1.
   the settings-holder gap remains `settings-proposals.status.md`, 1.
   the ignored restore stories remain `settings.status.md`, 10.

