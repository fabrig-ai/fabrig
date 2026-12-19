# QA pass 50, request 5: 1 findings at 324bc9430ae4

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 32. Ctrl-t on a chat at its end draws the conversation from its top: the agent's reply leaves the screen though the person never paged up

Severity: low

Surface: tui

Page: chat

Area: tui chat

Landings:
- goal 29211: A chat's calls show live, and whole on Ctrl-t

Setup: temper/crates/temper-qa-tool/setups/tui-calls-ready/

Reproduction:

```text
tui see "Ask temper"
tui key paste "What goals does Hello have?"
tui key enter
tui see "\xe2\x96\xb8 Listed goals"
tui key control "t"
tui see "every call shown"
```

Expected: With the chat's body at its end (the person has not paged up), Ctrl-t opens every run into its calls and the body keeps following the conversation's end as it grows, so the last call's result and the agent's reply 'Hello has no goals yet. This chat is task 1.' stay in view, as chat.md's Every call shown draws it 'at a run's end' (the reply under the last call, above the quiet line) and 'Reading back' says the body follows the conversation's end until the person pages up (../../../design/client/tui/pages/README.md).

Seen: Before Ctrl-t the 80x24 frame drew the whole chat: the question, '▸ Listed goals, read 1 task, read 1 doc', '✦ Hello has no goals yet. This chat is task 1.'. After Ctrl-t the body starts at the question's row: '▸ see goals' with its result, '▸ see task 1' with its six lines, '▸ see help' with the first lines of the index's result, and the reply is off screen; eight PgDn reach the end of the help result and the reply. The quiet line reads 'every call shown · Ctrl-t hides them'.

Evidence (kept beside the QA ledger):
- evidence/32/folded.txt
- evidence/32/ctrl-t-opened.txt
- evidence/32/opened-paged-to-end.txt
- evidence/32/ctrl-t-closed.txt

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/tui-calls/: its files are beside this request, in pass-50-5/setups/tui-calls/, to move there
- temper/crates/temper-qa-tool/setups/tui-calls-ready/: its files are beside this request, in pass-50-5/setups/tui-calls-ready/, to move there
