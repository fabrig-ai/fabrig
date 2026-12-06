# temper ctl task

Kind: reference

Tasks: read one and its parts, exchange chat files, and act on it.

## task list

```
task list --project PROJECT [--label chat|goal] [--tracked] [--mine] [--ended] [--order activity|priority] [--after CURSOR] [--parent TASK] [--since DIGEST] [--until CONDITION] [--timeout DURATION]
  --project PROJECT: a project's name or number; required. The project
  --label chat|goal: one of chat or goal; optional. Only chats, or only goals
  --tracked: a switch. Only tracked tasks
  --mine: a switch. Only the tasks your party asked for
  --ended: a switch. Ended tasks, not live ones: a project's ended goals; ended chats with --mine, a task's ended delegates with --parent
  --order activity|priority: one of activity or priority; optional. By last activity or by priority; by number when absent
  --after CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read on
  --parent TASK: a number; optional. Only this task's delegates
  --since DIGEST: a digest, as a read prints it; optional. Wait until it differs from the read that printed DIGEST
  --until CONDITION: a condition; optional. Wait until it holds: changed
  --timeout DURATION: a duration: seconds, or a number with s, m or h, at most 3600 seconds; optional. How long a wait lasts; 300 seconds when absent, at most 3600
Read a project's tasks, a line each
Prints: A line per task, its number, kind and phase, then `read on with: task list ... --after CURSOR` or `no more`. An empty page that goes on prints `none on this page; read on with: task list ... --after CURSOR`. The first page of live tasks also has a digest
--json: the record tasks.
Key: none.
A page holds at most 32 tasks. Live and ended tasks are read apart.
Only the first page of live tasks has a digest to wait on.
```

## task show

```
task show TASK [--tree] [--activity COUNT] [--run] [--output] [--since DIGEST] [--until CONDITION] [--timeout DURATION]
  TASK (task): a number; required. The task's number
  --tree: a switch. Add its live tree of delegates
  --activity COUNT: a count from 1 to 32; optional. Add its latest COUNT lines of activity
  --run: a switch. Add its live run
  --output: a switch. Add its processes and the first page of their kept output
  --since DIGEST: a digest, as a read prints it; optional. Wait until it differs from the read that printed DIGEST
  --until CONDITION: a condition; optional. Wait until it holds: ended, waiting-on-me, held, replied, offered, phase:PHASE, or changed. PHASE is a live phase in any case: waiting, idle, due, preparing, claimed, running, backing-off (or BackingOff), active, closing or held
  --timeout DURATION: a duration: seconds, or a number with s, m or h, at most 3600 seconds; optional. How long a wait lasts; 300 seconds when absent, at most 3600
Read a task: its state, what it waits on, and the acts you may take
Prints: `task N`, its kind, phase, project and tracking, its fields, `acts:` and a digest; each part asked for after it, with its own digest
--json: the record task.
Key: none.
`acts:` lists the calls the engine offers your party, ready to copy.
An act marked `(no tool)` has no tool here yet; one followed by a
colon and a reason is refused as it stands; one marked `proposed
to` asks another party first. A change task adds `next:` and the
call that reads its change. An ended task prints its result.
A model choice with a named speed ends with `at SPEED`.
A chat in its own copy lists handed and sent files after its documents.
Text reads and waits fill `asked:` from the specification within their output
bounds. If words remain, `task text TASK --field specification --from OFFSET`
reads on from the first undisplayed byte. JSON keeps the bounded overview
and its digest.
```

## task activity

```
task activity TASK [--before CURSOR] [--limit COUNT]
  TASK (task): a number; required. The task's number
  --before CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read further back
  --limit COUNT: a count from 1 to 32; optional. At most COUNT lines
Read a task's activity from its end
Prints: A line per event, oldest first, then `read on with: task activity TASK --before CURSOR` or `no more`
--json: the record activity.
Key: none.
A turn's conversation prints whole; read its supplied system text with task turn TASK TURN.
Each part is cut at 64 KB with `read on with:`;
a turn past a page's bytes prints as its size and
`read with: task turn TASK TURN`.
With `--limit`, the page keeps its last COUNT lines, and `read on
with:` repeats the read without the limit.
```

