# Live confinement for new runs

A deployment owner can turn run confinement on or off for a project with
`temper ctl`, without restarting the engine or its workers. An attempt
already assigned keeps its mode. There is no deployment-wide switch or
new web or TUI control. This changes who picks the mode and when, not
what the fence allows (`../domain/worker/reach.md`, sections 2–7).

## 1. Policy by project

`run-confinement` holds a list of project numbers and their explicit modes:

| Entry for the project | What the next attempt asks of its worker |
|---|---|
| None | `worker-default`: use the worker's existing choice. Tasks in no project always take this path. |
| `confined` | Require the worker to spawn with the existing fence. If it cannot, the attempt must not run. |
| `unconfined` | Use the existing unconfined launch unless the worker invocation requires confinement (section 3). |

Keep the list in one deployment-owned setting in the ordinary versioned
store, initially empty. Each entry applies only to its named project. Only
people who own the deployment can decide edits. This is the deployment's
trust policy: it governs the access project code will have on the worker, so
it is not editable by landing a file in the project
([project-as-code.md](project-as-code.md), section 2). Project ownership
alone, a charter or an agent does not confer that power.

The list holds at most 256 entries keyed by the engine's project numbers.
Refuse duplicates, unknown modes, project zero, and numbers that do not
name open projects, with the offending entry named. Judge open projects
using the engine's facts at the decision, not a person's memberships. A
project becomes closed when deletion is admitted
(`../../../../jig/docs/design/domain/people/acts.md`, section 2). Its
number is never reused (`../../../../jig/docs/design/domain/model.md`,
section 6.1); its stored entry is inactive and the next edit to the list
must omit it. For the current settings read, the engine says which rows
are inactive in the same snapshot as the stored value. The engine loads
the last committed list at startup, before assigning work. The mode isn't
pinned to a task's charter or settings revision.

Use `temper ctl settings show run-confinement` and the existing revision-checked
`temper ctl settings apply` (`../client/ctl/tools-reads.md`, section 1;
`../client/ctl/tools-acts.md`, section 1). The setting's `value` is the whole
list. For example, an apply file for project 42 alone:

```json
{"items": [{"setting": {"kind": "run-confinement"}, "set": [{"project": 42, "mode": "confined"}]}]}
```

A new list replaces the old one; keep the other projects' entries when
changing one, and omit a project's entry to give it its worker's default
again. Reset is the empty list and removal of the setting is refused.
JSON keeps `value` in apply's form and reports inactive numbers separately;
text marks inactive entries. Help warns that unconfined agents have the
worker account's access; the read shows the policy, not a claim about
actual or already-running attempts.

This kind is direct-apply only in the first cut. Refuse it in ctl proposals
and in agent proposals (both inline and from a settings note). At engine
judgement, refuse it if presented for proposal acceptance. If a history
restore includes this setting among its items, refuse the whole restore,
even if the retained list equals the current one. Report that the owner can
read the retained values with `temper ctl revision show` and reapply them
through ctl. This leaves no path for an existing generic proposal card to
accept a policy change it cannot show.
No web, TUI or agent editing surface is added.

## 2. Carry the choice with the assignment

Resolve the mode when the engine assembles each attempt's assignment, not
when it encodes or sends it (`../domain/root-translation.md`, section 2.1).
Use the task's own project number in the claim, never a repository named in
its items or a caller's selection. Delegates use the project they inherit.
Read the setting at that point in the claim's decision order: a claim before
an accepted edit takes the old mode; a claim after it takes the new one.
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
`Items`. Jobs do not set or read this field. Only the mode crosses the wire;
which paths the worker grants stays the worker's business as before.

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
  exceptions when confinement isn't available. An explicit mode for a
  project overrides the file's choice of mode, never its paths or checks.
- **Preserve `--confine` as an invocation floor.** It does not write the
  setting. On an explicit `unconfined` assignment, an invocation started
  with `--confine` must not spawn unconfined; refuse the conflicting request
  with words naming both choices. Don't silently run it under a different
  mode than was set for the project. `worker-default` on that
  invocation retains today's `--confine` behaviour. Carry the flag separately
  from the local default, rather than only rewriting `reach.unconfined`.
- **Be ready even when the default is off.** Prepare the validated reach
  resources, check Linux's ability to restrict before taking runs, and size
  the worker to support confined and unconfined attempts side by side up to
  its existing places. Keep setup and probe results separate from the mode.
  Anything that would have refused this worker's startup before this change
  still refuses it. A failure from a newly exercised fence-only check
  (resolving stock reach or counting its rules, opening fence roots, preparing
  or sweeping private scratch) marks the fence unavailable instead of newly
  preventing an otherwise valid unconfined worker from starting. An edit does
  not reread files, re-resolve paths or replace the probe; missing prerequisites
  may still require operator action or restart.
- **Require the fence when asked.** For explicit `confined`, a platform
  without support (including macOS) or a failed reach setup or probe refuses
  the attempt before preparing its workspace, with the reason; this includes
  attempts without a workspace or program source. Use the existing permanent
  invalid-start refusal, rather than returning busy forever. This first cut
  does not add fleet capability routing. A later failure to build or apply
  the fence refuses the start, never retries without a reach.
  The worker's startup line distinguishes its local default from its ability
  to restrict. Its run notes say the actual mode and whether the worker's
  own default or the assignment chose it, or the cause of refusal, retaining
  existing path and shared-cache notes.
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

- **Settings and engine:** an owner changes one project's entry, then removes
  it to restore that project's default. Other projects and projectless work
  keep their own modes. Reject non-owner changes (including a project owner
  with no deployment ownership), invalid, closed or repeated entries, stale
  revisions, and any proposal acceptance or restore naming the setting.
  Include a mixed restore with an unchanged confinement list, to show that
  it refuses the whole restore. A failed commit lets no dependent assignments
  leave; a restart takes the last durable list. A task made before an edit
  gets its mode on its next new assignment; an assignment already queued
  for send keeps the old mode. An older worker
  layout keeps the default but refuses both explicit modes at conversion.
  Workspace-less attempts carry explicit values; no job acquires a run policy.
- **ctl:** show and apply the list in round-trip JSON form, preserving other
  project entries in the edit. Refuse an invalid mode or a missing project
  number with the relevant entry named. Show an inactive entry after deletion.
  Refuse proposals, including each agent input path, without partially
  applying a mixed edit.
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

## 5. Later

Web and TUI controls, per-worker policy, and confining job hooks are out of
scope. Project-level mode selection is not isolation between projects sharing
a worker account (section 3).

## Open questions

None.
