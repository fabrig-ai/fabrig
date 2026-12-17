# Warm jobs

The engine's side of a repository's base (`../worker/bases.md`): the forge hears each repository's landing branch move on the watch it already keeps of it, sends each worker that runs the warm kind a warm job at each move (`../worker/jobs.md`, 2, kind 11), one at a time per worker and repository, brings a worker that was away up to each branch's newest head from what its hello names, and keeps what the jobs answer for the workers tab. It builds `../../draft/warm-bases.md`, 5.1 and the row of 5.2; the base, its update and the hook are the worker's.

## 1. In one page

- **Each landing branch's moves are heard** (section 2) on the watch a tier, a goal, a change or a follow keeps of it: every move the forge records, by temper or anyone, is a move for warm jobs, which keep no watch of their own.
- **A warm job per worker and repository at each move** (section 3), to each linked worker whose hello covers the warm kind, named for that worker; hook or none, the job's checkout decides.
- **One at a time per worker and repository** (section 4): a move while one is out is taken by the next, sent as it ends at the newest head.
- **A worker catches up** from its hello (section 4): each base it names behind its branch's head, and each repository whose last warm found the hook where it has none, gets a job at once.
- **A failure** (section 5) is tried again within the job's tries, then waits for the next move; the base stays where it was.
- **Kept in memory** (section 6): the jobs out, each worker's bases and last failures, rebuilt at a restart from jig's live tasks and the hellos that follow.
- **Told** (section 7): the forge's subject `bases`, each worker's bases with their heads and last failures, which the workers tab draws (`../../client/pages/workers.md`, 1).

## 2. Hearing each landing branch

- **The forge hears each adopted repository's landing branch** (`adoption.md`), the one temper lands into, on the watch it keeps of that branch while a tier, a goal, a change or a follow names it (`adoption.md`, 11; `../after-landing-runs.md`, section 2), its tip read as `topics.md`, 1.2 reads landings. Warm jobs keep no watch of their own, so they cost no read and no room against the forge client's bounds (the user, 2026-12-17).
- **What goes unheard:** temper's own landings are always heard, since the change that lands one names its branch. A move made outside temper while nothing names the branch is heard once something names it again, at its next observation, from the tip the forge last held (`adoption.md`, 11); until then that repository's bases stay where they were, which costs only where no work is in flight.
- **A move** is each tip the forge records that differs from the one it held, the branch's first observation included; a restart's fresh read of each watched branch (`effects.md`, section 2) finds the moves made while the engine was down. A move here starts no tier run where no tier follows the branch, and publishes no news of its own.
- **One repository, one following,** whatever adoptions name it (`adoption.md`): the warm jobs are the repository's, made in the project that writes it, or, with none, the lowest-numbered project adopting it as context, with that adoption's landing branch.

## 3. A warm job

- **Made for one worker, one repository, one head:** a procedure task of the forge's, `warm`, in the repository's project, made as a tier run's task is (`../after-landing-runs.md`, section 2): the deployment's, with a budget of zero (jig's `domain/authority.md`, section 6). Its words: `Warm OWNER/NAME on WORKER at HEAD`, the repository as it was adopted, the worker's configured name and the head's first 12 hexadecimal digits. Its parameters name the repository, the worker's setting number and the head, so a restart reads them back (section 6). Its one step delegates the job, and it ends as the job ends, whatever the end: it never holds, so nothing of it reaches the project's people.
- **Why a procedure:** jig makes a deployment's task that runs no agent with a budget of zero and makes no job with none, and a delegate's hold reaches its procedure, where a task of the deployment's own would reach the project's escalation role.
- **The job:** kind 11, its spec the worker wire's `JobSpec` holding a `WarmRequest`, the repository's name, its landing branch and the head (`../worker/jobs.md`, 2, kind 11, and 3); named for its worker by the worker's setting number (jig's `domain/engine/fleet.md`, 2); its deadline the hooks' ceiling, `forge.hook_timeout_max_ms` (`../landing-settings.md`, 1.1), plus 3,600 seconds for the update's own steps. Its workspace holds that repository alone, read-only, its start the head, made as a flake's trial job's is (`../finding-proofs.md`, 11): the repository's remote and the project's forge identity reach the worker's update in the item, never the hook (`../worker/bases.md`, 3.1). The job's checkout decides: a head with the hook is warmed, one without it retires the base.
- **Allowed as a trial job is:** the engine declares the warm kind with its spec of 4,096 bytes, its result of 512 and that deadline, and the stock delegation holds it, brought to existing projects' policies and live tasks as each kind temper adds is. A project whose policy doesn't allow it has its job refused, which is a failure of that job (section 5).
- **Sent only where it can run:** to a worker that is linked, its admitted hello covering the warm kind as jig judges a job's host (jig's `domain/engine/fleet.md`, 2, `job_short`). A worker paused or draining is sent one as any linked worker is, and its job waits there, as a named job does.

## 4. When one is sent

The forge keeps a warm entry per worker and repository (section 6): the job out, if any, with its head; the base the worker keeps, as its hello and its jobs' answers last said; its last failure.

