# Collect shell jobs before waiting

Provisional, 2026-12-04. Keep an agent from waiting for a message when the
result it needs is still in its own session. Make the right action clear
where the agent gets a job number, without adding a standing reminder to
every conversation.

## 1. Two kinds of result

A yielded `shell` command returns a local job number. Even if the command
exits on its own, its output and end stay with the session until a `job`
call collects them. It sends no message and cannot wake the run. `wait`
receives messages from people or other tasks. On a park the session closes,
ending running jobs and discarding unread output. None of those job numbers
can be polled on resume (`smith/docs/design/domain/tools.md`, 5;
`smith/docs/design/domain/run-messages.md`, 1).

An implementer started tests in the background, then called `wait` without
polling. The run parked and lost the local job; another activation could
make the same mistake. “Outstanding result” in `wait`'s description makes
a test look like a reason to do exactly that. A prompt alone can make the
mistake rarer, but cannot keep a bad call from stranding the run.

## 2. Guard the transition to waiting

- **Ordinary waiting needs an empty local job table.** When main would
  otherwise wait for a message or park immediately, check what its session
  still owes: every job named by a `running` answer whose terminal has not
  been returned by `job`. An exited, timed-out, or cancelled job with an
  unread end still counts. A terminal `job` result, whether collected by
  polling or stopping, clears its job. A `running` poll clears nothing.
- **Refuse the transition, not the command.** An explicit `wait` returns a
  normal recoverable tool error with a job number and what to do: “Cannot
  wait: collect job 3 with `job` first. Use `stop: true` to stop it.” If
  more are held, say how many. No idle notification, withheld result, job
  cancellation, or new wake. A conversational text reply that would go
  idle is told once as usual; continue the conversation with an equivalent
  short instruction instead of listening. Do not invent a tool call or
  ask the model to repeat its reply.
- **Check at the transition, not at decode or in a worker.** The session
  already tracks job numbers until terminal feedback; pass a bounded view
  of that state to the run, which owns the inbox and the wait decision.
  A poll earlier in the response may have collected the last end; a
  yielding shell earlier in it may have just created a job. Use that settled
  state. The refusal is not an `invalid` call and does not change batch
  ordering or suppression (`smith/docs/design/domain/session.md`, 5).
- **Keep the exits.** A queued message still comes through normally: there
  is no idle transition to refuse. Cancel, drain, hard limits, and the final
  reply or granted `wait` in wind-down keep today's rules. The reserve may
  not offer `job`; making it a prerequisite there would create another
  lockout (`smith/docs/design/domain/budget.md`, 1). `save`, `deliver`, and
  `finish` keep their check and cleanup rules. The guard covers smith's own
  job numbers, not external task waits or a program backend's own commands.
  No new timers, job store, durable fields, or wake kinds.

## 3. Say it where it helps

- Replace the `wait` description with “Wait for a message, not a shell
  job.” Keep the `job` description's existing rule: if you need to wait for
  the exit, send only `job` calls; beside other tools a poll can return
  `running` as soon as the other work is done
  (`smith/docs/design/protocol/llm.md`, 3).
- Replace the `shell` running receipt's generic “read the rest” with “job
  N running; use `job` for output and exit.” Put recovery details in the
  refusal, not in every prompt. Keep caps, cut markers, and command output.
- In stock implementer's existing test rule, add one sentence: “Run checks
  in the foreground unless you have other work; if `shell` yields, collect
  its exit with `job`, not `wait`.” No project overlay or extra prompt
  section. Keep the existing brief and tool feedback byte allowances.

## 4. Checks and the rule to reuse

- **Run policy:** with local jobs held and no message, ordinary `wait`
  returns error feedback without a host wait; text reply does not go idle.
  With a queued message, it still gets through. Check zero and nonzero
  waiting intervals, and the last permitted wait or reply in wind-down.
- **Composed smith story:** start a yielding check, attempt `wait`, see the
  actionable refusal, collect the job's exit and output, then wait or park
  normally. Exercise a command still running and one ended unread, and
  exercise job state changed by a call earlier in the same response. Check
  one terminal per job. Keep the existing park/resume stale-number story
  and cut replay by reaching the park through a permitted exit, rather than
  removing the checks (`smith/docs/design/parks.md`, 2 to 5).
- **Words and room:** test the rendered receipt, tool help and refusal in
  the existing narrow suites. Check the stock brief still fits with a full
  spec. Use focused worlds and keep the existing fuzzy park coverage; no
  process trial or larger samples are needed for this change.

For other cases, start with the transition that gives up the agent's
ability to make progress. If its owner can prove that a prerequisite is
still local and give the agent a way to discharge it, check that fact there
and name the next legal action. Test the bad sequence and the recovery,
not the model's willingness to read a warning. A task waiting on an
external wake is a different proof, owned by that task's wake policy
(`bounded-waits.md`, 5); do not build a general deadlock detector from
shell jobs.

## Open questions

- Take the guard, tool wording, and stock charter together, or change the
  wording first and leave the guard for later? Recommend one goal with
  separately checkable changes: the wording can be reviewed on its own,
  but the goal is not done until the state transition is safe.
