# Live confinement for new runs

A deployment owner can turn run confinement on or off without restarting
the engine or its workers. An attempt already assigned keeps the mode it
started with. This changes who picks the mode and when, not what the fence
allows (`../domain/worker/reach.md`, sections 2–7).

## 1. The deployment setting

Add `run-confinement`, a setting with one deployment-wide value. Only a
person who owns the deployment can make it effective, through the ordinary
versioned settings change. A proposal or history restore takes effect only
through the same authorization and commit. Reset restores the default; refuse
removal. The engine restores the committed setting before assigning runs. It
is not pinned to a task's charter or settings revision. Neither a charter nor
an agent may choose an attempt's mode. See section 5 for project scope.

| Value | What the next attempt asks of its worker |
|---|---|
| `worker-default` | Use the worker's existing choice, including the stock default. This is the initial value and what reset restores. |
| `confined` | Require the worker to spawn with the existing fence. If it cannot, the attempt must not run. |
| `unconfined` | Use the existing unconfined launch unless the worker invocation explicitly requires confinement (section 3). |

Use the existing settings read, apply and revision history, with `temper ctl`
as the first write surface. A settings read shows the configured policy, not a
claim about every worker or every running attempt. Actual modes and refusals
belong in the worker's run notes. Warn in the help that an unconfined run has
its worker account's access. No new settings page or per-worker switch is
needed.

## 2. Carry the choice with the assignment

Resolve the mode when the engine assembles each attempt's assignment, not
when it encodes or sends it (`../domain/root-translation.md`, section 2.1).
Use the settings in effect in the claim's decision order: a claim before
an accepted edit takes the old choice; a claim after it takes the new one.
The journal holds both output and settings replies through the commits they
follow. An assignment reflecting an edit cannot leave before the edit is
durable. If its commit fails, it and the later assignments do not leave;
restart reads the last durable choice
(`../../../../jig/docs/design/domain/engine/decisions.md`, sections 1.1–1.2).
A refused or stale edit does not affect what an assignment takes.

Encode the choice in the application-owned `Items` payload
(`../protocol/wires.md`, sections 5–6), with `worker-default` as the field's
layout default and no `droppable`. An explicit choice needs `Items` even with
no workspace; those items carry policy alone, and must not cause checkout,
saving, or workspace grants. Retain the mode before discarding the empty
workspace. A workspace-less `worker-default` assignment still needs no
`Items`. Jobs do not set or read this field.

Use the same rule for a worker on a socket and for the box's in-process worker.
Keep the existing wire versions. An older engine's assignment takes
`worker-default`; a new engine can send that value as before to an older
worker. An explicit `confined` or `unconfined` cannot be silently dropped:
a worker whose layout cannot keep it is skipped through the ordinary
*untranslated* path, without spending a try there. Update workers before
using either explicit value if they are needed for placement. Reset does
not itself clear an older worker's per-task channel exclusion; the normal
reconnect clears it
(`../../../../jig/docs/design/protocol/channel/layouts.md`, section 5.1).

Do not broadcast a mutable mode separately from the assignment. A worker need
not acknowledge a settings revision, and an older queued assignment arriving
after the edit still carries the choice it was sent with. From acceptance through
checkout preparation, agent spawn, and cleanup, the attempt uses one mode.
An edit does not stop or restart it, change its environment, or add or remove
scratch or grants. A retry or resumed task given a new assignment takes the
choice then; a reconnect that adopts the same running attempt does not. This
also means a process not yet spawned can still take the old choice if its
assignment was made before the edit. The setting is not a way to contain work
already running.

## 3. What the worker does

- **Keep the local configuration.** `temper.toml` still names the machine's
  paths, toolchains, caches and scratch; its defaults, validation and file
  format stay. `worker-default` keeps the choice and behaviour in
  `../protocol/configuration/reach.md`, section 3, including the existing
  exceptions when confinement isn't available. An explicit deployment mode
  overrides the file's choice of mode, never the file's paths or checks.
- **Preserve `--confine` as an invocation floor.** It does not write the
  setting. On an explicit `unconfined` assignment, an invocation started
  with `--confine` must not spawn unconfined; refuse the conflicting request
  with words naming both choices. Don't silently run it under a different
  mode than the explicit deployment choice. `worker-default` on that
  invocation retains today's `--confine` behaviour. Carry the flag separately
  from the local default, rather than only rewriting `reach.unconfined`.
- **Be ready even when the default is off.** Prepare the validated reach
  resources, check Linux's ability to restrict before taking runs, and size
  the worker to support confined and unconfined attempts side by side up to
  its existing places. Keep setup and probe results separate from the mode.
  A failure introduced by preparing dormant reach resources (opening roots,
  preparing scratch or sweeping old scratch, for example) is a readiness
  failure, not a new startup refusal for an otherwise valid unconfined worker.
  Keep existing startup diagnostics and refusals for invalid configuration,
  resources needed for ordinary operation, and setup required by the local
  default. An edit does not reread files, re-resolve paths or replace the
  probe; missing prerequisites may still require an operator action or restart.
