# Tasks

Home's Tasks tile opens the live agents and jobs of the project, not its pieces of work. Tasks is a project page in the frame, with no rail entry. The terminal reads the same page.

## 1. The census

`Tasks { project, task }` opens at `/projects/P/tasks`, with `?task=N` only when task N is open in the sheet (section 3). The kind filter is local to the page. A different project starts its own list and clears the open task.

- **What counts.** Every live agent and job of the project once. Procedures, person tasks and ended tasks do not count. The bucket rule is Jig's (`jig/docs/design/domain/engine/views.md`, 7), shared by the tile's summary and the classifier of task lines. A core hold counts as stuck even with a placed hold alongside it. The summary supplies the whole-project counts, even when the list is catching up. Keep the two-second pace of the summary and do not read a live count from a cut window.
- **What it reads.** Watch the project's `summary` and `tasks{query}` in task number order. A whole live window suffices. For a cut window, use the complete live task reader (1.1), also scheduling a traversal on a changed summary. An unavailable answer is not an empty project. A move of the open task or kind filter keeps the list, its handles and the viewport; leaving the project page releases its handles.

### 1.1 Complete live task reads

- A whole live window suffices. When it is cut, start at the head of `Read::Tasks` and walk the working, waiting, held and closing phase queries with the watch's other keys, order and parts. The watch does not supply a cursor. Follow each phase's opaque live cursor to its end before the next phase; these reads skip the ended index (`jig/docs/design/client/domain/contract/reads.md`, 1.1).
- Start again when a cut window's rows or live tail move (`jig/docs/design/client/domain/contract/watches.md`, 1.2), not on an equal value, an ended mark alone, or a timer alone. A list starts at most one traversal every two monotonic seconds, folding changes meanwhile into one pending start. Continuations and the next phase start without a pace delay. An invalidated cursor asks for a fresh paced traversal, not a partial replacement.
- Keep the previous complete rows until the whole replacement is ready; a whole delivery itself replaces them and cancels any traversal. The reads are not a snapshot. Deduplicate by task number, taking the later read, and restore the query's order before using the rows. A delivery during a traversal can schedule another. Cancel old reads when leaving or changing the query or reader, and ignore their late answers.

## 2. The list

In Work's look (`work.md`, 1), in order:

1. The kicker "PROJECT · Tasks". The headline "N running, M not running.", with digits and the same counts as Home's tile (`home.md`, 1.1). On a positive stuck count, add "One is stuck.", "Two are stuck.", and so on, in signal ink. It leads to the Stuck section; if the kind filter hides that section, clear the filter to show it.
2. "All N" and each kind's chip, with its dot and count, before filtering. The kind is the summary's agent name (project scope, else charter name, else `agent`) or `job`. Names go in byte order, `job` last. Use the tile's marks where supplied and a neutral dot where the name has no known mark. Choosing a kind filters the sections, not the headline.
3. One section per nonempty phase, headed "PHASE · N". Stuck's heading and its rows' second lines take signal ink. The bylines and section order are:

   | Phase | Byline |
   |---|---|
   | Running | a worker runs it now |
   | Queued | wants a run: waits for a worker, an account or its retry |
   | Idle | between turns, until a message, an answer or a sub-task wakes it |
   | Waiting | not started: a task it depends on isn't done, or a resource is taken |
   | Closing | its work is over, and it is settling |
   | Paused | a person paused it |
   | Stuck | temper stopped it: nothing moves until someone releases or cancels it |

**A row** has the 7 px kind dot and kind in muted mono, title, and right-aligned short age (`40 s`, `9 min`, `2 h`) from `phase_since`. The age is projected from the wall at receipt onto the client's monotonic clock and advances each minute without a read. A task without a title says "Task N, untitled" in muted ink. Order rows by kind as above, then task number; a new observation, spend or title does not order rows.

Beneath the title, join the following with " · ", leaving absent facts out:

