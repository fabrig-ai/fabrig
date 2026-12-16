# Tasks

Kind: concept

A task is one numbered piece of work in a project, done by an agent, a procedure or a person, within an authority, toward a result of a declared kind; tasks make trees of delegates.

## What it is

- **A task:** `task show` prints its spec (words and inputs), executor
  (agent under a charter, procedure, person or role), authority (what it
  may do, delegate and spend, and by when), and contract (report, change,
  verdict or approval).
- **Documents:** `task show` gives the ref, settled head and last save,
  or `documents: none`. Each standing chat offer names its documents
  commit. Read files and changes with `documents show TASK`, `documents
  versions TASK` and `documents change TASK FROM [TO]`.
- **Chat files:** a chat in its own copy lists files it handed and you
  sent. `task file TASK NUMBER` writes a handed file's bytes to stdout;
  `--out PATH` writes a new file without replacing one. Send files with
  `task message TASK [WORDS] --file PATH --key KEY`. Repeated `--file`s
  send in order before words.
- **A person task** prints `taken by:` naming its holder, or `none`.
  Once an answer has ended the task, `answered by:` takes its place.
  A closing person task with no holder prints neither line.
- **Delegates:** an agent's run makes a tree of child tasks. Results
  reach the parent, whose run hears them under its waking rules.
  The forge runs a change task for a landed change (temper help box)
  or why none applies, starting with half the parent's remaining spend.
  Questions go `up` to its requester (for a goal, its agent, then you)
  or nowhere (`none`). With `up`, it relays producer, repair and
  resolution questions, holds answers until dependencies land, and holds
  past its question bound. Get an escalation's answer number with
  `read_task` on the change, then `message` with `form=answer`. Words and
  amendment reasons leave questions open; a party's words are taken unanswered.
  A change short of tasks, depth or spend holds, saying what it lacks,
  and holds again if released unchanged. Grant tasks with
  `task amend TASK --rev REV --tasks N REASON` or raise its budget with
  `task amend TASK --rev REV --budget AMOUNT REASON`, then
  `task release TASK --hold REV`; or cancel. `N` replaces the lifetime
  allowance; tasks already made still count. Widen within the giver's
  authority and funding. A change runs nothing itself and refuses
  `task release --again`; release its hold for a fresh decision.
- **Parts:** tree (live delegates), activity (events, newest last), turns
  (model words, calls and results per step), run (current attempt).
- **Settings revision:** `task show` prints `settings: revision R`, plus
  the run's own and newest revisions where they differ.
- **Model choice:** first main (model, effort, speed) and sub-agents;
  `later` main and sub-agents for runs after first activation. Resolve
  each member at each run: on later runs take the choice's `later`
  member if named, otherwise its first. Get any member still missing
  from the charter's phase. A named main never switches models: it waits
  for an account of its provider. A way's recipe gives the task the members
  it names, dropping what the deployment can't run and leaving it to the
  charter.

  | Choice names only | First run | Later runs |
  |---|---|---|
  | Nothing | Charter | Charter |
  | Main | Named main, charter sub-agents | Same main, charter sub-agents |
  | Sub-agents | Charter main, named sub-agents | Charter main, same sub-agents |
  | `later` main | Charter | Named main, charter sub-agents |
  | Both mains | First main, charter sub-agents | Later main, charter sub-agents |

  Where the table says charter, take its phase for that run, or its first
  if it has no `later`.

  `task show` prints the next run's `main model: MODEL/EFFORT`, then each
  `sub-agent model: MODEL/EFFORT` in order. It omits `/EFFORT` without an
  effort and appends `at SPEED` for a named speed. It marks each inherited
  member's lines `(charter N's)`; `--json` gives `llm.charter_gave`.

## How it changes

- **Live phases,** as `task show` prints them, then as a wait names them:
  Waiting (`waiting`), Waiting for news (`idle`), Due to run (`due`),
  Preparing a host (`preparing`), Claimed by a host (`claimed`),
  Running (`running`), Retrying (`backing-off`), Executor active
  (`active`), Closing (`closing`), Held (`held`).
- **Ended:** Completed, Failed, Cancelled, or Ended (`ended` to a wait).
  `task show` prints the result; verdicts name `verdict CODE` with their
  reason, also in requester wakes and `task activity`.
- **Invalid result:** `task activity` shows `run 3 ended: its result
  broke its contract (verdict)`. The cause is `form` (wrong result form),
  `verdict` (unoffered code), `words` (too many bytes), `change` (wrong kind or
  connector) or `followups` (too many follow-up tasks). `run 3 ended: its
  result couldn't be read` means the adapter could not decode or translate
  it and recorded no contract kind. `--json` gives the failed end's cause
  in optional `invalid_reason`; retry classification and counters don't change.
- A start past a host's limits is refused and frees its reservation.
- **What it waits on** prints after `waiting on:`: `Kept by its
  dependencies`, `Waiting for delegates`, `Waiting for news`,
  `Waiting for an answer to its question N`, `Nothing
  awaited`, or a party and what it must answer: `you: question 3 of task 44 · 1 waiting`.
  Instead of `Nothing awaited`, it names its first wait, if any, as in
  `waits:` (for example `dependency task 1`).
  When there is a first wait, the line adds `since` and when it began,
  then the nearest bound and what happens at it, if there is one.
  If that bound is another wait's, its kind comes first.
  For a held task that awaits nothing else, `waiting on:` prints `held`.
  When no account serves its next run, `next run:` stands alone above the lines
  that say what to do, and `waiting on:` prints `an account`.
  The header replaces `Due to run` with `Waiting for an account`, JSON
  `waits_on` is `account`, and a wait still calls it `due`. `move` gives
  no account; it is offered only on tasks another party requests.
