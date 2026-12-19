# QA pass 55, request 1: 1 findings at ef2180c8be31

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 21. A goal waiting on the person's question is not marked 'Waits on you' on Home's Where things stand or on Work

Severity: medium

Surface: web

Page: home

Area: web / home

Landings:
- goal 24632: Home becomes a compact summary, what needs you first

Setup: temper/crates/temper-qa-tool/setups/b0-plan/

Reproduction:

```text
web reload "/projects/2"
web press button "Skip"
web reload "/projects/2"
web see "Where things stand"
web see "Waits on you"
web press link "Work"
web see "Waits on you"
ctl task show 2
ctl inbox --kind questions --json
```

Expected: The CSV goal (task 2), whose plan question waits on the person, is marked '!' in the signal colour on Home's Where things stand with its reason beneath, 'Waits on you: one question.', and on Work its card is drawn first, outlined, with that reason as its first line (../../../design/client/pages/README.md).

Seen: Home's Where things stand · 1 in flight draws the goal as '▸ Add CSV export to widget. Before changing anything, have the work inspect the… · 1 / 1 · running' with no mark and no reason line; Work's In flight · 1 card reads 'goal · … · Task by task · 82 of 621782 spent / One of one tasks done.' with no reason; 'web see "Waits on you"' fails on both. ctl task show 2 reads 'waiting on: you: question 2 of task 2' with 'party question 2 at you', but the inbox row for that question names task 1 (the chat, its requester) with selection goals [1], so no open need names task 2 and the client's join (temper-client-domain-pages/src/pages/attention.rs, join/names) finds none for the goal's card. The chat holds no changes, so it has no line of its own either: nothing on Home or Work says the work waits on the person.

Evidence (kept beside the QA ledger):
- evidence/21/c80-home.txt
- evidence/21/c80-work.txt
- evidence/21/c80-home-1366.png
- evidence/21/c80-work-1366.png
- evidence/21/c80-inbox.json.txt
- evidence/21/c80-task2.txt

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/b0-plan-home/: its files are beside this request, in pass-55-1/setups/b0-plan-home/, to move there
