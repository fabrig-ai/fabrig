# Completing a named review

A capped review answers whether this change has had the review its way requires. It does not certify every commit the change later produces. Its verdict still says exactly what the reviewer judged.

## 1. Which review

`max_verdicts` on a named agent verdict recipe is a whole number from 1 to 4,294,967,295. At least one change must name it, and every use must be as a blocking review on an agent-produced change. A nested change qualifies; a handed change, a whole-branch landing, an advisory review, another use or a default does not. The resolved `[[gates]]` entry and stored `WayGate` carry the optional limit. The record reader refuses the same invalid placements, including a gate from defaults. Absent means uncapped in both forms; even a stock change already commissioned without the limit keeps its own policy.

Stock Change and this repository's Change set `[tasks.review] max_verdicts = 1`. They add no review to Land, Goal or Milestone.

## 2. Which rule

A capped review shares no floor review. The stock's rule 1 asks no gate (`../../../protocol/configuration/stock-settings.md`, 1), so where the home supplies no landing rules a `change` is reviewed by its named gate alone, at that gate's identity, once. No explicit project or deployment review shares a capped review, even if its number or words equal the named gate's: each requirement keeps its source, and a floor gate beside the capped one is due and reviewed apart. Uncapped sharing (`../../ways/README.md`, 7) does not change. Scheduling, review briefs and landing judgement use the same identities.

A change's capped progress is kept by the named gate's identity (3), so a live change carries it over a start whatever the rules it held before.

## 3. Verdicts and the last repair

The hot change row (`ChangeHot`) holds bounded progress per named capped gate, empty if absent: the number of verdicts spent and what, if anything, they established. Advance it in the decision consuming the review child's terminal result. Redelivery or recovery of the same ending spends nothing twice. A real approval or request for changes spends one, even if superseded. No-verdict attempts spend none and retain their failure, retry and hold rules (`gates.md`, 1).

Ask at the change's own pushed head, never at a turn prefix. A verdict must still apply at the head and spec revision to establish anything: one racing cancellation for CI does not. A valid approval finishes the gate, even below the limit. Below the limit a valid request follows ordinary repair and re-review. The last valid request pins the gate, reviewed head, revision and findings **before** a clean queue update can move the repair's start. It owes the implementer a repair, not another review. Give the findings to the existing repair path under the producer recipe, spending the shared repair allowance (`repairs.md`, 1).

Keep the obligation, admitted repair child, its starting head and terminal result durably. Success alone is not discharge: read the branch afresh **after** the terminal and require its new tip to equal that child's confirmed push on that branch (`../writes.md`, 3). Neither a read already in flight nor one already gathered counts. Restart between success and readback still owes this proof. A failed or cancelled repair, even one that pushed, an unchanged tip, or a descendant merely containing the push does not finish the review. Hold and release as for repairs; retry only the repair, within its allowance. Keep the verdict and repair in the result; neither record nor post a reviewer approval for a repair.

## 4. What completion covers

Queue admission, turn formation, prefix judgement and merge use the same test: the named gate finished for this change's current spec revision, and the head under judgement is the change's admitted head or the current member's prepared prefix for that head. Ordinary repairs, resolutions and clean updates can admit later heads without reopening the review. Candidate CI, branch currency, human approvals and independent gates still need their own evidence. A cached merge judgement cannot authorize an amended or replaced member.

Amendment or adoption of an outside head on release invalidates both completion and any final repair obligation, **not** the count. A stale child cannot restore either. With verdicts left, judge afresh at the change's own head. At the limit with neither valid completion nor a valid repair owed, hold with the reason; for an amended spec say it needs a new change. Release never refills the cap. External drift detection is unchanged (`drift.md`, 1).

## 5. Later

No cap on a person's approval, repository check or independent landing rule.
