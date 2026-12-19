# QA pass 50, request 4: 2 findings at 10d9aa081816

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

Note from temper/draft/qa (12-01): Work's Goals chip stays hidden while the project's Goals setting is Hidden, as designed (temper/docs/design/client/pages/README.md; the answer to goal 26686's question 255003), so that part of this expectation is withdrawn. What is left to fix is Goals listing the landed goal as 'needs you' and under way: pass 50 still saw it at 10d9aa0818, which holds goal 26686's repair (13ec0de2fb), so that repair didn't reach this case.

Seen: Goals (All) reads '1 goal, 1 under way.' and its one row is 'away-mode · needs you', linking to the goal whose page says landed; Goals' Ended filter and Under way filter both show 'None.'. Work's All draws only 'One draft.' and Drafts · 1, with no Goals chip and no goal; Home draws no goal either. Reloads keep it so. In pass 50's earlier walk of finding 14, Goals listed 'away-mode · landed 04:26'.

Evidence (kept beside the QA ledger):
- evidence/22/goals.txt
- evidence/22/work.txt
- evidence/22/goals-landed-needs-you.png

Earlier goals:
- goal 26686

## 26. Home and Work count B0's one plan question twice: 'Two things need you.' and the goal's 'Waits on you: two questions.'

Severity: medium

Surface: web

Page: home

Area: web/home

Landings:
- goal 26685: Mark a goal waiting on your question on Home and Work

Setup: temper/crates/temper-qa-tool/setups/b0-plan-home/

Reproduction:

```text
web reload "/projects/2"
web see "Waits on you"
web press link "Work"
web see "Waits on you"
```

Expected: While the work's one plan question waits, widget's Home reads 'One thing needs you.' with Needs you · 1 holding the plan question whole, and Where things stand's CSV goal line and Work's In flight card read 'Waits on you' for that one question (landing 616; parts.md, 5: a delegate's question to a conversation its person answers is the conversation's row, while the work waiting on its answer is the asker's; each need once). b0-plan-home's README, written when the recipe was made at ef2180c8be, records 'One thing needs you.' and Needs you · 1.

Seen: At 10d9aa0818 Home reads 'Two things need you.', the rail 'Needs you 2', and NEEDS YOU · 2 draws the plan question whole on the chat's card ('Add CSV export to widget. Before anything is changed... · a question · 8 h 4 min', 'Tell it something else') and again as a row with the same words and 'Answer'. Where things stand's goal line reads '! Add CSV export to widget. Before changing anything... 1 / 1 needs you' with 'Waits on you: two questions.'; Work's In flight card, first and outlined, reads '! Waits on you: two questions.'. ctl inbox on b0-plan lists the same words as question 2 of task 1 (the chat) and question 2 of task 2 (the goal, at role 0): one plan asked, two needs drawn. Work's filters are All and Waits, with no Goals chip while the goal is in flight (finding 22's Work part).

Evidence (kept beside the QA ledger):
- evidence/26/home-1280.png
- evidence/26/work-1280.png
- evidence/26/home-look.txt

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/milestone-held/: its files are beside this request, in pass-50-4/setups/milestone-held/, to move there