- **Its own waits:** `waits:` counts them, then lists each wait's kind,
  what it waits for, when it began, its bound or why it has none, and who
  would hear it. It omits other tasks' waits and is absent without its
  own. A cut list ends with `… K more`.
- **Held:** the task will not run until decided. A hold has its own
  revision and reason (out of tries, stopped, passed deadline, too little
  budget, uncertain effect, among others). The party who placed it can
  release it (temper help hold). Release runs it again; otherwise leave
  it held or pass it to the next holder of authority. `task show` prints
  `held:` with the reason, then `way out:` with what to mend and `task
  release TASK --hold REV`. An effect's hold names the effect, operation,
  resource and outcome. A procedure's hold names the refused step and why
  in its connector's words. Only an uncertain effect asks whether to
  repeat it: release with `--again` after checking whether it happened.
- **Awaiting a person:** if instructions covered a decision and the agent
  parks, it stays waiting. It wakes the agent only if it changes; other wakes
  offer it again. With no instructions for it or after refusing it, the
  run wakes again. The held task and decision stay; stall time keeps running.
- **Stopped:** your hold covers the task and all descendants, even those
  made later, and ends their runs. Release it to run them all again
  (temper help hold).
- **Cancelled:** ends the task and tree at once or after a grace the
  canceller gives its run to finish. An ended task refuses and says how
  it ended; repeating a cancel with its key gets its first answer. A
  change's early producer may end `Cancelled · its early start conflicts
  with SHA` when a dependency's head did not merge. The change goes on
  with a new producer (temper help change).
- **Amended:** replaces named controls (priority and tracking, deadline,
  instructions, spec, dependencies, model) and keeps the rest. Except for
  a tracked task's priority alone, give the spec revision you saw. Even
  words cut short on read are replaced whole at that revision. With
  `--model MODEL`, `--speed SPEED` sets the new main's reply speed. Use
  `--sub-agent-speed MODEL:SPEED` once per kept model whose speed changes;
  the rest keep theirs. A faster speed costs more. Pick a speed from
  `model list` or `standard`. A new main without a named speed takes the
  charter's speed or the model's default, not the old main's speed.

## What temper guarantees

- **One result.** A task ends once, with one result of its contract's
  kind, or failed or cancelled.
- **Words between turns:** a message reaches the agent at a turn's
  boundary and steers its next turn.
- **Decisions on what was seen:** a release names the hold's
  revision and an amendment the spec's; a moved one is refused, and a
  read shows the new one.
- **A task's runs keep their settings revision** until it is moved to
  the newest (temper help settings).
- **Spend counts up the tree:** a delegate's budget is reserved from
  its parent's (temper help budget).

## Acting on it

- **Reading:** `task list` lists a project's tasks; `task show` reads one.
  `task tree`, `task activity`, `task turn` and `task run` read parts.
  `task show`, `task tree` and `task run` wait with `--until` or `--since`.
- **Acting:** `acts:` in `task show` includes `task message`, `task answer`,
  `task amend`, `task stop`, `task cancel`, `task release`, `hold lift`,
  `task decide` and `proposal decide`. `task amend`'s line is its call
  alone; `--json` carries the bounds it is offered within.
- **Measuring a held change:** read its hold revision with `task show`.
  `task measure TASK --hold REV` checks a judgement afresh, such as a red
  that stands or a refused close. Use `task release` to skip measurement.
  `task measure` takes no `--again`.
- **Host tools for delegates:** `delegate`, `change`, `goal`, `decided`,
  `amend`, `message`, `cancel`, `release`, `measure`, `subscribe`,
  `introduce`, `decide_escalation` and `propose`.
  `read_task` reads specs and retained results down a proven same-project
  requester chain, and of tasks its requester waits on. `field=result`
  reads reports and Left lists, including changes and reviews. At offset
  0 for a live task it gives the spec, saying the result comes at the end.
  Verdicts print `Verdict: CODE`; offsets count reason bytes. Continue at
  `from=next`; restart revised specs. Durable question numbers and answerers
  survive delivery. Answer with `message`, the printed target, `form=answer`
  and that `question` number. Only runs with authority for the message family
  get `message`: a change's coder, repairer and resolver when it relays
  their questions, not its reviewer.

An “invalid results” hold may mean an assignment was refused before any
model turn. Read serve's stderr or `DATA/box/logs/serve.log` for the
precise refusal reason or failed-run detail.

## Limits

Restart settings: `temper help configuration`.

- temper does not let ctl take a task, hand it back, move it to
  another party, reorder it or mark it seen: those acts print `(no tool)`.
- temper does not interrupt a turn in progress for a message, an
  amendment or a priority.
- A task's deadline is checked when a run starts, not while it runs
  (temper help budget).
- `task activity` and `task list` read 32 lines a page; a turn's part prints
  65536 bytes at a time.

An overview may cut `asked:`, `instructions:` and the report. Follow
`read specification:`, `read instructions:` or `read result:`; JSON and
`task activity` give them in `text_reads`. For the full report, use
`task text TASK --field result` and continue until `no more`, even after
it ends. Cut pages of `task text` and `task turn --part` give their page
number, total pages and next call in their first and last lines.
`task text --json` gives `task`, `field`, `from`, `total`, `text` and `next`
(null at end). Printed offsets keep UTF-8 characters whole. Restart at
zero after an amendment or settings revision change.
