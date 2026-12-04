# temper ctl work

Kind: reference

Work: start a piece of work in one of the project's ways.

## work start

```
work start --project PROJECT TEXT [--repository OWNER/NAME] [--way NAME] [--into TASK] [--from BRANCH[@COMMIT]] [--budget AMOUNT] [--as-allowed] [--after TASK]... [--deadline TIME] [--no-deadline] [--priority PRIORITY] [--model MODEL] [--effort EFFORT] [--speed SPEED] [--ci yes|no] [--up-to-date yes|no] [--approval ROLE:PEOPLE|none]... [--key KEY]
  --project PROJECT: a project's name or number; required. The project
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; required. The work's words; the first line is its title, warned past 60 characters
  --repository OWNER/NAME: text, at most 1048576 bytes; optional. For ways that hold a branch or make a change; required with several writable repositories
  --way NAME: text, at most 1048576 bytes; optional. An offered way, at most 32 bytes; no --into
  --into TASK: a number; optional. Add to this work using its gathering's recipe; no --way
  --from BRANCH[@COMMIT]: text, at most 1048576 bytes; optional. A pushed branch, 1 to 1024 bytes; take its head or give a 40- or 64-digit hexadecimal commit
  --budget AMOUNT: an amount with at most two decimals, as 130 or 1.25; optional. The work's spend, as task show prints it; or --as-allowed
  --as-allowed: a switch. Take all you may give from your pool, or all the gathering has left with --into
  --after TASK: a number; repeated, at most 32. Wait on this task; repeatable, each task once, in order
  --deadline TIME: text, at most 1048576 bytes; optional. UTC to the minute, as 2026-10-24T17:00Z
  --no-deadline: a switch. Give the work no deadline; the alternative to --deadline
  --priority PRIORITY: a number from 0 to 4294967295; optional. Override the work's priority
  --model MODEL: text, at most 1048576 bytes, or - to read stdin; optional. Configured model name
  --effort EFFORT: text, at most 1048576 bytes, or - to read stdin; optional. Effort offered by that model
  --speed SPEED: text, at most 1048576 bytes, or - to read stdin; optional. The main model's speed; needs --model
  --ci yes|no: one of yes or no; optional. Require passing CI for the work's landings
  --up-to-date yes|no: one of yes or no; optional. Require the landing to be up to date
  --approval ROLE:PEOPLE|none: text, at most 1048576 bytes; repeated, at most 4. An approval by owner or a numbered role; repeat for different roles, or give none alone
Start a piece of work in one of the project's ways
Prints: `done: task N`, the way and any ignored values
--json: the record work_start.
Key: --key KEY, optional.
Give --budget AMOUNT or --as-allowed. With neither --way nor --into, the project chooses its default: the first offered way taking diff with --from, the default way otherwise.
Use way list to see the project's ways and the inputs each takes.
--effort and --speed need --model.
```