- **At a move** of a repository's landing branch to a head, each linked worker covering the kind with no job out for that repository is sent one at that head. One with a job out is sent nothing now.
- **At a job's end,** answered or failed (section 5), its entry has no job out, and where the branch's head is no longer the job's head and the worker is still linked and covering the kind, the next is sent at once at the newest head: one update covers every move since the last, as a tier's next run does.
- **At a worker's admission,** the bases its hello names (`../worker/bases.md`, section 6) replace what the forge held of that worker's bases, each matched to the adopted repository whose remote it is, the remote the engine gives a job's item; a base of no adopted repository is not the forge's, sent nothing and shown nothing. Then, for each followed repository whose head the forge knows and that has no job out for that worker, a job is sent at that head where the worker's base of it is at another head, or where it keeps none of it and the repository is *hooked*.
- **Hooked:** a repository whose last warm answer, from any worker, was `warmed`, or of which an admitted hello names a base; an answer `no_hook` makes it not hooked. So a new worker, or one back from away, warms each repository that has a hook without waiting for a landing, and costs nothing for one without.

## 5. Answers and failures

- **`warmed`, with a head:** the worker's base of that repository is at that head, and the repository is hooked.
- **`no_hook`:** the worker keeps no base of it, and the repository is not hooked.
- **A failed try:** each attempt that fails, before the job's tries are spent, is its entry's last failure at once (below), while jig tries it again as any job (jig's `domain/tasks/lifecycle-holds.md`, 1). A named job whose worker is withdrawn, or that its worker can never take, fails as jig's `domain/engine/fleet.md`, 2 says.
- **Held:** a warm job held for any cause, its tries spent or its wait for its worker past its bound, is cancelled by the forge at once, as a flake's trial job is. Its entry's last failure is then the hold's words, and nothing is sent again until the next move, or a hello that catches it up.
- **Not made:** a refused seed or batch is the entry's failure, `couldn't be made: WHY`, and no job is out.
- **Its last failure:** the head it was sent at, when the forge heard it, and its words: the failed attempt's as its retry notice keeps them, the hold's, the refusal's, `its answer didn't read` for a result that doesn't decode, or `cancelled` for one cancelled by anyone else, at most 512 bytes. It stays the entry's last failure, a later warm leaving it, until the next failure replaces it, so the row says when a base last failed and at which head; the base itself stays at its previous head (`../worker/bases.md`, 3.3).

## 6. What it keeps

- **Nothing is stored:** a warm entry, a hooked mark and a worker's coverage live in the forge's memory.
  - *The jobs out* are jig's live warm tasks: at a restart each live `warm` procedure is its worker's and repository's job out, at the head its parameters name, so none is sent beside it.
  - *The bases* come back with each worker's hello, every worker dialling again after the engine's restart.
  - *The last failures and hooked marks* start empty: the next failure tells its own, and a repository whose every warm failed before any worker kept a base of it waits for its next move.
  - Why: a stored record would need a store version for what the hellos already restore, at the cost of one warm job per base behind its branch; the failures alone would be lost, and a hook still failing fails again.
- **A worker's link lost:** its entries stay, its row showing the bases last known; its jobs out wait for it, as named jobs do, so its return sends nothing for a repository with a job out, and catches up the rest.
- **A worker withdrawn:** its entries go; jig fails its jobs out, and their ends are dropped.
- **A repository no longer adopted:** its following and entries go; its jobs out run to their ends, which are dropped.

## 7. Told

- **The subject `bases`,** the forge's, of the deployment's scope (`../../client/forge/served.md`): a row for each warm entry of a worker not withdrawn that has a base or a last failure: the worker's setting number, the repository as it was adopted (`OWNER/NAME`), its base's head if it keeps one, and its last failure, its head, its time and its words. By worker number, then by repository. At most 1,024 rows; past that, cut, and the record says so. It is marked wherever an entry's base or last failure changes, or an entry goes.
- **Read by** a person with a role in the deployment, as jig's `deployment` document is, for the workers tab (`../../client/pages/workers.md`, 1). The remote, the item and the hook's output never reach it.

## 8. Its tests

- **Focused,** in the forge's domain: an adopted repository's landing branch left unwatched while nothing else names it, and a move heard on a change's watch of it sending warm jobs; the sends, ends, catch-up and failures of sections 4 and 5 on its entries; the rows of section 7.
- **The engine's world** (`temper/tests/engine/domain`): two workers whose hellos cover the warm kind and one whose doesn't, each move sending one job to each of the two, named for it; a move while one is out sending nothing, and the next at the newest head as it ends; a hello naming a base behind its branch, and a new worker with no base of a hooked repository, each sent one at once; a failed try tried again, then held, cancelled and waiting for the next move; a restart keeping the job out; the subject's rows, a base's head and a last failure.

## 9. Later

- **Fewer warm jobs where no hook is,** if a deployment shows their cost: the draft's section 11.
- **A finding for a warm hook that fails** at several heads running: the draft's section 11.
