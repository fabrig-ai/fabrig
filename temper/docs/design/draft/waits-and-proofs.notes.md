# waits-and-proofs: notes

The reasons behind [waits-and-proofs.md](waits-and-proofs.md), by its
sections.

- **3, why time is no agent's:** an agent's timer is a guess, or a poll
  for an event no one modelled. Either way the work then waits on the
  guess rather than on what happened, and a guess can hold off the very
  thing it waits for, as the draft's 2 shows. A mechanical wait is
  tested, bounded by jig and shown in the waits record.
- **4, why first and alone:** one rule in one place, needing none of the
  rest, that ends the deadlock for every deferral an earlier build
  installed.
- **5 before 6:** the review found that withdrawing the subscribe family
  before cadences exist leaves a role started in between with no weekly
  wake. So cadences and named topics land first.
- **6, why the `wake` mark is on the delegate:** a designer's session ends
  for good when it parks
  (`temper/crates/temper-engine-service-stock/charters/designer.md`), so it
  never waits while its design is unfinished; a mark on `wait` would
  never be set. It marks the change it must see and goes on designing,
  and the mark serves the coordinator's later runs too. On `deliver`, as
  the `after` a design delivery follows, the plan of wakes would be fixed
  when the delivery is written, where the mark can be set or cleared as
  the design unfolds (the user agreed, 2026-12-06).
- **6, when the mark is needed:** most uncertainty reaches the designer
  by itself, as a question from an implementer told "check X first and
  ask if it doesn't hold", or as a failure. The mark is for the rest: the
  next design depends on how one change came out, while other changes
  are still live.
- **6, why a forced result is kept with the result:** the review found
  that a mark on a live delegate alone is lost as the delegate leaves
  its requester's live list, so a marked last success could ride along
  under `last_or_failure`, or the closer start before the requester
  judged it.
- **7, why the proof is recorded at filing:** derived from whether a
  claim names a test, leaving the test out would choose a person's
  acceptance and pass by the delivery check (the review).
- **7, why positive evidence:** a judged run reports what failed; a test
  that never ran fails nothing, so only its id among the passed ids
  shows that it ran (the review).
- **7, why a fixed flake count proves little:** a flake failing one run
  in ten passes three in a row by luck 0.9³ = 73% of the time; 29 clean
  trials bring luck under 5% at that rate, and 8 do for one in three.
- **7, why Wilson's lower bound:** a short history overstates a flake's
  rate: seen once in its first two runs, it reads as one in two and
  would ask for 5 trials. The bound asks for more trials the shorter or
  rarer the history (31 for one in 2), with no figure of its own (the
  user, 2026-12-06).
- **8, why the check is the closer's:** the closer already reads afresh
  before landing, including where the close job is skipped, and its
  holds already escalate to the goal; a return writes a finding without
  moving a branch, so the closer must check again on that write too.
- **8, why a person's release lands without it:** a hold's release is a
  person's override everywhere else; the findings left go back to their
  owners, so nothing is lost (the drafter).
- **8, why the set is fenced at the land step:** a finding routed later,
  a red filed under `wait: cleared` after the branch landed above all,
  can't be claimed in a branch that has already landed; its repair goes
  into the base as the goal's charter says (the review).
- **No upgrade paths:** the one deployment is the user's own, so the
  draft keeps no compatibility for live tasks, older contracts or old
  charter words; 13 lists what its redeploy needs instead (the user,
  2026-12-06).
