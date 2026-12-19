# QA pass 55, request 2: 1 findings at 10d9aa081816

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 27. One plan question is counted as two on Home: 'Two things need you.' and 'Waits on you: two questions.'

Severity: low

Surface: web

Page: home

Area: web / home

Landings:
- goal 24632: Home becomes a compact summary, what needs you first

Setup: temper/crates/temper-qa-tool/setups/b0-plan-home/

Reproduction:

```text
web reload "/projects/2"
web see "Waits on you: two questions."
web press link "Work"
web see "Waits on you"
ctl inbox --kind questions --json
```

Expected: The goal asked one question, its plan's go-ahead; Home's headline says one thing needs you, Needs you · 1, and the goal's reason reads 'Waits on you: one question.' on Home and Work (../../../design/client/pages/README.md: each need once).

Seen: Home reads 'Two things need you.' and 'Needs you · 2': the plan question drawn whole, then the same words again as a line 'Plan: update `src/main.rs` …' with Answer. Where things stand and Work's card read 'Waits on you: two questions.'. ctl inbox --kind questions lists the one question twice, '1 · question 2' (task 1, the chat relaying it, selection goals [1]) and '2 · question 2' (task 2, the goal, waiting on role 0 in project 2, selection goals [2,1]), the same words and time. The client's join counts each row as a need naming the goal. Earlier in this pass, on b0-plan walked at this place, task 2 waited on 'you: question 2 of task 2' and the inbox held one row, so Home read 'One thing needs you.'; the restored b0-plan-home copy (made at ef2180c8be31) holds both rows. Pass 50's note on b0-plan saw the same doubled inbox.

Evidence (kept beside the QA ledger):
- evidence/27/f21-home.txt
- evidence/27/f21-work.txt
- evidence/27/f22-work-1366.png
- evidence/27/f22-inbox.json.txt

Earlier goals: none