## task turn

```
task turn TASK TURN [--part PART] [--from OFFSET]
  TASK (task): a number; required. The task's number
  TURN (turn): an attempt and a turn, A.T; required. The attempt and turn, as A.T, as task activity prints them
  --part PART: a number; optional. Only this part
  --from OFFSET: a number; optional. From this byte of the part
Read one turn of a task's run, part by part
Prints: With --part, a cut part first prints `part P page N of M holds B bytes;` and the bytes left with the call that reads on, or `no more`; then a turn's header, then its words including the brief supplied to the run, calls and results in order; a cut part ends with `N bytes left; read on with: task turn TASK TURN --part PART --from OFFSET` or `no more`
--json: the record turn.
Key: none.
Read task activity TASK to find the attempt and turn as A.T, then
task turn TASK A.T. Archived turn text includes the brief supplied to the run,
with the selected charter-part instructions, charter document sections and
their recorded commits. These are the retained supplied words. Older turns
that did not retain system text have that context unavailable; task text
and current settings cannot recover it.
A part prints at most 65536 bytes at a time. A turn past ctl's
bound prints its size and `past the limit; report it`, and one it
cannot decode `unreadable; report it`, both with exit 0: report
either as a finding.
```

## task run

```
task run TASK [--since DIGEST] [--until CONDITION] [--timeout DURATION]
  TASK (task): a number; required. The task's number
  --since DIGEST: a digest, as a read prints it; optional. Wait until it differs from the read that printed DIGEST
  --until CONDITION: a condition; optional. Wait until it holds: ended, or changed
  --timeout DURATION: a duration: seconds, or a number with s, m or h, at most 3600 seconds; optional. How long a wait lasts; 300 seconds when absent, at most 3600
Read a task's live run: its attempt, its call in flight, its words so far
Prints: `run: A` or `run: none`, the call in flight, the words so far, and `digest: run`
--json: the record run.
Key: none.
With `--until ended`, it returns when the run ends, or at once when the task has no live run; a watch that ends with no read of it delivered is refused: `gone`, status 2.
```

## task message

```
task message TASK [WORDS] [--file PATH]... --key KEY
  TASK (task): a number; required. The task's number
  WORDS (text): text, at most 1048576 bytes, or - to read stdin; optional. The words; required when there is no --file
  --file PATH: text, at most 1048576 bytes; repeated, at most 16. A regular file to send to a chat in its own copy
Send words to a task or files to a chat
Prints: Each `sent file K: NAME, SIZE bytes`, then `done: task N, message` if it took words
--json: the record message.
Key: --key KEY, required.
All paths must be readable regular files, each at most 1048576 bytes locally.
Files are sent in order, then the words, if any. If a file is refused, files
already admitted stay waiting and the words aren't sent.
Words to a change reach its producer when the producer is active or held while active.
An act that is not offered exits 2: task message: task N takes no words; to direct it, amend it: task amend N --spec FILE REASON
```

## task answer

```
task answer TASK QUESTION TEXT [--key KEY]
  TASK (task): a number; required. The task's number
  QUESTION (question): a number; required. The question's number, as the inbox prints it
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; required. The answer
task answer TASK --rev REV CHOICE TEXT [--key KEY]
  TASK (task): a number; required. The person task's number
  --rev REV: a number; required. The person-task revision shown by task show
  CHOICE (choice): a number; required. The contract's choice code
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; required. The reason for this choice
task answer TASK --rev REV TEXT [--key KEY]
  TASK (task): a number; required. The person task's number
  --rev REV: a number; required. The person-task revision shown by task show
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; required. The answer in words
task answer TASK --rev REV --approve STATE [TEXT] [--key KEY]
  TASK (task): a number; required. The person task's number
  --rev REV: a number; required. The person-task revision shown by task show
  --approve STATE: text, at most 1048576 bytes; required. The exact approval state, as lowercase hexadecimal; empty is an empty state
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; optional. An optional explanation
task answer TASK --rev REV --cannot REASON [--key KEY]
  TASK (task): a number; required. The person task's number
  --rev REV: a number; required. The person-task revision shown by task show
  --cannot REASON: text, at most 1048576 bytes, or - to read stdin; required. Why the task cannot be done
Answer a numbered question or a revisioned person task
Prints: `done: task N, answer`
--json: the record answer.
Key: --key KEY, optional.
Read task show first. A role-addressed person task must be taken
with task take before answering; task hand-back returns it to the role.
Use the printed revision: a changed contract refuses a stale answer.
Choice codes belong to the contract; TEXT explains the choice.
CHOICE answers only a task with choices; a task taking words is answered with TEXT alone.
TEXT's bound is the most any call takes; a person task may ask for less:
task show prints what it asks, and a refusal past it names the bound.
```