- **Why this phase:** the task's own line supplies the observation or wait. Running says "preparing", "starting", "writing", the tool's name, "waiting", "ending" or "running". Due says "waits for a worker"; backing off says "retry K of M in T: REASON", using only the values in the retry notice and line. Idle uses its first wait: "waits for your next message", "waits on its sub-tasks" or "waits on you: QUESTION" where those are the waits. Waiting names the first pending dependency, "after task N, TITLE", or the wait for resources. Closing says what it settles. Paused names who paused it and when. Stuck says the hold's cause as the task page does (`task.md`, 2). A reference in a line may name a readable task or question; add its known title or words, not invented content.
- **In:** "in TITLE" for the nearest requester that is a goal, milestone, change or chat, using Work's kinds (`work.md`, 1). Do not say it for a row that is itself such a piece. Follow the actual requester chain rather than substituting recorded recipe membership, which can survive a move. Resolve references by number from the list and keyed reads for missing readable references; share those reads across rows.
- **Spend:** "N spent", the task's own spend, left out at zero.

**Jobs** use a title by kind (`../../domain/worker/jobs.md`, opening table), not the untitled-task fallback: "Prepare: stack the landing", "Key: check whether a gate needs to run", "Merge: bring the base into the branch", "Close: settle the branch before it lands", "Finish: check and push the offered commit", "Head: prepare the landing head", "Write: commit the changed files". An unknown kind names its number. Only name a running job's hook where the client has that path; a conventional path is not a report of what ran.

The terminal draws the same sections and words, with the rows as lines and no ink distinction.

## 3. The task sheet

A row opens the sheet (as `../root.md`, 1.6, *The sheet*) over the unchanged list. The backdrop dims it; Esc, ✕ and a click outside close it without moving the list. The address names the task and reopens it after reload or from a shared link. Show details only for an agent or job in this project, including one that has ended. The sheet is `min(820px, 100% − 48px)` wide and an agent's is `min(760px, 100vh − 48px)` tall; a job's fits its facts. On a phone it fills the screen.

- **Head and facts:** the muted dot and "KIND · Task N" in mono, "Open task" linking to the full task page, and ✕ on the same line. Then the row's title at 20 px. Muted labels: "State" (phase, elapsed time and "since HH:MM"; show the ending if the task ends), "In" (piece of work), "Asked by" ("Task N · TITLE" or "you" for the reader), "Model" (task's selection including effort and speed), "Spent", and the row's why for queued, waiting, paused or stuck. A job has "Job" and "Deadline" in place of Model. Don't present an authority deadline as a worker deadline. Read the selected task's document and follow its watch; a watch ending isn't on its own a result. Retain the last authorized facts while the task's ending is read, and distinguish an unavailable result from a failure or a success.
- **Agent:** "Calls, as each turn commits". Follow `jig_client::thread` with the selected task's activity as the task page does (`task.md`, 2), but don't open a live run or draw agent words. Show entries in committed turn and call order. Each has the turn's HH:MM:SS, tool and input on one ellipsized line, and the committed call outcome below in signal ink if failed. Do not draw the call's output. Open at the end of the calls, follow while the end is in view, and let "Earlier calls" read further back without moving the current anchor. While running, the last line says "now", what the task is observed doing and since when, from its task line.
- **Job:** "Result", then "Once it ends: its result, or why it failed." until an ending arrives. Use the task page's result or failure words when supplied. For either executor, a task ending while open keeps its place in the sheet even after its list row goes away. The terminal prints the facts, then the calls or the job's result.

## 4. Checks

Focused worlds check the census against an independent expectation for each task in a world holding all phases, and against Jig's summary of that same world. They follow a cut watch to its end, check stable keyed row order under an observation change, and check the sheet's URL, Escape and retained list and viewport at the client and shell boundaries. Titles (jobs and untitled tasks), the stuck sentence and the tile link are view checks. A fuzzy client world varies paging and late answers across navigation and checks the settled list and its handle ownership.

## 5. Later

Call output, hook console output and words being written. Actual hook paths, the worker's deadline and opaque job success results would need facts the task read doesn't supply.
