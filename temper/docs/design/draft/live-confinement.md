# Live confinement for new runs

A deployment owner can turn run confinement on or off for a project without
restarting the engine or its workers. An attempt already assigned keeps its
mode. The live setting is the only control: neither `temper.toml` nor
`--confine` chooses it. With no setting saved, every project starts
unconfined. There is no deployment-wide switch or new web or TUI control.

## 1. Policy by project

`run-confinement` is the list of projects requiring confinement, initially
empty. A project on the list requires the worker to enforce the fence; a
project off it, and any task in no project, runs unconfined. To turn it off
for a project, remove that project's number from the list. Neither a
charter nor the worker can override the choice.

Keep the list in one deployment-owned setting in the ordinary versioned
store. Only people who own the deployment can decide edits. This is the
deployment's trust policy: it governs the access project code will have on
the worker, so it is not editable by landing a file in the project
([project-as-code.md](project-as-code.md), section 2). The engine loads the
last committed list before assigning work. The mode isn't pinned to a task's
charter or settings revision.

The list holds at most 256 distinct nonzero project numbers and is shown in
number order. Judge IDs using the engine's facts at the decision, not a
person's memberships. A project becomes closed when deletion is admitted
(`../../../../jig/docs/design/domain/people/acts.md`, section 2). Its
number is never reused (`../../../../jig/docs/design/domain/model.md`,
section 6.1), so its stored entry becomes inactive and does not apply to a
new project with the same name. The current read marks inactive entries
from the same snapshot as the stored value. First check the bound, nonzero
numbers and uniqueness, then compare the sorted numbers with the effective
current list (empty when following the default). An unchanged list is a
no-op even with an inactive entry. Check project liveness only for a list
that changes: refuse any closed or unknown project it names, including on
acceptance of a proposal or a restore.

Use `temper ctl settings show run-confinement` and the existing revision-checked
`temper ctl settings apply` (`../client/ctl/tools-reads.md`, section 1;
`../client/ctl/tools-acts.md`, section 1). The setting's `value` is the whole
list. For example, an apply file for project 42 alone:

```json
{"items": [{"setting": {"kind": "run-confinement"}, "set": [42]}]}
```

A new list replaces the old one; preserve the other projects' entries when
changing one. Reset takes the empty list and removal of the setting is refused.
JSON keeps `value` in apply's form and reports inactive numbers separately.
Keep ordinary settings proposals, reviews and history restores, under the
same authority and validation as any edit. The restore step can retain a
historical value in the proposal even when it equals the current value;
accepting that item then makes no change. No ctl-only special case: an
unchanged round-trip through any existing settings card does not edit the
policy. No new card or control. Help warns that an unconfined run has the
worker account's access. The read shows the policy, not the mode of an
already-assigned attempt.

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

Add a boolean to the application-owned `Items` payload, default `false`
and not `droppable` (`../protocol/wires.md`, sections 5–6). A confined run
needs `Items` even with no workspace; in that case they carry mode alone
and must not cause checkout, saving, or workspace grants. Retain the mode
before discarding the empty workspace. An unconfined assignment with no
workspace still needs no `Items`. Jobs do not set or read this field. Only
the mode crosses the wire, never the reach.

Use the same rule for a worker on a socket and for the box's in-process
worker. Keep the existing wire versions and ordinary layout conversion;
no upgrade-specific code or migration of confinement policy. A missing
field decodes as unconfined on the new worker. A worker layout that cannot
carry `true` cannot take that assignment, with the ordinary *untranslated*
refusal (`../../../../jig/docs/design/protocol/channel/layouts.md`, section 5.1).

An assignment already assembled keeps its mode even if it is still queued
or preparing at the edit. From acceptance through checkout preparation,
agent spawn, and cleanup, the attempt uses one mode. An edit does not stop
or restart it, change its environment, or add or remove scratch or grants.
A retry or resumed task given a new assignment takes the choice then; a
reconnect that adopts the same running attempt does not. This setting does
not contain work already running unconfined.

## 3. What the worker does

