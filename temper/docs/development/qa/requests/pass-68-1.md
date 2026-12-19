# QA pass 68, request 1: 1 findings at 0772ed0e5a94

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 33. A new chat's body stays at its top when an answer longer than the body arrives, hiding the answer's end

Severity: medium

Surface: tui

Page: chat

Area: tui chat

Landings:
- goal 29913: The TUI's chat gives text room, with Working at its foot

Setup: temper/crates/temper-qa-tool/setups/tui-long-ready/

Reproduction:

```text
tui see "Ask temper"
tui key char "G"
tui key char "i"
tui key char "v"
tui key char "e"
tui key char " "
tui key char "H"
tui key char "e"
tui key char "l"
tui key char "l"
tui key char "o"
tui key char " "
tui key char "a"
tui key char " "
tui key char "l"
tui key char "o"
tui key char "n"
tui key char "g"
tui key char " "
tui key char "a"
tui key char "n"
tui key char "s"
tui key char "w"
tui key char "e"
tui key char "r"
tui key enter
tui see "Worked for"
```

Expected: The chat's body follows the conversation's end as it grows, until the person pages up (../../../design/client/tui/pages/README.md, Reading back): once the reply ends, its last line 'The last line of the answer.' stands above the blank row and 'Worked for 10 s'.

Seen: At 80x24, the person asked from the launchpad and never paged: once the reply ended the body still showed the conversation's head ('❯ Give Hello a long answer', the run line, then the answer down to 'Paragraph 4 of the long answer.'), with paragraphs 5 to 12 and 'The last line of the answer.' below the view and nothing saying so (no 'Latest', the working row reading 'Worked for 10 s'). Two PgDn reached the end. On setup tui-blocks-ready the same: a reply two rows longer than the body showed down to '2. Watch it land', its last paragraph 'That is all for now.' hidden until PgDn. Once the person had paged down to the end, a later send's lines were followed.

Evidence (kept beside the QA ledger):
- evidence/33/long-answer-at-end-of-run.txt
- evidence/33/long-answer-after-two-pgdn.txt
- evidence/33/blocks-answer-at-end-of-run.txt
- evidence/33/blocks-answer-after-pgdn.txt

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/tui-blocks-ready/: its files are beside this request, in pass-68-1/setups/tui-blocks-ready/, to move there
- temper/crates/temper-qa-tool/setups/tui-long-ready/: its files are beside this request, in pass-68-1/setups/tui-long-ready/, to move there
