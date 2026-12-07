# temper ctl inbox

Kind: reference

Read what waits on your party, then its updates.

## inbox

```
inbox [--project PROJECT] [--kind questions|proposals|escalations|person-tasks|results|replies|offers] [--root TASK] [--after CURSOR] [--since DIGEST] [--until CONDITION] [--timeout DURATION]
  --project PROJECT: a project's name or number; optional. Only this project
  --kind questions|proposals|escalations|person-tasks|results|replies|offers: one of questions, proposals, escalations, person-tasks, results, replies or offers; optional. Only this group
  --root TASK: a number; optional. Only what waits under this goal, or offers of this chat, by its task number
  --after CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read on
  --since DIGEST: a digest, as a read prints it; optional. Wait until it differs from the read that printed DIGEST
  --until CONDITION: a condition; optional. Wait until it holds: waiting, updates, or changed
  --timeout DURATION: a duration: seconds, or a number with s, m or h, at most 3600 seconds; optional. How long a wait lasts; 300 seconds when absent, at most 3600
Read what waits on your party, then its updates
Prints: A line per item, its task and what waits; a question's words, cut and marked past the line's bound, then `read whole: task activity TASK` when cut and `answer: task answer TASK N TEXT`; a person task's `read: task show TASK`; unattended chats' standing offers with their accepts on the first page; then `read on with: inbox ... --after CURSOR` or `no more`, and, unfiltered, `digest: inbox`
--json: the record inbox.
Key: none.
Questions, proposals, escalations and person tasks come first.
A chat's card is a person task; under it, `asks about task T's question Q` names the question it asks about.
Unattended chats' offers follow the needs on the first page only;
--kind offers prints them alone. Updates (results and replies)
follow once needs are read whole. A page holds at most 32 inbox
rows, apart from offers. A filtered or continued read has no digest:
wait on the inbox unfiltered.
```
