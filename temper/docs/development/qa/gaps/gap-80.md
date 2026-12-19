# QA gap 80: fake

Kind: fake

Owner: temper/draft/qa

Landing 653: goal 29211, A chat's calls show live, and whole on Ctrl-t

Commit: 43de874634d82d575d78b239e792575a028f908c

Session: 813

Why: Case 106's live form (a run's present form with '…' and the call under way on a '└' line while the chat works) can't be held on screen: the local fake model answers a scripted turn's see calls and its reply within a second, so the first look after Enter shows '✦ …' and the next the ended run. Judging it needs a fake model cue that holds a turn (a delay before a turn's lines, or a call whose result waits) for some seconds.

Case 106: tui / chat

Landing 653; setup tui-chat; adds: 
- do: Open the TUI's newest chat row (the Ask temper chat answered by the local fake model) and read the conversation
  expect: A run of calls reads as one line: a '▸' and its name with the call's description and time once ended (e.g. 'Listed goals, read N tasks  8 s'); while the chat works, the present form with '…' and the call under way beneath on a '└' line (../../../design/client/tui/pages/README.md, a run of calls)
  see: ▸
- do: Press Ctrl-t on the conversation
  expect: Every run opens into its calls in order, each '▸ tool argument' with its result whole under a '└'; the quiet line says 'every call shown' and 'Ctrl-t hides them' (../../../design/client/tui/pages/README.md, Every call shown)
  see: every call shown
- do: Press Ctrl-t again
  expect: Runs fold back to their one line each; the quiet line no longer says every call shown
  see: ▸

A landing closes this gap with the trailer `QA-gap: 80`.

