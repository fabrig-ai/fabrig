# temper ctl role

Kind: reference

Standing roles: list, read their status or report, and talk.

## role start

```
role start
Retired; refuses any arguments with exit 2 before contacting the project
Prints: role start: a project's roles are its .temper/roles/: add a file there
Key: none.
Land the role file to start it. Use its `hears` key for forge topics
and its `cadence` key for the first turn and period (TIME/PERIOD).
```

## role list

```
role list --project PROJECT [--after CURSOR]
  --project PROJECT: a project's name or number; required. The project
  --after CURSOR: a cursor, as a read prints it; optional. The cursor a page printed, to read on
List a project's live standing roles and their status lines
Prints: A line per role: its number, name (or `-` for a role not from a file), charter, state, budget left and the first line of its status, or `no status yet`; then a continuation or `no more`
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
Prints: The task document, then `from .temper/roles/NAME.toml at COMMIT` (whole commit) or `not from a file`, its open talk, then its whole status or report with note number, revision and time, or `no status yet` / `no report yet`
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
