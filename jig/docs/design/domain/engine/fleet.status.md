# fleet: status

2026-12-16. Where the tree's code lags or departs from [fleet.md](fleet.md).





- **Not yet:** the whole document: runs on the engine's own slots under
  `smith-inline-agent`; the two-claim placement balance.  the point-load fences remain `vocabulary.status.md`, 1.2, and `decisions.status.md`, 1.3.
   the brief's missing sections remain `briefs.status.md`, 1.  turn-call objects remain `executors-transcripts.status.md`, 1.  the missing tools remain `executors-tools.status.md`, 1.
   the restart-oracle gaps remain `../testing.status.md`, 9.
   the pending-reasons continuation gap remains `settings-proposals.status.md`, 1.
   the settings-holder gap remains `settings-proposals.status.md`, 1.
   the ignored restore stories remain `settings.status.md`, 10.
- **Not yet:** 1: a provider's list read past the `fleet.reads` table is refused busy; the push asserts instead. Removing an account forgets its read in accounts without cancelling it in the fleet, so it can still fill a place when a replacement account asks.
- **Not yet:** 1: the `fleet.reads` usage table refuses an excess read busy; its push asserts instead if an application's base gives it fewer places than `accounts.accounts`. The start does not check that relation.
- **Not yet:** 2, *A job may name the worker it is for*: a job's spec names no worker, and a batch is not checked for one [in flight: change 41450].
- **Not yet:** 2, *A job may name the worker it is for*: the fleet's job checks, refusal and start take no worker, so no claim is kept to one worker's channel [in flight: change 41451].
- **Not yet:** 2, *A job may name the worker it is for*: the core neither keeps a named job to its worker nor fails one its worker can never take [in flight: change 41457].
- **Not yet:** 7: the hosted entries in a hello past `fleet.slots` are cancelled; up to twice the limit, the fleet cancels only live entries and neither acknowledges nor cancels answered ones. It drops all entries past twice the limit without reply.
