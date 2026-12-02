# settle-while-stacking: the stack settles the conflicts its repository's hooks know

Draft, 2026-12-01, asked for by the user that day, after a read of main's train on dev.fabrig.ai from 11-17 to 12-01 (`settle-while-stacking.notes.md`). It has two parts:

- fabrig's merge hook rebuilds the one-process settled image, the file set most often in conflict.
- A landing's prepare job runs the repository's `pre-merge` and `merge` hooks on a member whose merge conflicts. When they settle every conflicted file, the member stays in its round.

It answers the question `../merge-queue.md`, 5.2's last bullet left open: yes, the user said on 2026-12-01. It builds on temper's own prepare job (`../../domain/landing-prepare.md`, 1.2; `../../domain/worker/jobs.md`, section 2), on the merge job's hooks (`../../protocol/tooling.md`, 4.1 and 4.3; `../../protocol/hooks.md`) and on fabrig's reference hook (`tools/merge/README.md`).

## 1. In one page

- **The image rebuilt by its own test** (section 3). fabrig's hook knows the directory that `upgrade::the_settled_image_matches_the_story` writes. When the only files left in conflict are there, the hook runs that test with its write variable and stages the directory the test left. On any failure it puts the conflict back as it found it.
- **The stack runs the hooks** (section 4). The prepare job merges a member that conflicts again, the way its change's own merge job would: from the member's head, with `pre-merge`, the prefix below merged in, and `merge`. A tree with nothing left in conflict is committed as the member's prefix, and the stack goes on.
- **Whatever is left, the member leaves too, as today** (section 4). A conflict with the branch goes to its change's merge job and resolution. A conflict with an earlier member alone waits, first in line. A hook that fails or runs out of time counts as a conflict left, never as the job's failure.
- **Clean merges cost nothing more.** Only a member whose merge conflicts runs the hooks.
- **A settled member is an ordinary member** (section 5). It is proved, probed, blamed and landed as any other. Its judgement gates are asked again at its prefix, as `../merge-queue.md`, 6 says for any settled conflict.
- **Bounded by one clock** (section 6). The prepare job's deadline grows to the project's hook ceiling, on workers of this build alone. The job runs a hook only when its time and what is still to do both fit.
- **Counted** (section 7). A `settled` event tells which conflicts were settled in the stack, so dev's landing history can count them.
- **What it may save** (section 8). The paths were replayed, not the hooks. On that replay, 63 of the 375 conflicts with main between 11-17 and 12-01 (17%) had only paths the hook with the image rule knows. Today's hook knows the paths of 7.

## 2. The line today

From the history of dev.fabrig.ai's landings (`settle-while-stacking.notes.md`, sections 1 and 2):

- **Prepare jobs conflict about as often as they combine.** For members of main's train, prepare jobs ended done 842 times and in conflict 732 times. 417 members left with a conflict with the branch, and 96 with an earlier member.
- **A conflict costs a loop.** The member leaves and the train goes on without it. Its change's merge job runs the hook: 61 ended done and 383 left files for an agent. Its resolution follows, and then the change is ready again. That took p50 6 minutes and p90 56 minutes, after which the change waited for a later round.
- **A golden one-process file is in 38% of the conflicts:** 144 of the 375 replayed, 140 under `temper/tests/one-process/golden/settled/` and 4 under `settled-current/`. In 56 of them, every other path in conflict was one that today's hook knows.
- **The written image moved on 11-30.** The test now writes `temper/tests/one-process/golden/settled-current/` (`temper/tests/one-process/tests/suite/upgrade.rs`), and `settled/` is the image the upgrade replay keeps and reads. Goals rewrite `settled-current/` as they rewrote `settled/`: main's commits of 12-01 "Regenerate the current settled upgrade image" do.
- **The focused suite has left the one-process world out** since 12-01 (`.config/nextest.toml`, `profile.default`). Its `worlds-temper` profile runs that world.

## 3. fabrig's hook rebuilds the image

