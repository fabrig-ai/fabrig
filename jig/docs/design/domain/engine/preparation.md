# A run's preparation

How the engine takes a task that comes due to its run's assignment, through
its own ports alone (`temper/docs/design/draft/jig-domain-api.md`, 4.4, 6.6
and 10): its activation, its parts planned and gathered with its connectors,
its claim checked again and committed, and its assignment held for the root
to put together. What the core does inside each step is `executors.md`,
sections 1 and 5; a brief's plan, placing and gathering are `briefs.md`, 1.4.
This document holds what crosses the engine's edge, and why.

## 1. The engine's pipeline

- **Run preparation is the engine's.** A task due is activated by the
  engine's own timer (section 2); its transcript window is loaded through the
  store's port (`vocabulary.md`, 2.4); its brief is planned, placed, gathered
  and cut with the connectors that serve it (`briefs.md`, 1.4); then its run
  is claimed and handed to the fleet (`executors.md`, 1, steps 3 and 4).
- **The root takes no step of it:** it answers no readiness for an
  activation. It fires the engine's timers under its own admission, as it
  fires any (`vocabulary.md`, 2.1), and routes the asks and answers of the
  connectors' port by number (`vocabulary.md`, 2.5).
- **Why inside:** the three roots answered a run's preparation three ways,
  each step a round trip the engine had to trust and fence. What a root
  added was facts the engine keeps itself, its start opened and not
  stopping, and, in temper's root alone, its byte budget, which is the
  root's admission of new work (section 2).

## 2. Activation, by the engine's timer

- **A task due waits in the engine's due set** (`executors.md`, 1): the
  decision that makes it due starts nothing of its run, and keeps it due, as
  the engine keeps one it has no room for.
- **`Timer::Activate`** is one of the engine's timers. It is due, at the
  engine's clock, while its due set holds a task it could start preparing
  now, as the core's `due_ready` judges today (its admission, a free load for
  an agent with a window to load, a worker with room for a job), and never
  else, so that a root firing it always takes a task off the due set. `fire`
  with it takes the next due task in the order the core's `take_due` keeps
  (a goal's task before a task of no goal, a lower goal priority, an earlier
  due time, a lower task number) and activates it in that decision, as
  `Event::Activate` with `ready` did.
- **New work.** `Timer::Activate` starts new work (`Timer::new_work`): under
  `Admit::Finishing` it is not due, and it waits while the engine stops. A
  root admits it as it admits any new work, passing `Admit::Finishing` to
  `due` and `next_deadline` wherever it holds new work back: at its
  watermark, and in temper's root while its byte budget is full
  (`temper/docs/design/domain/root.md`, 4.1). It comes first among the
  engine's timers, as a root took a due task before its timers today.
- **What goes:** `Now::Activate`, `Event::Activate` and its `ready`; the
  roots' calls of `Core::take_due` and `Core::due_ready`. Whether an
  activation is due is `due`'s and `next_deadline`'s answer, and `idle` holds
  while one is.
- **Why a timer:** an engine acts without an input only at a timer
  (`temper/docs/design/draft/jig-domain-api.md`, 4.1), so a task left due for
  want of room starts once room frees, with no root polling for it; and a
  root's admission is read where it fires a timer, which a step can't read.
- **Why never in the decision that makes it due:** in that step the engine
  can't know whether its root holds new work back, and starting there would
  pass a full byte budget. Today's echo of `Now::Activate` ran an activation
  in that decision; it now runs one decision later, at the timer.

## 3. Later

- **What a run may modify,** as a value of the preparation context
  (`temper/docs/design/draft/jig-domain-api.md`, 6.6): temper's forge asks
  the engine whether a run may push to a branch
  (`Core::connector_run_write_admit`), a judgement over the task's grants
  and the implication table of its connectors' kinds, which no value of the
  context carries; it stays a call of temper's root until the operations'
  reads (`temper/docs/design/draft/jig-domain-api.md`, 7.2).