- **No confinement configuration.** Retire the entire `[reach]` table in
  the box's and worker's `temper.toml`, including custom paths, toolchains,
  caches and scratch. It is not read, emitted by init, or offered in config
  help. Nothing from the old table seeds or overrides the live setting.
  Removing a pre-release key follows the file's normal unknown-key rule
  (`../protocol/configuration/file-formats.md`, sections 3–4), with no
  format change. Remove any use of the retired table or flag from files
  and launchers that used them; a deployment that relies on confinement
  must set its projects before admitting new work. Fault injection belongs
  in the worker's test harness, not a confinement option in a configuration
  file.
- **No flag.** Remove `--confine` from `temper box`, `temper-box serve`
  and the internal box serve path. Remove parsing, forwarding and restart
  plumbing and the flag's help and generated command references; an old
  invocation using it is invalid. No automatic opt-in at startup, in init,
  or in setup (`../protocol/setup/box.md`, section 1).
- **Keep the stock fence.** For a confined attempt, use the existing stock
  machine paths and worker-local private scratch, and the worker's grants
  for the workspace, borrowed objects, pinned agent, program source and
  supplemental files, with the same checks and rights
  (`../domain/worker/reach.md`, sections 2–5 and 7). No configured toolchain
  grants, custom cache grants or external scratch. The worker's own
  environment is still separate from what the fence lets a run reach.
  Unconfined agents launch without the reach, private scratch, or its
  environment bindings. Scratch and program files still belong to their
  attempt, and are cleaned up when it ends.
- **Separate readiness from policy.** On Linux, resolve and prepare the
  stock reach and run the existing restriction probe before admitting work.
  Size the worker for both kinds of attempt up to its existing places. A
  fence-only preparation or probe failure marks confinement unavailable;
  it does not prevent unconfined work. Failures of ordinary startup still
  refuse startup. An edit doesn't re-resolve paths or repeat the probe.
- **Require the fence.** An attempt requiring confinement refuses before
  preparing its workspace if the fence is unavailable, including on macOS
  and for a run with no workspace or program source. Use the existing
  permanent invalid-start refusal, naming the reason. No fleet capability
  routing in this change. A later failure building or applying the fence
  never falls back to an unconfined spawn. The worker's startup line says
  whether it can confine; each run line says its actual mode (and grants
  when confined) or the cause of refusal.

A confined run sees its usual workspace, which earlier unconfined work may
have been able to write. An unconfined process still alive under the same
account has that account's access even while the worker starts confined
processes. This setting does not clean those files, revoke that access, or
isolate two projects from one another. It affects run agents and their
children, not the worker's own Git or job hooks
(`../domain/worker/reach.md`, section 13).

## 4. How to check it

- **Settings and engine:** an empty list leaves every run unconfined. An
  owner adds and removes one project without affecting another project or
  projectless work. Reject lack of deployment ownership, invalid entries,
  closed projects in an edited list, and stale revisions. Exercise read to
  apply round-trip, an unchanged list beside a different edit, and the
  ordinary settings proposal and restore paths. Verify no reuse of a closed
  project's policy by a new project. A failed commit lets no dependent
  assignments leave; a restart takes the last durable list. An already
  queued assignment keeps its mode. A workspace-less confined assignment
  carries the mode; no job acquires it.
- **Worker world:** keep one unconfined attempt live across enabling and one
  confined attempt live across disabling. Hold a start in preparation during
  an edit on each side. Check each spawn's reach, environment and files;
  the next attempt in each direction uses the new mode, existing attempts
  finish with their own resources. Check unavailable restriction (including
  macOS): refuse a mode-only confined assignment before checkout and start
  an unconfined one on the same worker. A refused reached spawn has no
  unconfined fallback. Use world inputs for probe failures, not
  `[test] restrict`.
- **Configuration and CLI:** no sample or generated file emits `[reach]`,
  and no help or command form offers `--confine`. Check the removed key and
  flag as invalid input, and that box serve and restart carry no opt-in.
- **Integration:** cover an accepted edit followed by a new assignment on
  the real settings-to-worker route in the box and on the remote channel
  with fakes. Exercise a project run for the confined box path; a first
  subscription trial in no project stays unconfined. After landing, the
  process story witnesses both directions on Linux, with no restart.
  Write and compile it during the goal, don't run it.

## 5. Later

Web and TUI editing controls, custom reaches, per-worker policy, and
confining job hooks are outside this work.

## Open questions

None.