- **Require the fence when asked.** For explicit `confined`, a platform
  without support (including macOS) or a failed reach setup or probe refuses
  the attempt before preparing its workspace, with the reason; this includes
  attempts without a workspace or program source. Use the existing permanent
  invalid-start refusal, rather than returning busy forever. This first cut
  does not add fleet capability routing. A later failure to build or apply
  the fence refuses the start, never retries without a reach.
  The worker's startup line distinguishes its local default from its ability
  to restrict. Its run notes say the actual mode and the source of the choice
  or the cause of refusal, retaining existing path and shared-cache notes.
- **Keep resources owned by their runs and workstreams.** Unconfined
  launches do not get private scratch or reach variables. A confined attempt
  needs its configured workstream caches even when its workspace was prepared
  or held by an unconfined attempt. Ensure missing directories exist before
  granting them, including on workspace reuse or restore; never reset an
  existing cache to enable the fence. A cache preparation failure must not
  result in an unconfined spawn. Keep caches with the workspace under the
  ordinary retention and cleanup rules. Switching modes does not repurpose
  a live attempt's files.

A confined run sees the usual workspace and configured caches, which earlier
unconfined work may have been able to write. An unconfined process still alive
under the same account has that account's access, even while the worker
launches new processes with a fence. This setting does not clean those files,
revoke that access, or provide isolation from an unconfined peer. It affects
run agents and their descendants, not the worker's own Git or job hooks
(`../domain/worker/reach.md`, section 13).

## 4. How to check it

- **Settings and engine:** an owner sets and resets at a revision; a
  non-owner, bad value, stale revision, or failed commit changes neither
  the stored value nor the value used for assignments. Restore keeps the
  last committed choice. A task made before the edit gets it on its next
  new assignment; an assignment already queued for send keeps the old choice.
  An older worker layout keeps the default but refuses both explicit values
  at conversion. Workspace-less attempts carry explicit values; no job
  acquires a run policy. If section 5's project scope is taken, check two
  projects, a task with no project, conflicting deployment and project
  choices, and project deletion followed by a settings restore.
- **Worker world:** keep one unconfined attempt live across enabling and one
  confined attempt live across disabling. Hold a start in preparation during
  an edit on each side. Check each spawn's reach, environment and files;
  the next attempt in each direction uses the new mode, existing attempts
  finish with their own resources, and reused and restored workspaces have
  their caches without losing existing entries. Check default and flag
  precedence, unavailable restriction (including macOS), and a refused
  reached spawn with no unconfined fallback.
- **Integration:** cover an accepted edit followed by a new assignment on
  the real settings-to-worker route in the box and on the remote channel
  with fakes. After landing, the process story witnesses both directions on
  Linux, with no restart. Do not run that story during development.

## 5. Project scope

A per-project policy needs no additional worker mode or wire field. The
engine selects the effective value from the task's own project number in
the claim, never from a repository named in its items or a caller's
selection. Delegates use the project they inherit. A task in no project
takes the deployment choice. A
project edit, like a deployment edit, changes only later assignments;
changing it back does not alter an attempt already assigned.

The recommended first cut is a deployment-owned list of projects requiring
confinement. A listed project's new attempts take `confined`; any other
project and project-less work take the deployment choice. Removing a project
from the list restores inheritance. Thus an owner can start with one project
and expand to all, but cannot leave one unconfined under a deployment-wide
`confined`. Keep this as a deployment policy in the store, not a stored
project-owned setting or a checkout's file: the decision governs what access
code from a project will have before any of it runs
([project-as-code.md](project-as-code.md), section 2). Key the bounded list
by unique engine project numbers. Check that they still exist when an
edit is decided, including an accepted proposal or history restore; name
any deleted or unknown project in the refusal. A project removed after
an edit leaves an inert entry until the next edit; project numbers are
never reused (`../../../../jig/docs/design/domain/model.md`, section 6.1).
The settings read distinguishes the deployment choice from the projects
requiring confinement and marks any inert entry.

Two alternatives: allow deployment owners to set either explicit mode per
project, making the deployment value a fallback, not a floor; or ship the
deployment switch alone. An override in both directions allows an explicit
unconfined exception when the deployment is otherwise confined. It is not a
power for project owners. Delegating policy to them is a separate choice;
it must not let a project weaken a deployment requirement. Project-level mode
selection is not isolation between projects sharing a worker account (section 3).

## Open questions

- **Project scope for the first cut** (section 5): recommend a deployment
  default plus deployment-owner opt-in to confinement per project. It lets
  operators roll out the fence gradually without allowing an exception to
  a deployment-wide requirement. Alternatives: deployment-owner overrides
  in both directions, or deployment-wide only. A separate web control,
  per-worker policy, and confining job hooks are outside this draft.
