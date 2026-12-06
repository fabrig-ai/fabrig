# waits-and-proofs: status

2026-12-06. Where the design lags or departs from [waits-and-proofs.md](waits-and-proofs.md).

- **Design lags:**
  - 7: `temper/docs/design/domain/findings.md`, 2 and 7 keep no proof, claim landings, `claimed` state or flake loop, and close a non-red finding on its claim's cleared landing.
  - 8: `temper/docs/design/domain/finding-holdings.md`, 3 starts a holding at a goal a finding is routed to; the `finding` tool has no `return`; `temper/docs/design/domain/forge/branches-closer.md`, 1 checks no routed finding.
  - 9: the stock charters and `.temper/charters/goal.md` change only the words that named `subscribe`, a timer or a time, which 6 took from agents; the rest of 9's list (the goal's findings line, the triager's settling by one act and its grouping deferral, the roles' `on:` lines naming `timer`) waits for chat 36813's landing after the milestone (9).
  - 10: `temper/docs/design/domain/findings.md`, 2 keeps no proof, claim, `claimed` state, flake rate, trials or evidence.
- **Design departs:**
  - 6: `change` gains no `wake`: no run is offered `change` (`temper/docs/design/domain/agent/tools-start.md`, 1), so a change is marked by `start`'s `wake` (`temper/docs/design/domain/agent/declarations.md`, 4); every act an agent has that makes work can mark it, the draft's intent (goal 36993's designer, 2026-12-06).
  - 6: `delegate`'s `wake` is one mark for its whole batch, at the call's top level, since a batch item's `wake` already names that delegate's own wake policy; a requester marks one task of a batch by `amend` (`temper/docs/design/domain/agent/declarations.md`, 4; goal 36993's designer, 2026-12-06).
  - 5: an Ask temper proposal changes template 7's cadence alone, for roles started after (`temper/docs/design/domain/agent/standing.md`, 2); a live role's cadence its person changes by an amendment, `temper ctl task amend --cadence` (`temper/docs/design/client/ctl/areas-goals.md`, 1), and an Ask temper proposal of a live role's cadence is not built: jig lets no task propose amending a task outside its tree (`jig/docs/design/domain/tasks/proposals.md`, 1), and a jig rule letting it is not for now (the requester, through task 36990, 2026-12-06).
  - 5 and 10: template 7 names no topics: a template serves every project and a forge topic names one project's repository, so `role start` names them, as `Hears:` lines of the role's words (`temper/docs/design/domain/forge/topics.md`, 1.4), the drafter's intent, topics named at a role's making and kept by the core, standing (goal 36992's designer, 2026-12-06).
  - 13, `roles`: a role made before keeps no cadence, a stored task's being none (`jig/docs/design/domain/tasks/cadence.md`, 4), so it wakes by its own weekly timer alone, never twice; restarting it gives it template 7's cadence, and `task amend --cadence` gives it one (goal 36992's designer, 2026-12-06).
- **Open:** none.