- **Its rule knows one directory:** the one the image's test writes, today `temper/tests/one-process/golden/settled-current/`, and every path below it. Its generator is that test, selected through the profile that runs its world, and the rule requires that exactly one test ran:

  ```
  TEMPER_TEST_UPGRADE_IMAGE=1 cargo nextest run --profile worlds-temper -p temper-one-process-world --test suite -E 'test(=upgrade::the_settled_image_matches_the_story)'
  ```

  The directory's README gives the same command without the profile, which selects nothing under the default filter. W1 corrects it.
- **The rule runs last, and alone.** Once the hook's other rules have run, it runs only if every path still unmerged is in the image's directory. A rename into or out of the directory is left to the resolution. The test builds the merged tree, and a file left marked anywhere else would break that build.
- **Its environment** is the hook's (`../../protocol/tooling.md`, section 2), with `TEMPER_INTERNAL_BUNDLE=none` and `SKEIN_CODEGEN_WRITE=1`, as for the recording rule, and a locked build. A toolchain, `cargo nextest` or a dependency the worker doesn't give means a declined settlement: the image is left, and nothing fails.
- **The directory is replaced whole.** The test writes the image from the merged tree's story. The rule then stages the directory as the test left it, with its additions, changes and removals (`git add -A -- DIR`). The image is the test's output at that tree, so it is right by construction. The world's suite checks its bytes wherever that suite runs.
- **On any failure, nothing is lost.** That covers the test failing, its run selecting no test, the rule's timer running out, or a text file of the directory still holding a conflict marker. The rule stops every process it started, including nextest's tests, which run in groups of their own. It then puts the directory back from the index, which it has not touched yet: each conflicted file with its markers (`git checkout -m`), each clean file as staged, and nothing the test added. Finally the hook exits 3. The rule's timer is kept short of the hook's time (`../../protocol/hooks.md`, 2.3), so the hook is never killed in the middle of a restore.
- **Its time:** the hook's `[merge]` table in `.temper/hooks/config.toml` (`../../protocol/hooks.md`, 2.3), sized for a cold build of `temper-one-process-world` and one run of its test, within the project's ceiling. W1 measures it and sets it.
- **The kept images are left alone.** Neither this rule nor today's test writes `settled/` or `dev/`, and a conflict there is left to the resolution. What their readers and replacement are is `../../protocol/floor.md`'s.
- **Wherever the hook runs,** this rule runs with it: in a resolution's merge job, a catch-up's or an update's, and in the prepare job (section 4). So it shortens section 2's loop before section 4 is built.
- **Tested** in `tools/merge/test_merge.py`, with a generator standing in for the test, as the recording rule's tests do. The tests cover settling, a run that selects nothing, a failing run, a run past the rule's timer that leaves a child still writing, the restoration in each of those cases, and a rename across the directory. Its paragraph goes in `tools/merge/README.md`.

## 4. The stack runs the hooks

- **Where:** temper's own prepare job (`../../domain/worker/jobs.md`, section 2, kind 1), at a member whose head does not merge cleanly onto the prefix below, whether the conflict is with the branch or with an earlier member. A project's prepare command (`../../domain/landing-prepare.md`, 1.3) settles its own conflicts, as it may today.
- **Its kind first, as today:** a member stacked onto the round's base itself conflicts with the branch. Otherwise the job merges its head onto the round's base, `main` in the request, from a clean checkout, and a conflict there is with the branch. That merge runs no hook, and its files, or else the stack merge's, are the conflict's files, kept whatever the hooks do next.
- **How: as its change's merge job would merge it** (`../../domain/worker/jobs.md`, section 2, kind 3; `../../protocol/tooling.md`, 4.1 and 4.3). From a clean checkout of the member's head:
  1. Where the head holds `pre-merge`, the worker fetches the trees it reads and runs it. Valid trees it gives are what the merge is made from. One that fails, is invalid or runs out of time gives nothing, and the merge is made as without it.
  2. The prefix below is merged in, not committed.
  3. Where nothing is left in conflict, as a valid `pre-merge` can make it, the member is settled.
  4. Otherwise `.temper/hooks/merge`, found in the merge in progress, runs with `{"version": 1, "head": HEAD, "base": PREFIX}`: HEAD the member's head, PREFIX the prefix below.

  This is a resolution's orientation: the member is stage 2 and the prefix, the incoming commit, is stage 3. Each rule settles a file as it does at that change's own merge. The journeys' rule takes the incoming commit's copy, and the baseline rule declines an incoming-only `# Raised:` line (`tools/merge/README.md`).