## task release

```
task release TASK --hold REV [--again] [--key KEY]
  TASK (task): a number; required. The task's number
  --hold REV: a number; required. The hold's revision, as the task prints it
  --again: a switch. Repeat an uncertain effect: only once you have checked it did not happen
Lift a task's hold
Prints: `done: task N, release`
--json: the record release.
Key: --key KEY, optional.
A task a party's hold holds is theirs to release, or a role's above
theirs: task show says whether you may. Releasing the stopped task
itself lifts its hold, with every task the hold holds.
```

## task measure

```
task measure TASK --hold REV [--key KEY]
  TASK (task): a number; required. The task's number
  --hold REV: a number; required. The hold's revision, as the task prints it
Ask for one fresh measurement of what a held procedure judged
Prints: `done: task N, release`
--json: the record release.
Key: --key KEY, optional.
Lifts the procedure's own hold and asks it to measure its judgement
once more. It cannot lift a placed hold or settle an uncertain effect.
A measurement asked again under its key prints its first answer.
```

## task stop

```
task stop TASK REASON [--key KEY]
  TASK (task): a number; required. The task's number
  REASON (reason): text, at most 1048576 bytes, or - to read stdin; required. Why
Hold a task and every task below it, stopping their runs
Prints: `done: task N, stop`
--json: the record stop.
Key: --key KEY, optional.
Separate reason words are joined with spaces. Without a reason,
usage exits 2 before sending anything.
The stop is a placed hold of yours over the task's subtree. The
tasks stay held until task release of the stopped task lifts it,
hold lift lifts it, or task cancel ends them.
```

## task cancel

```
task cancel TASK [--grace DURATION] REASON [--key KEY]
  TASK (task): a number; required. The task's number
  --grace DURATION: a duration: seconds, or a number with s, m or h; optional. How long its run may finish first; the engine's default when absent
  REASON (reason): text, at most 1048576 bytes, or - to read stdin; required. Why
Cancel a task and its tree
Prints: `done: task N, cancel`
--json: the record cancel.
Key: --key KEY, optional.
A task that has ended refuses a cancel (exit 2), saying how it
ended. The same call again under its key prints its first answer,
whatever the task's state now.
```

## task tree

```
task tree TASK [--since DIGEST] [--until CONDITION] [--timeout DURATION]
  TASK (task): a number; required. The task's number
  --since DIGEST: a digest, as a read prints it; optional. Wait until it differs from the read that printed DIGEST
  --until CONDITION: a condition; optional. Wait until it holds: ended, or changed
  --timeout DURATION: a duration: seconds, or a number with s, m or h, at most 3600 seconds; optional. How long a wait lasts; 300 seconds when absent, at most 3600
Read a task's live tree: the task and each delegate its window holds, a line each
Prints: `tree:`, the task, then a line per delegate; `cut:` and the call that reads the rest when it folds some; and `digest: tree`
--json: the record tree.
Key: none.
With `--until ended`, it returns when a delivery shows the tree ended or its watch reports completion. Watch completion prints `tree ended (watch)` and labels the retained rows `last observed snapshot`; their phases and digest describe that snapshot. JSON keeps the tree unchanged and adds `completion: {source: "watch", ended: true}` and `snapshot: "last_observed"` outside it. A watch that ends with no delivery is refused: `gone`, status 2.
A large tree folds what does not fit: read the rest with task list
--parent TASK, a page at a time.
```

## task amend

