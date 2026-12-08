# Cap a Change way's review

Draft, 2026-12-08. A way can bound how often one of its reviews returns a verdict. If the last reviewer asks for changes, the change must make that repair, but need not ask that reviewer to judge it again. The deployment's shared repair allowance is not this cap.

## 1. Opt in on the named review

Set `max_verdicts = N` (a positive `u32`) on a blocking agent review recipe in `.temper/ways/NAME.toml`:

```toml
[tasks.review]
executor = { agent = "reviewer" }
contract = "verdict"
max_verdicts = 2
```

The way's `executor = "change"` recipe names `review` in `gates`. Start with changes that have an agent producer, not handed changes or whole-branch closers. Reject the key on advisory gates, defaults, and recipes also used outside this scope. The recorded change text rejects a capped gate on a handed change or closer, or one labelled advisory or from defaults. Omission changes nothing, including for stock ways. This project's Change way can opt in separately (`temper/docs/design/protocol/way-file.md`, 3 and 7.1).

Resolve the cap into that gate's `[[gates]]` entry in the work's change text and into the stored `WayGate`. Old text and rows without it are uncapped. A capped gate keeps its own gate number even if its reviewer matches the floor's: both may run, and satisfying one by repair cannot satisfy the floor's review. The cap bounds verdicts for that named gate, not all reviews on the change. Uncapped gates retain their existing sharing rule (`temper/docs/design/domain/ways/README.md`, 7 and 9).

## 2. Count the verdict; require the repair

- **Count on terminal delivery.** The forge already receives a review child's terminal at `delegate_result` / `record_review`, with its gate, asked head and spec revision. Write the count and verdict consumption in the same hot-row update that retires the child, before acting on the result. A replay cannot count that child twice. A returned `approve` or `request-changes` spends a round even if superseded or if it races CI cancellation; it proves nothing in those cases. An attempt ending without a verdict uses the existing failure/retry path and spends no round (`temper/docs/design/domain/forge/change/gates.md`, 1).
- **Approval and repair.** Approval satisfies the gate while fresh and ends the loop. If later invalidated, the gate can ask again only within its remaining allowance. A current request before N uses ordinary repair and re-review. For the Nth request, the change must establish that it still applies to the current spec and branch or active turn target. Before updating the branch or leaving the round for the repair, durably record that the repair is owed, pinning the gate, reviewed commit, revision and remarks. A clean update or round departure on the way to this repair does not discard the findings; an already superseded verdict cannot create the obligation. Every repair still takes its ordinary permissions, branch writer and shared `forge.change_policy.repairs` allowance (`temper/docs/design/domain/forge/change/repairs.md`, 1).
- **Prove the final repair succeeded.** Keep the matching repair child's identity, starting head and terminal result across restart. A branch read issued after a successful terminal must confirm a new commit attributable to that child's write, using the forge's existing write/readback record. A read issued earlier does not count, even if its facts are already parked for judgement. Persist satisfaction at the verified head and reviewed spec revision before advancing; do not attach it to a newer spec. A failed repair that pushed, a cancellation, no change or an unverified push gives no satisfaction. Release may retry the same still-current repair under the shared allowance, never ask for verdict N+1.
- **Advance only this gate.** Both review schedulers (`gating` and `judging`) enforce the cap. The gate's satisfaction by repair obeys the same head and spec checks as approval at queue admission, turn formation, prefix judgement and merge, even before an amended change takes its next step. Preserve the refusal and the repair in the result; do not record a reviewer approval. CI, up-to-date checks, approvals and every other gate still apply.
- **Storage.** Keep the cap with `ChangeWay` and a bounded record per capped gate with `ChangeHot`, in the existing family with absent/empty defaults. Progress belongs to the gate number in the recorded way. Do not infer it from the latest gate report or the shared repair count.

## 3. Proposed tests

- **Ways and store:** resolve, rewrite and restore a named cap; reject zero, overflow and misplaced settings, including mixed recipe use. Old text and stored layouts read uncapped. A capped gate with the floor's charter stays distinct; a second gate keeps its own count.
- **Focused forge/domain:** approve before N; then in a separate case, refuse twice with N=2. Check both repair briefs, no review N+1, and that each other requirement can still block landing. Check that the final repair keeps the right remarks through a queue update and after a turn round that refused at its prefix has ended. Verify that only a conflict-free, proved `clean` prefix can carry satisfaction from the repair head. Cover failure after a push, cancellation, unchanged head, unrelated push, and shared repair allowance exhaustion.
- **Replay and races:** retry a no-verdict failure without spending a round; repeated no-verdict failures hit the existing attempt hold. Count a real verdict racing CI cancellation without giving it effect. Replay a consumed terminal and restart with the final repair owed, in flight, after the terminal but before readback, and after satisfaction but before readiness. Assert no duplicate consumption or delegation, early ready, or extra review. Amend during review, during the final repair, between ready and turn formation, and between prefix proof and merge admission. An exhausted `exact` gate at a distinct prefix holds and names the reason.

## Open questions

**Should the cap reset when the spec or review target changes?**

1. **Keep one hard cap (recommended).** A stale verdict spends a round but proves nothing. If an amendment, a later material repair for CI or another gate, or a distinct review target leaves no valid satisfaction and no rounds, hold with the gate's name, count and reason. Release cannot reset the cap; a requester can start a new change. Use `clean` where appropriate on turn ways: an `exact` gate can spend its last verdict on the branch and still need one at a distinct prefix (`temper/docs/design/domain/landing.md`, 3).
2. **Give amended specs or distinct targets a new allowance.** This preserves the ability to keep reviewing those changes, but allows more than N verdicts per gate on one change. Letting old satisfaction stand instead would weaken what the gate vouches for.
3. **Tell me something else.**
