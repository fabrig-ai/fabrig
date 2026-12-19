# QA pass 50, request 1: 2 findings at 08f42d13d66b

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 13. A goal started from a request alone says it is proposing tasks from the draft

Severity: low

Surface: web

Page: work

Area: web goal page

Landings:
- goal 22885: Start goals from plain words, without a draft

Setup: temper/crates/temper-qa-tool/setups/project-landing/

Reproduction:

```text
web reload "/projects/1/goals"
web press button "Start one"
web input textbox "Name" "Tidy notes"
web input textbox "Request" "Add a notes file saying hello."
web press button "Start goal"
web see "Tidy notes"
```

Expected: a goal started from the person's words without a draft (../../../design/domain/agent/README.md) describes its planning without naming a draft it doesn't have

Seen: The goal's page, planning, reads under TASKS "Proposing tasks from the draft…" while the goal's words are only 'Tidy notes' and the request (ctl task show 1: no Draft: or Build line). goal.md, 2 still words the no-tasks line for a draft alone (line 134), so the page follows its design; the design was not brought along with the request-only start.

Evidence (kept beside the QA ledger):
- evidence/13/c71-goal-page.png

Earlier goals: none

## 14. A chat that started a goal shows no 'Started goal' line once the goal has ended

Severity: medium

Surface: web

Page: chat

Area: web chat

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
web reload "/chats"
web press link "T2"
web see "Started goal"
```

Expected: T2 shows the .turn-tool 'Started goal', away-mode, its state and 'Open' among its turns (../../../design/client/pages/README.md, After), with no condition on the goal being live

Seen: The goal started (task 3, words 'away-mode', 'Draft: <draft>' (the box project's away-mode draft), 'Chat: T2', 'Implement this draft. ...') and its page opened planning; the fake model then ended it at once ('Completed · The local goal wrote its report.', Goals lists 'away-mode · landed 04:26'). Back on T2, in Chat, Split and Draft, no 'Started goal' line is drawn: web see 'Started goal' times out after 60 s; the 'Start goal…' button is gone. The view draws the line only with the goal's chip (temper-client-view tests/chat_sheet.rs a_linked_goal_shows_its_link), so a chat whose goal has ended loses its record of starting it. Work's All also still says 'One draft.' with the Drafts card 'a goal starts from each' and draws no Goals chip, while /projects/1/goals shows 'Goals · 1'.

Evidence (kept beside the QA ledger):
- evidence/14/c72-chat-after-start.png
- evidence/14/c72-chat-look.txt
- evidence/14/c72-goal-page.png

Earlier goals: none
