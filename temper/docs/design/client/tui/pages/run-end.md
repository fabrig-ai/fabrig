# A run's end in a conversation

What a conversation the TUI draws, a chat's or a talk's, says where a
run ended without its words to the person: the user's request of
2026-12-05, from a chat whose run parked partway through its checks,
which the terminal drew as nothing, so that the conversation ended on
the agent's "I'll make it neutral…" as if all were well, and whose next
six runs were each refused for six minutes, which it drew as nothing
either. A run that ends with its words to the person, or an offer,
draws nothing more, as before. Every frame below is illustrative.

## 1. The line

Illustrative, at 100 columns, a run parked mid-work:

```
✦ Only my own fixture. I'll make it neutral so nobody reads it as fabrig's wording:

▸ Edit, wait

⏸ Stopped without replying, and its command "Run the brief's exit tests" was cut short. Send
  anything to carry on.
────────────────────────────────────────────────────────────────────────── ways description ──
❯ Send anything to carry on, or ← to leave.
```

and after the person's words, while its runs can't start:

```
❯ I don't see your offer

⚠ Couldn't start its run · trying again (4 tries, 5 min)
```

- **Once, where it ended:** at the run end's place in the thread's
  order (`c::Activity::RunEnded`), as a turn's time stands
  (`chat.md`, 1, *a turn's time*), and in that line's place: a run end
  this document draws a line for has no "Worked for" line, and every
  other keeps its own. It scrolls up with the conversation's lines and
  is drawn again in the same place, never after the conversation's
  last line.
- **Not the agent's words:** its glyph and words in `tui-hint`, never
  "✦", wrapping at the entry's indent as skein wraps a paragraph
  (skein's `ui/screen.md`, 5.1); a refusal while the chat still tries
  in `tui-warn` (`../theme.md`, 2, *Its tokens*).
- **Its words,** the first of these that holds for the run's end:
  - *At a bound:* an end whose `bound` names what ran out
    (`jig/docs/design/domain/tasks/lifecycle.md`, 12.1, *What stopped
    it*), parked or failed:
    "⏸ Paused at its 1 hour limit. Its work is saved; send anything to
    carry on.", the bound in words: its time in whole hours where it is
    whole hours, "1 hour", "8 hours", else in whole minutes, "45
    minute"; its turns, "64 turn"; its spend, "⏸ Paused: its budget is
    spent. Its work is saved." This holds after a reply too, since the
    run stopped at its limit, not because it was done.
  - *Parked without a reply:* an end `parked` where the person's latest
    words before it, the chat's request among them, have no reply
    since: no run that ended between them and this end, this one
    included, replied. A run replied where its last committed turn
    holds the agent's words, its text or an accepted `finish`'s words,
    or delivered an offer (`copy.md`, 3). "⏸ Stopped without replying.
    Send anything to carry on."; where its end cut a background
    command short (its `cut`, the same section), "⏸ Stopped without
    replying, and its command "WORDS" was cut short. Send anything to
    carry on.", WORDS the first described one's description as its call
    gave it; with more, "and its commands "WORDS" and N more were cut
    short"; with none described, "and a command it started was cut
    short", or "and N commands it started were cut short".
  - *Refused:* a streak of refused ends, each run end `refused` with no
    other end between, draws one line, at its first end's place,
    updated in place as the streak grows and never one per try:
    - while the chat still tries, its status retrying or working
      (`shared::running`'s facts, as the waiting row reads them,
      `working-row.md`, 1, *While the chat waits*): "⚠ Couldn't start its run
      · trying again (N tries, TIME)", in `tui-warn`, N the streak's
      refused ends, TIME from its first run's beginning to its latest
      end, in the run's words for a time (`working-row.md`, 1, *Its time*);
    - once a later run begins: "⚠ Couldn't start its run for TIME", in
      `tui-hint`, TIME from the streak's first run's beginning to the
      later run's beginning;
    - refused for good, the streak the conversation's last run end and
      the chat neither trying nor working nor ended: "⚠ Couldn't start
      its run, and stopped trying. Send anything to try again."; on a
      chat that has ended, "⚠ Couldn't start its run."
  - *Stopped:* an end `cancelled`, the person's Esc or `/pause` among
    them: "⏸ Stopped. Send anything to carry on."; `suspended`, its
    worker stopped or restarted: "⏸ Its run stopped with its worker.",
    then " Trying again." while the chat tries, else " Send anything to
    carry on."
  - *Lost:* an end `failed` of class `lost`: "⏸ Its run was lost.",
    then as a suspended one's.
  - *Failed:* any other `failed` end: "⚠ Its run failed.", then as a
    suspended one's.
  - *Otherwise* none: a run that replied, finished, or delivered an
    offer keeps its "Worked for" line alone, as before.
- **Its words are the TUI's own,** but the bound's figures and a
  command's words, which are the run's.

## 2. The box while it stands so

While the conversation's last line is a run end's line that says "send
anything to carry on" or "try again", and the chat neither works nor has
ended, the box's placeholder says "Send anything to carry on, or ← to
leave." in place of "Reply, or ← to leave." (`chat.md`, 1, *The foot*).
Words sent then are the person's words as ever: the next run starts
from them, and the line stays where it was.

## 3. On the web

The browser's run log, the task page's and a chat's (`../../pages/tasks.md`,
3), says each end in its own words where it said only "Run N ended"
before: "Run N parked", "Run N paused at its 1 hour limit", "Run N
couldn't start", "Run N was stopped", "Run N was lost", "Run N failed",
and after a parked or failed one whose end cut commands short, ",
cutting short "WORDS"", the first described one's, and " and N more",
or ", cutting short a command" where none was described; its suspended and invalid
words as they were. It names no reply: the log is a run's, not a
conversation's.

## 4. Open questions

- **A refusal's cause** is another goal's ("Fix Claude chats blocked by
  a missing tool handshake"): the line says the runs couldn't start, not
  why, since a refused end carries no reason to the client.
