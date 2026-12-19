# QA pass 50, request 3: 1 findings at ef2180c8be31

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 22. A landed goal is listed on Goals as needing you and under way, and Work's All draws no goal

Severity: medium

Surface: web

Page: chat

Area: web / work

Landings:
- goal 22885: Start goals from plain words, without a draft

Setup: temper/crates/temper-qa-tool/setups/chat-draft/

Reproduction:

```text
web reload "/chats"
web press link "T2"
web press button "Draft"
web press button "Start goal\xe2\x80\xa6"
web see "Start a goal from"
web press button "Start goal"
web see "planning"
ctl task show 3
web reload "/projects/1/goals"
web reload "/projects/1/goals?state=ended"
web reload "/projects/1/goals?state=live"
web reload "/projects/1/work"
```

Expected: Once task 3 has ended (ctl: Ended, Completed; its page 'landed', 'Landed at 11:49'), Goals lists it under Ended with 'landed CLOCK', its intro '1 goal, 0 under way.' style counts, and Work's All draws it with the Goals · 1 chip, since a filter draws while the goals' reads list a goal, live or ended (../../../design/client/pages/README.md, Its filters; Goals, Its intro and Its filters)

Seen: Goals (All) reads '1 goal, 1 under way.' and its one row is 'away-mode · needs you', linking to the goal whose page says landed; Goals' Ended filter and Under way filter both show 'None.'. Work's All draws only 'One draft.' and Drafts · 1, with no Goals chip and no goal; Home draws no goal either. Reloads keep it so. In pass 50's earlier walk of finding 14, Goals listed 'away-mode · landed 04:26'.

Evidence (kept beside the QA ledger):
- evidence/22/goals.txt
- evidence/22/work.txt
- evidence/22/goals-landed-needs-you.png

Earlier goals: none