- **Settled** (exit 0, or nothing left after `pre-merge`): the job takes the tree the hooks staged in the index, checked as a merge job's delivery is: no file unmerged and none still marked (`../../protocol/tooling.md`, 4.1). It takes nothing else of the work tree, and commits that tree as the member's prefix by its `combine` (`../../domain/landing-prepare.md`, 1.2). Under `merge` the commit has two parents, the prefix below first and the member's head second, and the member's `message`. Under `squash` it has one parent, the prefix below, and its trailers. A member that brings its upstream's commits is merged, as ever. The next member is merged onto that prefix.
- **Left, none or failed:** where `merge` exits 3, isn't there (`../../protocol/hooks.md`, 4.2), fails, runs past its time, or isn't reached in time (section 6), the job abandons that merge and checks out the prefix below again, clean. It skips the member as today, its result naming the conflict, its kind, its files and why the hooks left it, and it goes on with the next member. Whole-unit and dependency departures follow as `../../domain/landing.md`, 4.3 says. A hook never fails the prepare job. A merge job's own failure and retries keep their meaning (`../../protocol/tooling.md`, 4.1).
- **Only on a conflict.** A clean merge is made as today and runs no hook, so a round with no conflict costs no more than today.
- **Under `queue`** nothing changes: a change's own merge job already runs the hooks (`../../domain/forge/change/repairs-resolutions.md`, 1).

## 5. The round with a settled member

- **It stays** at its place in the round. Its prefix is pushed, keyed by its tree (`../../domain/landing-proof.md`, 1.1) and proved at the top with the others.
- **Judgement gates:** a `clean` verdict doesn't carry over a settled conflict. It is asked again at the member's prefix, and the landing waits for it there (`../merge-queue.md`, 6; `../../domain/landing.md`, section 3). The landing may recover a prefix without the job's report (`../../domain/landing-prepare.md`, 1.2, *Lost or partial*). Such a prefix can't show that it merged clean, so it counts as settled: its `clean` verdicts are asked again. The settlement is kept with the round's retained report, so a restart keeps it too.
- **In a search,** a settled prefix is a prefix like any other. A red the settlement made shows at its boundary and blames its unit, whose repair is told which files were settled at that prefix (`../../domain/landing-search.md`, 4 and 7).
- **A rebuilt prefix** runs the hooks again if it conflicts again (`../../domain/landing-prepare.md`, 1.1).
- **Members left by a conflict** go on as today (`../../domain/landing.md`, section 3, *Resolving*). A conflict with the branch goes to their change's merge job and then its resolution; one with an earlier member alone waits, first in line.

## 6. One clock

