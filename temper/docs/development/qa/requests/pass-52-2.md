# QA pass 52, request 2: 1 findings at ef2180c8be31

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 20. chat show of a chat with its own copy never shows the person's opening words: its first turn reads 'Begin the work your brief describes.'

Severity: medium

Surface: ctl

Page: chat

Area: ctl chat show

Landings:
- goal 26058: Make the chat in its own copy start and answer

Setup: temper/crates/temper-qa-tool/setups/ctl-copy-chat/

Reproduction:

```text
ctl task release 1 --hold 1 --key qa-release-83
ctl task show 1 --until replied
ctl chat show 1
ctl chat start --project Hello "Where are the notes?" --as-allowed --key qa-chat-9
ctl task show 2 --until replied
ctl chat show 2
```

Expected: chat show reads the chat as a conversation: the person's first words 'Show me how the repository is laid out' (and 'Where are the notes?' for task 2) and the fake model's answer; temper help chat: chat show reads each turn's words, from the party and from the agent, the brief supplied to each run

Seen: chat show 1: 'run 2 began', 'turn 2.1', 'Begin the work your brief describes.', 'Hello from the local fake model.', 'run 2 ended'; chat show 2 the same under turn 3.1. The person's words are nowhere in chat show: they reach the model only inside the run's brief (task turn 2 3.1 prints the instructions, then '## Task', 'Where are the notes?', the Exits and the rest, before the cue), which chat show does not print. The template chat started beside it (--template chat) shows its brief's '## Task' and the person's words as its first turn's text. Later messages (task message) do show in chat show, as '5 · Where is the readme?' and '1: Where is the readme?'. task show 1 asked: keeps the words.

Evidence (kept beside the QA ledger):
- evidence/20/chat-show-1-copy-chat-s743.txt
- evidence/20/chat-show-2-copy-chat-s743.txt
- evidence/20/task-turn-2-3.1-copy-chat-s743.txt
- evidence/20/chat-show-2-template-fresh.txt

Earlier goals: none