```
task amend TASK [--rev REV] [--priority PRIORITY | --untracked] [--deadline TIME | --no-deadline] [--instructions FILE] [--spec FILE] [--dependency TASK]... [--no-dependencies] [--model MODEL [--effort EFFORT]] [--budget AMOUNT] [--tasks N] [--to-party PARTY | --to-role ROLE] [--title WORDS] [--cadence TIME/PERIOD] REASON [--key KEY]
  TASK (task): a number; required. The task's number
  --rev REV: a number; optional. The spec revision the task prints; not needed for a priority, a title or an address alone
  --priority PRIORITY: a number; optional. Track it at this priority
  --untracked: a switch. Stop tracking it
  --deadline TIME: text, at most 1048576 bytes; optional. Its new deadline, as 2026-10-24T17:00Z
  --no-deadline: a switch. Remove its deadline
  --instructions FILE: a file, at most 1048576 bytes; optional. A file of its whole instructions, or -; an empty file removes them
  --spec FILE: a file, at most 1048576 bytes; optional. A file of its spec's words, or -
  --dependency TASK: a number; repeated, at most 32. A task it waits on; repeated, the whole list
  --no-dependencies: a switch. Remove every dependency
  --model MODEL: text, at most 1048576 bytes, or - to read stdin; optional. A model the task may use, as models lists it
  --effort EFFORT: text, at most 1048576 bytes, or - to read stdin; optional. An effort that model offers
  REASON (reason): text, at most 1048576 bytes, or - to read stdin; required. Why
  --tasks N: a number; optional. The tasks its subtree may make over its life; the rest of its authority kept
  --to-party PARTY: a number; optional. Address the person task to this party
  --to-role ROLE: a number from 0 to 4294967295; optional. Address the person task to this role of its project
  --budget AMOUNT: an amount with at most two decimals, as 130 or 1.25; optional. Its budget, as task show prints it; the rest of its authority kept
  --speed SPEED: text, at most 1048576 bytes, or - to read stdin; optional. The main model's speed; needs --model
  --sub-agent-speed MODEL:SPEED: text, at most 1048576 bytes, or - to read stdin; repeated, at most 64. A sub-agent's speed; repeatable, each model once
  --title WORDS: a name, the task's title from then on; optional. Its requester's alone
  --cadence TIME/PERIOD: a UTC minute and a whole period with m, h or d from 1h to 366d, as 2026-12-07T06:00Z/7d, at most 1048576 bytes; optional. Set a standing task's cadence, counted from the amendment
Amend a task: each control you name is replaced, the rest kept
Prints: `done: task N, amend`, or `proposed: PROPOSAL, to RECIPIENT` when another party must agree
--json: the record amend.
Key: --key KEY, optional.
A task whose spec moved since your read fails with `read again:
task show TASK`. Each file is read before anything is sent, one
final newline trimmed, at most 32768 bytes of UTF-8. An amendment
that names no change fails (exit 1); one that names a value the task
already has is sent, and the engine answers it.
An address re-addresses at this read's person revision; a non-person
task fails (exit 1).
--speed needs --model. --sub-agent-speed changes a kept sub-agent's speed;
the other sub-agents keep theirs. A faster speed costs more.
Choose a speed from model list, or standard. A new main with no speed
uses the charter's speed or the model's default, not the old main's speed.
```

## task decide

```
task decide TASK --hold REV release|leave|pass-up [REASON] [--key KEY]
  TASK (task): a number; required. The held task's number
  --hold REV: a number; required. The hold's revision, as the task prints it
  release|leave|pass-up (outcome): one of release, leave or pass-up; required. The decision
  REASON (reason): text, at most 1048576 bytes, or - to read stdin; optional. Why; sent with leave alone
Decide the escalation of a held task
Prints: `done: decide`, or `decided first:`, by whom, how and when, if its decision is retained
--json: the record decide.
Key: --key KEY, optional.
A decision made already, by your party or another, answers
`decided first:` with exit 0 and changes nothing.
```

## task text