- **The prepare job's deadline** is the longer of kind 1's 10 minutes and the project's hook ceiling, `hook_timeout_max_seconds` (`../../domain/landing-settings.md`, 1.1), as a merge job's deadline is that ceiling (`../../protocol/hooks.md`, 2.3). The engine's declaration of kind 1, the worker's admission, placement and the check `turn` makes of its engine's limits (`../../protocol/configuration/engine.md`, *Prepare under `turn`*) change together.
- **Mixed builds:** the engine gives the longer deadline and the hooks only to a worker that agreed this build's terms, as it sends `find` only to a worker that keeps it (`../../protocol/wires.md`, 8). A worker of the build before runs the prepare as today, in 10 minutes, with no hook.
- **One clock for the attempt.** The job runs a hook only where what is left of its deadline covers that hook's time and the stacking and pushes still to come, by a margin its goal sets. Otherwise it skips the member as left, its reason `deadline`, and runs no more hooks in that attempt. Each hook's own time is its `config.toml` table, cut at the ceiling (`../../protocol/hooks.md`, 2.3).
- **A retry** takes the prefixes found pushed and runs the hooks for the members above them, as `../../domain/landing-prepare.md`, 1.2 retries any prepare. Its clock starts again.
- **The train waits on it.** While the job runs a hook, the train is held, where today the member would leave and the train go on. One settlement costs one build and one test run. It saves the member's loop (section 2) and its wait for a later round, and, in a batch, the stack above it being made again. The figure after landing compares the two (section 8).
- **Its result,** within kind 1's 4,096 bytes: each settled member's `combined` entry gains `settled`, with `count`, the exact number of files settled (`pre-merge` included), and `files`, a sample cut to fit, marked `"cut": true` when cut. Each conflict gains `left`, the reason the hooks left it: `left` (`merge` exit 3), `none`, `failed`, `time` or `deadline`.

## 7. Seen

- **History:** a `settled` event per settled member, written once as the landing takes its prefix, keyed to its round and attempt, with the conflict's kind (`with`) and `files`, the settled count (`../../domain/landing-history.md`, 2.2). A member left writes its `conflict` and `departed` as today, the reason the hooks left it added to `conflict`. So the landing history counts conflicts settled in the stack apart from those left for a resolution.
- **`landing show`** and the repair brief: a settled member's line says so, with its count and its sample.
- **Upgrades** (`../../protocol/hooks.md`, 5): the result's new members and the event's new kind follow the store's and the wire's layouts, as any added field does (`../../protocol/store.md`, section 2). A result without them, from a worker of the build before, reads as "none settled".

## 8. What it may save, and its figure after landing

- **An estimate from paths alone.** Each conflict with main from 11-17 to 12-01 was replayed against its round's base, without the hooks, the preceding prefix or the rule's conditions (`settle-while-stacking.notes.md`, section 2). In 63 of 375 (17%), every path in conflict was one the hook with the image rule knows, counting the golden directory the test wrote then. Today's hook knows the paths of 7 (2%). In 88 more, the image is among other files the hook doesn't know, so those still go to an agent.
- **The figure after landing,** read over a week of dev.fabrig.ai's landings once W2 runs there, against the notes' section 2:
  - conflicts settled in the stack (`settled`);
  - merge jobs that settle an image conflict, which shows whether a merge job's environment can build the world;
  - conflicts left for an agent's resolution;
  - prepare jobs' time with a hook and without one;
  - from ready to landed, p50 and p90, and the share of it spent resolving.

## 9. Later

- **A reservation on repeated conflicts.** It was replayed on the same history: a change that conflicted keeps the paths it conflicted on until it lands, at most 30 minutes, and no unit touching them lands ahead of it. With the image settled by the hook, that would have spared 37 of 112 repeated conflicts, but it would have held back 149 landings that touched those paths. Those would then have conflicted with it in turn (`settle-while-stacking.notes.md`, section 3). Most of what it does is choose who resolves, not resolve less. Its case is fairness: 43 changes resolved three times or more and took 5 hours on average to land. It is left for when that tail matters more than the wait it adds.
- **The status documents,** alone in 13% of conflicts: the user, 2026-12-01, will see whether they can be kept differently.
- **A check against the round's base before the train.** Test CI is dispatch-only and first runs at a round's top (`../../domain/landing.md`, section 3). About a quarter of tries at the top were red, for causes the notes didn't establish.
- **Two images merged clean.** Two sides that change different files of the image's directory merge without a conflict into a tree its test fails, and the hooks run only on a conflict. A `pre-merge` rule could merge the directory as one file. It is left until it shows as reds.

## 10. Open questions

None.
