# temper ctl milestone

Kind: reference

Milestones: make one, say whole, list and show its goals.

## milestone new

```
milestone new --project PROJECT NAME [--words TEXT] [--priority PRIORITY] [--budget AMOUNT] [--as-allowed] [--deadline TIME] [--way NAME] [--no-deadline] [--model MODEL] [--effort EFFORT] [--speed SPEED] [--ci yes|no] [--up-to-date yes|no] [--approval ROLE:PEOPLE|none]... --key KEY
  --project PROJECT: a project's name or number; required. The project
  NAME (name): text, at most 1048576 bytes; required. Its name, 1 to 60 characters on one line, no control character
  --words TEXT: text, at most 1048576 bytes, or - to read stdin; optional. Its words; - reads stdin
  --priority PRIORITY: a number from 0 to 4294967295; optional. Override the template's tracked priority
  --budget AMOUNT: an amount with at most two decimals, as 130 or 1.25; optional. The spend, as task show prints budgets; required for a given budget unless --as-allowed
  --as-allowed: a switch. Take all you may give from your pool instead of a named budget: none is left for your next start while this milestone is live
  --deadline TIME: text, at most 1048576 bytes; optional. UTC to the minute, as 2026-10-24T17:00Z
  --way NAME: text, at most 1048576 bytes; optional. An offered way, at most 32 bytes; without a way or template, use the project's default
  --no-deadline: a switch. Give the work no deadline; the alternative to --deadline
  --model MODEL: text, at most 1048576 bytes, or - to read stdin; optional. Configured model name
  --effort EFFORT: text, at most 1048576 bytes, or - to read stdin; optional. Effort offered by that model
  --speed SPEED: text, at most 1048576 bytes, or - to read stdin; optional. The main model's speed; needs --model
  --ci yes|no: one of yes or no; optional. Require passing CI for the work's landings
  --up-to-date yes|no: one of yes or no; optional. Require the landing to be up to date
  --approval ROLE:PEOPLE|none: text, at most 1048576 bytes; repeated, at most 4. An approval by owner or a numbered role; repeat for different roles, or give none alone
Make a milestone in a way or from project template 8
Prints: `done: task N, milestone`, or `proposed: PROPOSAL, to RECIPIENT`
--json: the record milestone_create.
Key: --key KEY, required.
NAME is the spec's first line; --words follows a blank line.
The executor is jig's gathering; no --charter. Budget and deadline
controls replace template defaults; absent controls keep them.
Within bounds, created; past them but proposable, proposed (exit 0);
not offered or past ceilings, nothing sent (exit 1).
Fill it with goal start --milestone TASK, then milestone whole TASK.
```

## milestone whole

```
milestone whole TASK --key KEY
  TASK (task): a number; required. The milestone's task number
Say every goal is in the milestone
Prints: `done: task N, whole`
--json: the record milestone_whole.
Key: --key KEY, required.
Whole cannot be undone. A second call keeps the first conclusion.
A task that is not a gathering, or has ended, is refused (exit 2).
Pause, resume and close are task's, as for any task.
```

## milestone list

```
milestone list --project PROJECT [--ended] [--after CURSOR]
  --project PROJECT: a project's name or number; required. The project
  --ended: a switch. Read the ended group instead of the live
  --after CURSOR: a cursor, as a read prints it; optional. Read on from the printed cursor
Read one group of the project's milestones
Prints: Each milestone's number, name, D / N done and state; then read on with: or no more
--json: the record milestone_list.
Key: none.
Reads tracked tasks by template 8's label. State is live, or
complete, ended when some goal failed, or closed when cancelled.
Cancelled goals are left out of both counts.
```

## milestone show

```
milestone show TASK
  TASK (task): a number; required. The milestone's task number
Read a milestone's facts, totals and goals
Prints: Its name, whole time, words, maker, counts, spend and last landing or end; then its goals in task order
--json: the record milestone_show.
Key: none.
Goals merge live and ended delegates, each with its number, title
and state: live, done, failed or closed. A list past one page prints
read on with: task list. Where forge totals are gone, totals: none.
```
