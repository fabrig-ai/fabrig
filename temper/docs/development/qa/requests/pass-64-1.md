# QA pass 64, request 1: 4 findings at a600ce071e4f

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 28. temper help inbox names no offers: the inbox's concept page omits unattended chats' standing offers and --kind offers

Severity: low

Surface: ctl

Page: inbox

Area: help

Landings:
- goal 24005: A chat follows the work it started
- goal 28337: Owner approvals: exact checks, asked in Needs you

Setup: temper/crates/temper-qa-tool/setups/copy-chat-offered/

Reproduction:

```text
temper help inbox
```

Expected: the page lists --kind ending in offers and says unattended chats' offers follow the needs on the first page, --kind offers printing them alone (ctl-inbox.md); see: --kind offers

Seen: temper help inbox prints the inbox concept page, whose 'What it is' lists needs and updates only and never mentions offers or --kind offers; ctl inbox now prints a 'standing offers:' block after the needs. The words are on the separate page temper help ctl-inbox.

Evidence (kept beside the QA ledger):
- evidence/28/help-inbox.txt
- evidence/28/help-ctl-inbox.txt

Earlier goals: none

## 29. ctl change show names no sign-off wait: a change waiting on its owners' ask reads 'step: queued, queued: place 1'

Severity: medium

Surface: ctl

Page: inbox

Area: change

Landings:
- goal 24005: A chat follows the work it started
- goal 28337: Owner approvals: exact checks, asked in Needs you

Setup: temper/crates/temper-qa-tool/setups/ctl-hello/

Reproduction:

```text
forge push forgejo work/hello qa-so "Checks in .temper" ".temper/ci.toml" ".forgejo/workflows/check.yml"
ctl change open --project Hello --branch qa-so --title "Checks in .temper" --as-allowed --key qa-so-1
ctl change show 1 --until pull --json
ctl waits --project Hello
ctl change show 1
```

Expected: the change waits for an owner's sign-off over .temper/, the wait named in words, holding no queue place while it waits on its ask (../../../design/domain/forge/owners-sign-off.md)

Seen: while task 3 'Approve this change's landing as an owner?' waited and ctl waits listed 'sign-off at queued: task 3', ctl change show 1 printed 'step: queued' and 'queued: place 1' with no line naming the sign-off, its ask or its clock; its digest (785f37d539538c29) did not change when the ask opened, so change show --until changed timed out. The landing history says 'unready ... why approval' at the same time.

Evidence (kept beside the QA ledger):
- evidence/29/so-waiting.txt

Earlier goals: none

## 30. The owner's sign-off given in temper is not shown among the change's approvals

Severity: low

Surface: ctl

Page: inbox

Area: change

Landings:
- goal 24005: A chat follows the work it started
- goal 28337: Owner approvals: exact checks, asked in Needs you

Setup: temper/crates/temper-qa-tool/setups/ctl-hello/

Reproduction:

```text
forge push forgejo work/hello qa-so "Checks in .temper" ".temper/ci.toml" ".forgejo/workflows/check.yml"
ctl change open --project Hello --branch qa-so --title "Checks in .temper" --as-allowed --key qa-so-1
ctl change show 1 --until pull --json
ctl task take 3 --key qa-so-take
ctl task answer 3 --rev 0 --approve STATE "Approved as owner." --key qa-so-approve
ctl change show 1 --until landed --timeout 900
ctl change show 1 --json
```

Expected: a sign-off in temper is the change's evidence, its person, head and time, shown where the change's approvals are shown (../../../design/domain/forge/owners-sign-off.md)

Seen: after the owner approved task 3 and change 1 landed, ctl change show 1 --json has "approvals":[] and ctl change show 1 prints no approval or sign-off line; only the review gate's verdict shows. STATE is the contract's state as task show 3 printed it.

Evidence (kept beside the QA ledger):
- evidence/30/so-landed.txt

Earlier goals: none

## 31. ctl waits lists a change's sign-off wait after its ask's own party wait

Severity: low

Surface: ctl

Page: inbox

Area: waits

Landings:
- goal 24005: A chat follows the work it started
- goal 28337: Owner approvals: exact checks, asked in Needs you

Setup: temper/crates/temper-qa-tool/setups/ctl-hello/

Reproduction:

```text
forge push forgejo work/hello qa-so "Checks in .temper" ".temper/ci.toml" ".forgejo/workflows/check.yml"
ctl change open --project Hello --branch qa-so --title "Checks in .temper" --as-allowed --key qa-so-1
ctl change show 1 --until pull --json
ctl waits --project Hello
```

Expected: the change's sign-off wait is listed before the person task's own party wait, which names the same blocker (../../../design/domain/forge/owners-sign-off.md)

Seen: ctl waits --project Hello lists task 3's 'party person task 3 at role 0' first, then task 1's 'sign-off at queued: task 3', then task 1's delegate wait on task 3

Evidence (kept beside the QA ledger):
- evidence/31/so-waiting.txt

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/so-asked/: its files are beside this request, in pass-64-1/setups/so-asked/, to move there
