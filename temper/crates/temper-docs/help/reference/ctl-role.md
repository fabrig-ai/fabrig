# temper ctl role

Kind: reference

Standing roles: start, list, read their status or report, and talk.

## role start

```
role start --project PROJECT --budget AMOUNT TEXT [--charter CHARTER] [--way NAME]... [--may-set VALUE]... [--may-tighten VALUE]... [--hears TOPIC]... [--cadence TIME/PERIOD] --key KEY
  --project PROJECT: a project's name or number; required. The project
  --budget AMOUNT: an amount with at most two decimals, as 130 or 1.25; required. The budget each period, as task show prints budgets
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; required. What the role owns and how
  --charter CHARTER: a name or number from 1 to 4294967295; optional. The role's charter by name or number; 13 when absent
  --way NAME: text, at most 1048576 bytes; repeated, at most 16. A way the role may start; one name per flag
  --may-set VALUE: text, at most 1048576 bytes; repeated, at most 8. A value the role may set; requires --way
  --may-tighten VALUE: text, at most 1048576 bytes; repeated, at most 8. A value the role may only tighten; requires --way
  --hears TOPIC: text, at most 1048576 bytes; repeated, at most 4. One forge topic the role hears; at most four
  --cadence TIME/PERIOD: text, at most 1048576 bytes; optional. First turn and period, as 2026-12-07T06:00Z/7d; whole m, h or d from 1h to 366d. Defaults to template 7's cadence
Start a standing role from template 7
Prints: `done: task N, role`, or `proposed: PROPOSAL, to RECIPIENT` when another party must agree
--json: the record role_create.
Key: --key KEY, required.
Template 7 supplies the standing flags, label, contract and models.
Within your bounds the role is created; beyond them it is proposed
when your role allows a proposal. It has no deadline.

Give the grant with flags or with Ways:, May set: and May tighten:
lines in TEXT, not both. May set names ci, up_to_date, approvals,
llm, producer, questions, priority or deadline. May tighten names
only ci, up_to_date or approvals. A value can be named only once.

Give topics with --hears or Hears: lines in TEXT, not both.
Quote each TOPIC as one argument: landings REPOSITORY BRANCH [PATH]...,
ci REPOSITORY HEAD, pull REPOSITORY NUMBER, or participation REPOSITORY
NUMBER. REPOSITORY is an adopted owner/name.
```

## role list

```
role list --project PROJECT [--after CURSOR]
  --project PROJECT: a project's name or number; required. The project
  --after CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read on
List a project's live standing roles and their status lines
Prints: A line per role: its number, charter, state, budget left and the first line of its status, or `no status yet`; then a continuation or `no more`
--json: the record roles.
Key: none.
Reads live tasks labelled 3 and the note described `now` in each
role's own scope. The lowest-numbered matching note is its status.
```

## role show

```
role show TASK [--report]
  TASK (task): a number; required. The role's task number
  --report: a switch. Read its weekly report instead of its status
Read a standing role's task document and its status or weekly report whole
Prints: The task document, its open talk, then its whole status or report with note number, revision and time, or `no status yet` / `no report yet`
--json: the record role.
Key: none.
The status or report is the lowest-numbered note described `now` or
`report` in the role's own task scope. A supplied cut body is marked.
```

## role talk

```
role talk TASK TEXT [--timeout DURATION] --key KEY
  TASK (task): a number; required. The role's task number
  TEXT (text): text, at most 1048576 bytes, or - to read stdin; required. Words for the role
  --timeout DURATION: a duration: seconds, or a number with s, m or h, at most 3600 seconds; optional. How long to wait; 300 seconds when absent, at most 3600
role talk TASK --leave --key KEY
  TASK (task): a number; required. The role's task number
  --leave: a switch. End your talk and its session
Talk with a standing role, or leave your talk
Prints: The role's reply, or `left: task N`; refusals exit 2; a timeout, hold or end before its reply exits 3 with what came
--json: the record role_reply.
Key: --key KEY, required.
Your first words open a talk; later words continue it. Waits as
task show TASK --until replied, then reads the role's turns after
these words. Refusals: not a standing role; talking with PARTY;
no talk to leave. TEXT and --leave cannot be used together.
```