```
task text TASK [--field specification|instructions|result] [--from OFFSET]
  TASK (task): a number; required. The task's number
  --field specification|instructions|result: one of specification, instructions or result; optional. Which source to read; specification when absent
  --from OFFSET: a number; optional. Byte offset printed by the previous chunk; zero when absent
Read a chunk of a task's specification, effective instructions or kept report
Prints: A cut page first prints `FIELD page N of M holds B bytes;` and the bytes left with the call that reads on, or `no more`; then the source words, byte offsets and total size; then a continuation call or `no more`
--json: the record task-text.
Key: none.
Each chunk keeps UTF-8 characters whole. Follow the printed call
until no more. Instructions use the task's override, or its charter
at the task's recorded settings revision. Result reads the kept terminal
report; unavailable reports are unknown.
```

## task take

```
task take TASK [--key KEY]
  TASK (task): a number; required. The person task's number
Take a person task addressed to your role
Prints: `done: task N, take`
--json: the record take.
Key: --key KEY, optional.
Read task show for the current holder and offered acts.
```

## task hand-back

```
task hand-back TASK [--key KEY]
  TASK (task): a number; required. The person task's number
Return your person task to its role
Prints: `done: task N, hand-back`
--json: the record hand-back.
Key: --key KEY, optional.
Only the current holder may hand it back.
```

## task notes

```
task notes TASK --project PROJECT [--after CURSOR]
  TASK (task): a number; required. The task's number
  --project PROJECT: a project's name or number; required. The task's project
  --after CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read on
Read a task's notes, each body whole
Prints: Each note's number, revision, description and whole body; `body cut; report it` when supplied cut, `read on with: task notes TASK --project PROJECT --after CURSOR` for a further page, or `no notes`
--json: the record notes.
Key: none.
Reads the task's own note scope, as a chat's document pane does.
Bodies print whole, including those longer than a turn's part.
An unknown task or an empty scope answers `no notes`.
```

## task runs

```
task runs TASK [--after CURSOR]
  TASK (task): a number; required. The task's number
  --after CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read on
Read a task's attempts and what their runs were told from
Prints: Each attempt, oldest first: when claimed, started and ended and how, its build, settings revision, project charter set and source or none, and guides or `guides: unreported`; then `read on with: task runs TASK --after CURSOR` or `no more`
--json: the record runs.
Key: none.
Each guide names its repository, commit, path, bytes, whether whole and its SHA-256.
Pages follow task history; a page can have no attempts and still have a cursor.
```

## task accept

```
task accept TASK OFFER --key KEY (--budget AMOUNT | --as-allowed)
  TASK (task): a number from 1 to 18446744073709551615; required. The copy holder
  OFFER (offer): a number from 1 to 4294967295; required. The offer's number
  --budget AMOUNT: an amount with at most two decimals, as 130 or 1.25; optional. A separate budget for the change; or --as-allowed
  --as-allowed: a switch. Take what your role allows instead of a named budget
Accept an offer of your chat
Prints: `landing: task C`, the change opened or updated from the offer; a refusal names why it was not accepted
--json: the record offer_landing.
Key: --key KEY, required.
Give either --budget or --as-allowed. A replay under the same key answers the first.
```

## task output

```
task output TASK [--process A.P] [--after CURSOR] [--from OFFSET]
  TASK (task): a number; required. The task's number
  --process A.P: an attempt and a process, A.P; optional. Start with this attempt and process
  --after CURSOR: a cursor, as a read prints it; optional. The output cursor a page printed, to read on
  --from OFFSET: a number; optional. The byte offset printed by the previous page
Read a task's processes and a page of their kept output
Prints: Process labels, endings and durations, then kept stdout and stderr in order; a call to read on, or `no more`
--json: the record task-output.
Key: none.
Follow the printed call until no more. Kept output is dropped with the task's turns.
```

## task file

```
task file TASK NUMBER [--out PATH]
  TASK (task): a number from 1 to 18446744073709551615; required. The chat's task number
  NUMBER (number): a number from 1 to 18446744073709551615; required. The handed file's number from task show
  --out PATH: text, at most 1048576 bytes; optional. Write to this path instead of stdout; it must not exist
Download a file handed by a chat
Prints: The file's bytes, or `wrote PATH: NAME, SIZE bytes` with --out
--json: the record handed-file.
Key: none.
Checks the whole file's SHA-256 before writing any bytes. Without --out,
stdout is the file itself, even with --json.
```
