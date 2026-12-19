# QA pass 71, request 1: 1 findings at db0ca9e76c19

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 34. A running TUI chat never names the call it is making: only 'Working · N s' while a read is under way

Severity: medium

Surface: tui

Page: chat

Area: tui chat

Landings:
- goal 29211: A chat's calls show live, and whole on Ctrl-t
- goal 29766: A running chat names the call it is making

Setup: temper/crates/temper-qa-tool/setups/tui-call-held-fresh/

Reproduction:

```text
tui see "Where you left off"
tui key paste "/ask What does held.txt on qa-held say?"
tui key enter
tui key alt "M"
tui key alt "M"
tui key alt "M"
tui see "was read after its hold"
```

Expected: While the seven-second read of held.txt is under way, the chat's run line reads the present form with '…' and no time ('▸ Reading held.txt…'), with the call under way beneath on a '└' line naming its argument, '└  file work/hello held.txt qa-held', its time following from 2 s (../../../design/client/tui/pages/README.md, a run of calls: While it runs, The call under way).

Seen: Every frame drawn during the hold, marked with Alt+M about every 0.85 s and printed from the TUI's recording, shows only '❯ What does held.txt on qa-held say?' and '✦ Working · 0 s … 6 s · Esc stops it': no '▸' line and no '└' line. The run appears only once the call has ended, as '▸ Read held.txt  7 s' with the reply. The activity shows that turn 1, which holds the see call, committed 7.2 s after the run began and 17 ms before turn 2, so only the run state's call could name it while it ran, and the TUI drew nothing from it. The drive's own 'tui see "Reading held.txt"' and 'tui see "└  file work/hello held.txt qa-held"' passed their deadlines too.

Evidence (kept beside the QA ledger):
- evidence/34/held-mark-07-working-0s.txt
- evidence/34/held-mark-10-working-3s.txt
- evidence/34/held-mark-13-working-6s.txt
- evidence/34/held-mark-15-ended.txt
- evidence/34/task4-activity.json

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/tui-call-held-ask/: its files are beside this request, in pass-71-1/setups/tui-call-held-ask/, to move there
- temper/crates/temper-qa-tool/setups/tui-call-held-fresh/: its files are beside this request, in pass-71-1/setups/tui-call-held-fresh/, to move there
- temper/crates/temper-qa-tool/setups/tui-call-held-ready/: its files are beside this request, in pass-71-1/setups/tui-call-held-ready/, to move there
