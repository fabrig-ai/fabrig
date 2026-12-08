# The process tier

`bin/temper-box/tests/process.rs`, after jig's reference binary's (jig's
`protocol/service-testing.md`, section 1): temper as it ships, as processes.

## 1. Scope and focused coverage

- **Only what processes show** (skein/docs/foundation/testing-strategy.md, 2.9; the user,
  10-23, for every story): a path through `main` (its arguments,
  configuration, startup checks, printed lines, exit statuses and
  signals), or an integration point only processes have: real git, the
  owned Forgejo and its runner, the binary killed and started again
  (what a restart keeps is `tiers.md`, 1.5's), the cluster's processes. A behaviour
  a lower tier shows is tested there and not again here: a finding met
  here is reproduced in the lowest tier that shows it
  (skein/docs/foundation/testing-strategy.md, 9), and a story is added here only where its
  Musts depend on processes. A variant grows an existing story, never a
  copy of its setup.

- **One printed link, counted.** A story that holds a box to one sign-in
  link counts the lines of its stdout and never compares their bytes, which
  would write the link's secret into the log. Each line must be a complete
  link ending in a line feed; any other or unfinished line fails too.
  The count is a check that returns its finding (`scenarios.md`, 1.2),
  which carries the box's stderr with every line holding `secret=`
  filtered out, so that a second
  link says why it came; the story fails with it.

- **Focused wiring,** one short test in the ordinary `suite` binary:
  a shipped `temper-box serve` on a scratch configuration signs in a native
  client, answers one chat through the fake model, drains, and exits 0.
  It does not replay a whole first-run, welcome, settings or account story.
  The shared harness's 22 step checks are registered only by this binary.

- **The native person's first project** (`testing/temper-box-kit/src/person.rs`):
  with no project, the person makes "Project 1" through the switcher's
  form and takes it as chosen once the native client's applied address
  (`../client/README.md`, 2, `NativeClient::address`) is the creation's
  own `Home` (`../client/view-navigation.md`, 1, *A new project*), never when the
  project's button appears in the tree, so its script never navigates
  while that opening is armed. On a later start a kept project's button
  is the choice, as before. A support test in the `suite` binary holds the
  script blocked until that `Home` is applied.

- **Lower worlds own the behaviours.** Settings proposals and placed
  holds are jig's core and temper's client-tool tests; two parked tasks
  keeping revision R until the owner's advance is `tests/system`'s
  `running_revision`. Held reviewers' readable budget and owner holds
  survive cold restart in the engine domain's `reviews::retier` table;
  the pre-call reviewer has attempt zero before and after that restart.
  Producer failure and the chat's explanation are `producer_failure`'s;
  task-exhaustion review holds are `reviews`'s. Long questions and closed
  conversations use the client world's cut-question and open-chat stories,
  with the whole goal question and landing in the real-loop fuzzy twin.
  File moves, interrupted writes and lost replies use the CLI machine
  world's `moves` tests; HTTP routes, listener refusal and handover-file
  bounds use the service and host's step tests. The `temper-box` package has
  no QA binary or QA-named test group.
- **A story's chat is in its own copy** (`../draft/ways-only.md`, 7): it
  is started with `chat start` and no template, and a story that needs a
  change has its scripted chat offer the stock way `change` and the
  person accept it (`task show CHAT --until offered`, then `task accept`),
  the change's build and review agents scripted as its producer and
  reviewer were; a story with no home repository in its project adopts
  one first, or talks with Ask temper's chat where it would otherwise
  need a forge of its own. No story starts a chat of a template.

## 2. Owned setup and process stories

- **Account transfer interrupted by a signal,** one short process story:
  import an account on a fake issuer, interrupt an export while its write
  is pending, stop and restart the binary, and read it usable. It needs
  the OS signal and real binary restart, so remains in this profile;
  the restore and file-handshake decisions are the lower worlds'. It
  needs no Forgejo, change, CI or reviewer.

- **Owned variants share their setup.** The owned turn landing's
  cancelled run contains its restart while proving. The owned
  welcome includes program login and key admission. One setup-cut story
  kills the box once the set up's Forgejo runs, then restarts across its
  removal cut, on one scratch and cache; the cuts at each step are the
  box host's simulated tests (`../protocol/setup/testing.md`, 1 and 4).
  The slot-host story still belongs here: its loop starts the shipped
  owned-slot subprocess and real Forgejo. Its referee polls the marker
  promptly instead of waiting for the fixture shell's 30-second sleep.
  The plan's model face stays a story of its own, ending at its chat's
  reply (*The plan's model face, offline*, below).

- **One real owned-Forgejo landing** (skein/docs/foundation/testing-strategy.md, 2.9 and 9):
  the first owned repository's story (below). A story that walked
  another landing, a playground's copy or a repeated command path to
  reach its assertions is gone or shortened to its boundary, and the
  lower test holding each of its assertions is named beside it in
  `../../development/slow-tests-moves-2026-11-23-temper-forgejo.md`;
  a finding there is reproduced in that holder, not by a story here.

- **The cluster's, restore's, checkpoint's and start-over's native
  ends** (`../draft/slow-tests-down.md`, 6): these stories keep the
  kill, the stop and the exit of a process, the copied place's launch,
  the commands' dispatch and one start on a restored generation. Their
  loss, retry, fencing, gate, landing and store checks, and the
  mid-turn crash, drain and restart combinations, are the lower worlds'
  and the restart faults' (`restarts.md`), each holder named beside the
  assertion it took in
  `../../development/slow-tests-moves-2026-11-24-temper-cluster.md`.

- **Landing by turn's behaviours are the engine's worlds'**
  (skein/docs/foundation/testing-strategy.md, 1 and 2.9; the user's
  request of 2026-11-15): what a landing does, forming, batches,
  stacking, proof and its keys, narrowing, leaving, repairs and
  resolutions, restarts in each phase, settings and ceilings, is
  checked in the engine's domain world
  (`tests/engine/domain/tests/suite/forge_routes/`, D below) and its
  forge world (`tests/engine/forge/tests/suite/`, F below), on the fake
  forge, with faults and tiny limits (`../domain/landing.md`, 16). This
  tier keeps two restarts of the cluster's processes on the fake forge
  for what processes show, and two stories on the owned Forgejo, run by
  choice, for what only a real Forgejo shows (both below). The sixteen stories it held on the owned Forgejo
  are gone, each once its behaviour had a scenario below it, and live
  here now (a module marked new is this re-layering's, a scenario of
  its own):

  | Former story | What it checked | Where it lives |
  |---|---|---|
  | `a_turn_landing_is_found_after_a_runner_cancellation_and_restarts` | restarts in preparing, proving and turn; a run cancelled outside temper dispatched afresh, its key and candidate kept, never repaired; a candidate on a main moved before forming | F `landing_batches.rs`, `batches_restart_preparing_proving_turn_recording_and_ended_without_repeating_writes`; F `landing.rs`, `a_restart_finds_the_dispatched_run_without_dispatching_again`; F `landing_cancelled.rs`, `a_persons_cancellation_dispatches_afresh_and_restart_finds_that_run` and `cancellations_past_the_gate_retry_bound_hold_without_repair`; the owned runner's cancellation, trimmed, by choice (below) |
  | `an_engine_restarts_in_each_turn_landing_phase` | the engine restarted in preparing, proving and turn, the worker's prepare job living on | D `landing_restarts.rs`, `an_engine_restarts_in_each_turn_landing_phase`; D `landing_trains.rs`, `drill_14_a_dependency_across_goal_and_main_trains_survives_restart`; the engine killed as a process, the cluster's first restart (below) |
  | `an_engine_and_worker_restart_during_delivery_beside_proof` | a producer's saved delivery across its worker's loss and an engine restart, beside a proving landing | D `landing_delivery_restart.rs`, `a_saved_delivery_survives_worker_loss_and_engine_restart_beside_proof`; the worker restarted as a process, the cluster's second restart (below) |
  | `four_goals_land_together_after_loading_batch_four` | `batch` raised to 4 at a restart; four goals' changes in one landing, one run, one fast-forward | D `landing_restarts.rs`, `four_goals_land_together_after_loading_batch_four` |
  | `a_breaking_third_goal_is_narrowed_and_repaired_in_batch_four` | four units, the third red: narrowed, the rest landed, the third repaired and landed later | F `landing_red_four.rs`, `a_red_third_of_four_is_narrowed_across_restart_and_its_repair_lands_later`; F `train_drills.rs`, `drill_18_five_units_with_the_third_breaking_probe_two_then_three` |
  | `conflicting_goals_depart_and_resolve_in_batch_four` | a member conflicting with an earlier one leaves, the rest land, its resolution lands later | F `landing_batches.rs`, `drill_9_an_earlier_conflict_keeps_first_place_then_resolves_only_against_the_branch`; D `landing_merge_drill.rs`, `drill_16_a_batch_four_conflict_is_settled_by_the_merge_job_without_an_agent` |
  | `a_project_with_its_own_roles_goes_live_by_turn_with_running_stays` | a project with its own roles moved from `queue` to `turn` by one owner revision, running work keeping its settings, across a restart | D `landing_go_live.rs`, `a_project_with_its_own_roles_goes_live_by_turn_with_running_stays`; D `landing_trains.rs`, `drill_15_an_owner_widens_its_own_project_roles_for_template_four_goal_trains` |
  | `a_member_head_moves_during_a_three_goal_batch_proof` | a member's head moved by another hand mid-proof leaves, held as moved; the rest land | F `landing_batches.rs`, `a_middle_head_move_keeps_the_lower_prefix_and_rebuilds_only_above_it`; F `landing_leaving.rs`, `a_head_pushed_by_another_hand_leaves_and_holds_its_change_as_drift` |
  | `a_batch_of_three_lands_by_one_fast_forward` | three stacked, one run at the top, one fast-forward; a fourth ready meanwhile waits for the next landing | F `landing_batches.rs`, `three_prefixes_land_by_one_top_fast_forward`; F `trains.rs`, `a_formed_batch_is_sealed_against_a_later_ready_change` |
  | `a_red_batch_is_narrowed_before_the_remaining_change_lands` | three, the second red: probes, the first landed, the second repairing, the third in round 2 | F `landing_batches.rs`, `a_red_middle_unit_is_blamed_the_green_prefix_lands_and_the_suffix_stacks_again` and `each_probe_tells_every_prefixed_member_once_and_blame_tells_its_red_and_green`; the owned runner's probes and a merged pull's head, trimmed, by choice (below) |
  | `a_copied_projects_red_member_repairs_and_lands_later` | a project on a copy of the stock's policy, without the branch-delete grant: a red member leaves, its repair lands later | D `landing_copied.rs`, `a_copied_projects_red_member_repairs_and_lands_later`; D `landing.rs`, `a_red_only_member_frees_its_round_branch_without_a_delete_grant` |
  | `a_deployment_sized_repository_root_lands_by_turn` | a root of a deployment's size, on the shipped capacities | D `landing_copied.rs`, `a_deployment_sized_repository_root_lands_by_turn` |
  | `two_conflicting_changes_resolve_and_land_by_turn` | a change conflicting with main after another landed resolves and lands later | F `landing_rounds.rs`, `a_conflict_closes_the_round_and_resolves_then_lands_in_a_later_landing`; D `landing.rs`, `the_prepare_jobs_conflict_result_ends_the_round_and_asks_for_resolution` |
  | `a_goal_delivering_mid_proof_leaves_and_lands_its_new_head` | a goal's landing into main left when a delivery into the goal's branch moves its head mid-proof; its new head lands under a new key | D `landing_goal_midproof.rs`, `a_goal_delivering_mid_proof_leaves_and_lands_its_new_head`; F `landing_proofs.rs`, `leaving_mid_proof_supersedes_the_open_interval_once` |
  | `a_goal_delivering_mid_proof_takes_a_departed_landings_shared_run` | the same, the delivery in an ignored path: the successor's key the departed one's, its run shared | D `landing_goal_midproof.rs`, `a_goal_delivering_mid_proof_takes_a_departed_landings_shared_run`; F `landing_proofs.rs`, `a_departed_landings_run_proves_a_successor_with_the_same_key` |
  | `a_batch_of_four_narrows_its_breaking_member_with_deployment_limits` | four, the second red, on the shipped capacities and a copied policy: narrowed, the rest landed in round 2 | D `landing_copied.rs`, `a_batch_of_four_narrows_its_breaking_member_with_deployment_limits` |

## 3. Cluster restarts and real landings

- **The cluster's restarts on the fake forge,** two stories of
  `bin/temper-box/tests/cluster_turn/mod.rs` (in `temper-box::process`), on the cluster's processes
  (`testing/temper-box-kit/src/cluster.rs`; the cluster, below): the
  deployment's binaries (`Cluster::deployment_binaries`), the engine
  alone, one worker alone and its agents, each a process started by its
  own `main`, on `temper-box fake forge` and `temper-box fake llm`, the
  box's fake backends, and the fake git program. They share one setup,
  never a copy of it, and land nothing: a landing across a restart is
  the engine's worlds' (the table above) and the restart faults'
  (`restarts.md`, 4 and 5):
  - `an_engine_killed_is_started_again_on_its_directories_and_its_worker_links_again`: a chat
    answered on the worker; the engine killed (`Members::kill`), ending
    by signal 9, and, once it has ended, started again on its
    directories (`Members::restart`); it opens, the worker prints
    `linked` again, and the chat's committed turn reads as before;
  - `a_worker_restarted_mid_delivery_links_again_on_its_directories`: a change's producer, scripted
    through the fake model, writes a line and saves, then writes a
    second and delivers; the worker's git program, a wrapper of the
    fake git that the story writes, holds the delivery's push until the
    story lets it go; once the push is held, the worker is stopped
    alone (`Members::stop_one`), the push let go, and the worker drains
    and exits 0; started again on its directories, it prints `linked`
    again and is the engine's w1, and the change's one pull request on
    the fake forge holds both lines at its head.

  Each is within the tier's 60 CPU s (`tools/tiers/budgets.toml`). Their
  referee is the cluster's: what the engine records, read through ctl,
  the fake forge's state through its API, and no process of the cluster
  outliving it. Like the cluster's stories, they need delegated cgroups.

- **Landing by turn on a real Forgejo, by choice:** two of the owned
  turn landing's former stories, trimmed to what only a real Forgejo
  and its runner show, each `#[ignore = "real Forgejo by choice: ...;
  run by name with --run-ignored only"]`, its reason naming what it
  shows, as the live suite's name theirs (`live-tier.md`), run by name
  with `--run-ignored only` and in no budgeted run:
  - `a_turn_landing_is_found_after_a_runner_cancellation_and_restarts`:
    one change into main; its gate's dispatch-only run on the owned
    runner held, then cancelled through Forgejo's API; a fresh dispatch
    at the same candidate, triggered by temper as `workflow_dispatch`;
    one restart while it is held, which finds it; let go, the landing
    lands: two runs of the gate at the candidate, both dispatched by
    temper; the status `temper/gate/<name>` passed, its words and link
    the receipt's; the round's pull request merged at the candidate;
    the member's pull request read merged at its prefix, its head kept,
    as Forgejo's detection marks it once the turn has moved main;
  - `a_red_batch_is_narrowed_before_the_remaining_change_lands`: three
    changes into main in one landing, the second's file making a case of
    the gate's `check.sh` fail, the gate reporting its failed ids as
    `lines` and its workflow declaring `temper_tests`, so the search is
    by test (`../domain/landing-search-by-test.md`); the top's and the
    probes' runs dispatch-only runs on the owned runner, the probes'
    given that case alone; nothing landed on a probe: the first and the
    third landed together in the next round, proved whole at its top by
    a fast-forward of its pull request, read at the proved head once its
    branch is gone, by its branch or `refs/pull/N/head` as Forgejo keeps
    a merged pull's head, its body naming the search by test; each
    landed member's pull request read merged at its prefix once
    Forgejo's detection marks it; four runs in all.

  Their setup is the owned turn landing's
  (`testing/temper-box-kit/src/turn_restart.rs`), the gate's run held
  by `forgejo::JobBarrier`; they need `TEMPER_TEST_FORGEJO` and
  `TEMPER_TEST_FORGEJO_RUNNER`, as every owned-Forgejo story does.
- **A run's reach** (`../domain/worker/reach.md`; `../draft/confinement.md`,
  8.4), on the cluster's processes, its worker confined by its
  `[reach]`, a run on smith's fake program whose `Bash` commands, run for
  real, try another run's workspace, the worker's git directory, its
  configuration and a signal to the worker, each refused; in its
  workspace a small Cargo build, a commit and the run's own git work.
  Linux's alone.

## 4. Playground, setup and box lifetime

- **The playground and the set up, in and out,** each a story of its
  own (../protocol/setup/testing.md, 4): a first run into the playground and
  out by its reset, the store then read empty and the welcome at its
  Forge step; a reset the box's death cut, ended whole at the next
  start; a set up killed at each of its steps, found unfinished and
  started over, Forgejo's binaries taken from the cache; and GitHub
  gone on after a restart, on `temper box --fake-backends`' fake
  GitHub. They need the box's processes and their deaths, so they stay
  in this profile.

- **The box's lifetime with its steps running,** two stories of their own
  (../protocol/setup/testing.md, 4): a hangup stopping a box whose playground
  steps run, nothing left, its log's last line `Stopped`, and the same
  configuration binding again; and, on Linux, a box killed taking those
  steps with it. They need the box's processes and their deaths, so they
  run in this profile. A box started ignoring hangups asks for no step: it
  is one path through `main`, and stays in the `suite` binary with the
  other paths of a box's first run
  (`bin/temper-box/tests/suite/box_listeners.rs`).

- **A test process killed,** a story of its own on Linux
  (`fixture-lifetime.md`, 4): its box with `--fake-backends`, the box's
  steps and the fixtures it started directly ending with it. It needs a
  process killed with no cleanup, so it runs in this profile.

## 5. Restarts on a new build

- **A box at its place restarted with a newer build**
  (`../protocol/setup/box.md`, 1, and `../protocol/setup/box-backends.md`, 1; `../draft/archive/landed-qa.md`, 10 and
  11), one story on `temper box --fake-backends` on its fake backends
  alone, as a QA place runs it: the box started from a `bin/` of its
  own, holding copies of `temper-box` and `fake-claude` and a bundle's
  directory; its fake Forgejo elsewhere connected through ctl as its
  admin, with `--first work/hello` and the box's fake git as its git
  program, the values read from the box's opening lines as a drive
  session's ctl lines take them (`../client/drive.md`, 3.4); on
  `work/hello`, through the fake Forgejo's API as the person, a branch
  whose head holds `.fake-forge/ci` reading `fail`, and a pull request
  from it, whose head's `check` fails; a task made; the box stopped,
  exit 0, nothing left; each file of `bin/` replaced by a new copy, the
  bundle's page given a mark; the box started again on the same
  directories. ctl signs in with its new link and reads the forge, the
  repository, the project and the task as they were; the fake Forgejo's
  API reads the repository, the pull request, its number and head, and
  that head's failed `check` as they were; every process of the box's
  tree, read once the link is printed and again while a run started
  after the restart is live, runs a file of the new `bin/`, by device
  and inode, or, an agent, the worker's pin of the new `temper-box`
  (`../protocol/setup/box.md`, 1; `../domain/worker/agent-processes.md`, 1): a
  file in the worker's `agent/`, its bytes the new `temper-box`'s, and
  not the file the first start pinned, by device and inode; none an old
  or a deleted file, and none a Forgejo or a runner. A process that has
  exited between the tree's read and its executable's read is no longer
  of the tree and is not judged; one the story waits for, the box,
  serve, the agent and the adapter, must be read alive. The served page
  holds the mark. It needs the binaries' files
  and the processes, so it is this profile's.

- **A deployment at its place restarted with a newer build**
  (`a_stopped_deployment_restored_at_its_place_uses_new_files`;
  `qa/deployment.md`; `../draft/archive/landed-qa.md`, 10 and 11), one story,
  as a QA place of the deployment's kind runs it: a place directory of
  the story's own, its `bin/` holding copies of `temper-box`,
  `fake-claude`, `temper`, `temper-client-journeys`, `temper-engine`,
  `temper-worker` and `temper-agent`, a fixture bundle as its
  `bundle/`, which every walk and session there is given as `--bundle`
  (`qa/deployment.md`, 2), and nine free ports; the
  catalogue's `turn-landing` walked there from a fresh place by the
  copied `temper-client-journeys recipe walk` (`../client/recipe.md`,
  5.1; `qa/setups.md`, 5), its engine, worker and agent started from the
  setup's `config/` at those ports on the fake Forgejo and the fake
  model, ctl signed in from a file, and the walk's `deployment patch`
  restarting them; the walk ending with every process stopped, exit 0,
  nothing left; the scratch directory's `config/` and `data/` archived
  and removed, then unpacked again, as a place restores a copy
  (`qa/places.md`, 4); each file of `bin/` replaced by a new copy; then
  one start of the restored deployment from that copy, a ctl drive
  session (`--ctl --deployment`) with no Chromium. One ctl read finds
  project 1 and its home, the recipe's `work/hello`, as they were; every process of the deployment, read once ctl has
  signed in, runs a file of the new `bin/`, by device and inode, none an
  old or deleted file, and none a Forgejo or a runner; no stdout or log
  of the story holds the sign-in link. What the restored store holds,
  its settings, landings and forge's runs, and an older layout opened
  or refused by name below the floor (`../protocol/floor.md`, 4), are
  the one-process world's and the forge's worlds'
  (`../../development/slow-tests-moves-2026-11-24-temper-cluster.md`,
  3). It needs the binaries' files, the processes and their stops, so
  it is this profile's.

- **The upgrade's commands,** through the real binary and its production
  owner sets: `temper-box versions`' levels and version lines;
  `temper-box upgrade --check` over a stopped deployment's copy,
  reporting the registry commit, jobs and restores and whether workers
  may stay, with the source unchanged; `temper-box upgrade --back`
  refused with no previous generation, in its words; and a start's
  exit and words when the store refuses. The one-process world's
  registry-and-job fixture checks a pending upgrade, a failed start
  before the wires' commit and going back (`tiers.md`, 1.5). A drill
  with two released builds and an owned Forgejo's migration needs
  that pair of builds (`../draft/upgrades.md`, section 13).

## 6. Services and dependencies

- **What runs:**
  - the real `temper-box` binary: `temper-box forge prepare`, `temper-box forge run`
    for Forgejo and for its runner, then `temper-box serve`, on a scratch
    directory, with a configuration the test writes from the owned
    example (../protocol/setup/init.md, 4);
  - skein's fake LLM peer, a process of its own on loopback, over TLS
    with a test root the agent's configuration trusts, scripted for the
    stories, accepting a key the test makes; the owned example's LLM
    providers' endpoints are written at its address, and Claude Code's
    path at smith's fake `claude` (`fakes.md`, 1);
  - an owned Forgejo and its runner (below);
  - real git, the machine's, at the absolute path configuration gives it
    (../protocol/configuration/worker.md, section 1; ../protocol/git.md,
    section 3);
  - the person: skein's fake person in front of temper's client, over
    jig's native transport (../client/README.md, section 2); and, in a
    test of its own, `temper-box open` itself with stdin and stdout piped
    (../client/line.md and ../client/testing.md).
- **Its Forgejo is owned,** provisioned by the setup's commands
  (../protocol/setup/testing.md, 4): the configuration's one forge is owned
  (../protocol/setup/init.md), its binaries those `TEMPER_TEST_FORGEJO` and
  `TEMPER_TEST_FORGEJO_RUNNER` name, which the commands check against temper's
  pins (../protocol/setup/owned.md, 1); its address, the clients' listener and
  the webhooks' listener are loopback addresses of the test's own. The
  test runs the commands itself, in the order `temper box` would
  (../protocol/setup/box.md, 1), refuses to run without either variable, naming
  it, and stops every process it started after. At `temper-box serve`'s start
  the setup host's `Reconcile` plan makes temper's user, its tokens, its id, the org's team and its hook; the test, as the
  person, makes the repository in the setup's org through Forgejo's API,
  with Actions and a workflow whose job runs the repository's check on the
  runner. Never an existing Forgejo.
- **A real Forgejo's deliveries,** one short test on the owned Forgejo
  and its runner, its hook at a receiver of the test's own: a push to
  `main` is delivered as `push`, and the end of the CI job that push
  started as the job's event reconcile's hook asks for, each signed
  with the secret reconcile drew and naming the pushed commit. What
  temper does with a delivery is the protocol-forge world's
  (../protocol/setup/webhooks.md, 1, *Checked*).

## 7. Builds, exits and client stories

- **The build it runs in.** The tier runs the binary its build made,
  with or without its browser (`TEMPER_INTERNAL_BUNDLE`; ../client/web/bundle.md,
  1), and passes in both: where a start with `clients.bundle` `null`
  shows the browser (init's line for no browser, the page at `/`), the
  test expects what the binary holds, as `temper_box_shell::bundle::OWN` says,
  never one build's answer alone.
- **Its endings.** What a crash of every process keeps on disk is the
  one-process world's, which draws a power loss too (`tiers.md`, 1.5);
  a killed serve started again on its directory is this tier's
  (`a_killed_serve_keeps_its_port_and_prints_a_fresh_link`). Every end outside a named crash, cancellation or setup cut, is a deployment's healthy stop
  (skein's `runtime/shell.md`, 12): the test sends `Terminate`, the engine
  drains (`../domain/root-restart.md`, 1.2), the service closes what it started, and the
  binary exits 0 with none of its tree running. A process left at that
  exit is temper's failure, its shutdown's; one left by the crash's kill
  is skein's test kit's (skein's `examples.md`, 6). Neither is relaxed.
- **The terminal,** a second test, on a scratch directory of its own:
  `temper-box open DIRECTORY LINK` with stdin and stdout piped signs in by
  the link `temper-box serve` printed, prints the inbox, adopts a repository
  of the owned Forgejo by commands (the form's fields written with `n words`, then
  Adopt pressed with `n`), and exits 0 on `q` after a drained close. Its
  referee reads the printed pages (the inbox and the adoption's
  outcome) and the exit status.
- **The agents' tools,** `temper ctl` against `temper-box serve`, on a
  scratch directory of their own: ../client/ctl/testing.md, 4. A call cut
  by `SIGINT` or `SIGTERM` sends nothing more, prints nothing more,
  leaves DIRECTORY's kept requests as they are, and exits 130 or 143
  (../client/ctl/command-line.md, 1.2).
- **`temper box`,** a fifth test, on a scratch directory of its own
  (../protocol/setup/testing.md, 4): `temper box` on the owned example prints the
  sign-in link on its stdout; Forgejo killed is restarted by the box, with
  the engine still serving; a stop leaves no process the box started.
- **The first owned repository,** one story on a fresh `temper box`:
  setup makes and adopts `work/hello`; the owner's CSV task pushes a
  change with real git. The owned runner first fails because the release
  note is absent. Its output reaches the repair's brief; the repair adds
  that note, CI passes at the repaired head, and a blocking agent review
  approves that same head before landing. Forgejo's API, read apart
  from temper, gives the pull merged, its head's CI passed and `main`
  at the merge, holding the change's file. A second box finds the same
  task, head and merge without replaying setup or making another task.
  It is the tier's one real owned-Forgejo landing: real git, the owned
  runner, the merge and `main` read back.
  Its fresh admin handover is consumed and revokes an independent older
  admin oracle. No credential is borrowed or printed. The fixture sets
  the stock charters' parking intervals to one millisecond: parking time
  is tested with simulated clocks, not by sleeping through it here.

## 8. Sign-in and test fixtures

- **Forgejo signing in through temper,** a test of its own at the end of
  `bin/temper-box/tests/process.rs`, on `testing/temper-box-kit/src/forgejo_sign_in.rs`
  (../protocol/openid-provider.md, 8): an owned Forgejo prepared by temper's
  commands with no group's file (../protocol/setup/box.md, 4), with 9.4's
  settings in its `app.ini`, beside `temper-box serve` with jig's provider
  and a bundle; the key and the client's secret made by `temper-box
  forge sign-in` in the test's scratch directory, and the temper source
  added by the command it prints. A scripted client with a cookie jar
  signs in to temper by the printed link (the member of Google's
  provider, `tiers.md`, 1.3), opens `/user/oauth2/temper` on Forgejo, follows
  temper's authorization (its `Authorize` sent by jig's codec, as the
  page sends it) back to Forgejo's callback, and Forgejo's API, by its
  admin, then names the member's account by their login, their address
  and its external id, `sub` (`3:sam@example.com`, Google's provider and
  the address), which only Google's provider gives, so the link
  provider's identity cannot pass. The forge is then connected as its
  admin by the handover file, as `temper help server`'s walk does, and
  the page answers with its forge's meta (../protocol/openid-provider.md, 7).
  One test, `an_owned_forgejo_signs_its_people_in_through_temper`, on one
  Forgejo, walks both of temper's sources in turn, its serve started
  again with each source's configuration, since a serve's clients are
  fixed at its start, and once more for the links-only restart: first a
  public source, added by `forge source` twice and kept once, whose
  exchange joins the owner's existing account to its `sub`; then the
  confidential source above, for which the same Forgejo is started again
  once on its database, since a running Forgejo keeps the sources it
  loaded at its start, its secret on no output, the member made,
  the links-only restart (`../draft/dogfood-hacks.md`, 2.8) and the
  admin's connect. The box's one click is a test of its own
  (`a_box_signs_its_person_in_to_its_owned_forgejo_with_one_click`).
  It aims at 2 s, as a world's story
  does (`checks.md`, 1), and takes about 3 s whole: about 2.5 s is the owned
  Forgejo's preparation and start, as every owned-Forgejo story pays,
  and about 0.5 s is temper's part; the confidential leg's restart of
  Forgejo adds about 1 s to that whole; being past its aim, it waits on the
  user's call with these figures. It shares no start: nextest runs each
  test in a process of its own.
- **The throwaway Forgejo** is the one in skein's `testing/fakes/throwaway.md`,
  section 1, never an existing Forgejo: temper's `temper-git-transcripts`
  records real git against it (../protocol/git.md, section 9). temper's
  users give it the binaries `TEMPER_TEST_FORGEJO` and
  `TEMPER_TEST_FORGEJO_RUNNER` name, and refuse to run without
  `TEMPER_TEST_FORGEJO` (and, for a story with CI, `TEMPER_TEST_FORGEJO_RUNNER`),
  naming it.
- **Its referee:** the person's script finishes within its deadline; the
  binary does not exit before the test stops or crashes it, or its
  stderr is shown; a stopped binary exits 0; the forge's state, read
  through Forgejo's API, shows the change; nothing the person saw before
  the crash is lost after it; no process the binary or the test started
  outlives it: none runs at a stopped binary's exit, and none of the
  crashed tree when the binary starts again.
- **Credentials:** none borrowed. The fake LLM peer accepts a key the test
  makes. The person adds it from the client once signed in (`real-loop.md`),
  as the deployment's, and the agents' tools' test with `temper ctl
  account add-key` (../client/ctl/testing.md, 4); it is then kept in jig's
  secrets' store, and no file the configuration names holds an LLM account
  (../protocol/credentials-llm-accounts.md, section 1). The forge's API token, its user
  and the git identity's token are records the setup host's plans write
  in jig's secrets' store, and the admin's token the preparation's
  handover, `admin_token`, which the setup host takes once
  (../protocol/setup/README.md, sections 3 and 5).

## 9. Offline and cluster proofs

- **The plan's model face, offline**
  (`testing/temper-box-kit/src/forge_land.rs`), one test,
  `a_persons_plan_is_connected_and_answers_a_chat_with_its_bearer_on_every_request`:
  the shipped box on its fakes, the fake issuer standing for ChatGPT's
  sign-in and the fake LLM peer, over TLS, for its model. The owner
  signs in by the printed link, reads `me`, connects ChatGPT
  (`account connect 1`, its authorization followed by the fake
  visitor) and reads `account list --until settled`: provider 1, a
  plan, held by the signed-in party, its sign-in source granted and
  usable. A chat on gpt-6.1-terra asks for a reply unique to the run, and
  its turn's text is committed (../domain/agent/charter.md, 5). The
  peer observes the plan's bearer on every request, catalogue reads
  included, each answered; the box stops, exit 0, one link on its
  stdout and nothing of its tree left. No forge: the landing is the
  first owned repository's, and what a restart keeps of the plan, the
  chat and its change is the engine domain's (*What the Forgejo
  stories leave below*). ChatGPT itself is the live tier's
  (`live-tier.md`).
- **The cluster,** its own tests (../protocol/cluster.md, 6), on
  temper's fakes as processes, never on Forgejo:
  `testing/temper-box-kit/fixtures/cluster/`, the process tier's cluster
  fixture (../protocol/cluster.md, 5), read by
  `testing/temper-box-kit/src/cluster.rs`, which starts the fake forge,
  the fake LLM, the engine alone and two workers alone as processes,
  each in a cgroup of its own, awaits their ready lines and stops them
  in reverse. Its stories (../protocol/cluster.md, 6) each end a
  process and read how it ended: a task on each worker, on the
  deployment's binaries; a worker killed mid-run, ending by its signal,
  its link closed; a worker stopped past the engine's silence and
  continued, linking again as the same process; a worker stopped as its
  unit does (`KillMode=mixed`: the termination signal to the worker
  alone, the kill only past the stop timeout its printed stop bound
  gives), with a stray termination signal to its run's agent, while the
  run's LLM answer is held, its turn then committed before the worker
  exits 0 (`../draft/archive/worker-restarts.md`, 9, test 8); a member's
  unexpected end reported once its client settles; and a mixed document
  refused, exit 1. What a loss, a fence, a late or returning worker or a
  drain does to the run is the engine's domain world's, jig's fleet's
  and the restart faults' (`restarts.md`, 6 and 8;
  `../../development/slow-tests-moves-2026-11-24-temper-cluster.md`,
  1 and 2). Each story's referee is the tier's: what the
  engine records, read through the client (the forge's state, from the
  fake forge's API, once
  it joins: ../protocol/cluster.md, 5), and no process of the cluster
  outliving it. The members' verdict is a value, never a panic
  (`scenarios.md`, 1.2): `Members::verdict(&self) -> Result<bool, String>`
  answers `Ok(false)` until every member has stopped, `Ok(true)` once
  they all stopped as asked, and, once they have stopped, `Err` with the
  finding of a member that ended unexpectedly or never became ready, or
  that needed tree cleanup. `Members::passed` is its `Ok(true)` alone.
  Each judge over the members returns that `Err` from its `watch`, so an
  unexpected end is reported after the client and the members have
  settled, and the story that kills a member reads it.
  Without delegated cgroups the cluster's tests fail at
  their start, saying why (`README.md`, section 6). These remain in the process
  profile because SIGKILL/SIGSTOP, parent death, delegated cgroups and
  process exit order are their Musts. The case library's `fakes.md`, 1/`fakes.md`, 3
  placement, `fakes.md`, 4 pace and `fakes.md`, 5 account choices run only in the real-loop
  fuzzy stories (`reference-case.md`).
- **Two drivers' offline proofs** (the user's request `ignored-tiers`,
  2026-11-08). Each test sets up what its script sets up, and the
  script runs the test:
  - *B0's,* `bin/temper-box/tests/proof_live.rs`, one test,
    `rung_b0s_walk_passes_offline_on_its_twin`: its whole walk on its
    twin, the driver the live rung runs (`live-tier.md`). At its last
    read before the account's import the offline face checks the setup:
    the deployment holds no account, the fake model has had no request,
    and the project and its roles are funded at least at the rung's
    figures; at its box's exit nothing of the box's tree is left. These
    checks are the offline face's alone, adding no command to the live
    rung. Real Forgejo, as the stories above.
    - **Agreement belongs to the planner.** On both faces widget offers
      a way to plan without a branch. Accepting it starts a delegate
      beneath the copy that can inspect widget and ask its requester,
      not write or start implementation (`../domain/copies/offers.md`,
      3.2; `../domain/copies/following.md`, 3). The inbox question is on
      that chat **from that delegate**. Throughout the two-minute wait
      only the unchanged planning handoff is allowed: no edit, change
      offer or task, change branch, pull or movement of `main`. The
      person's numbered answer reaches the planner; its report carries
      the agreed request back to the chat. Only then does the chat offer
      `change`, which the person accepts to start implementation.
      Accepting planning does not approve the plan.
  - *The managed GitHub sitting's Ready,*
    `bin/temper-box/tests/live_github_managed.rs`'s `managed_ready_client`:
    the sitting's fake half as `scripts/proof-live-github-managed.sh fake`
    sets it up. That is the fake GitHub with the sitting's accounts and
    its two repositories, the sitting's relay in its fake mode, and the
    engine alone on `testing/temper-box-kit/fixtures/github/engine/temper.toml`.
    Ready, the web client's domain, view and transport run natively, signs in by the
    printed link. Connect makes the App by its manifest and installs it
    on the one repository, and Ready adopts that repository. The
    sitting's driver runs the same test as its client, naming its mode
    in `TEMPER_TEST_MANAGED_CLIENT` and giving the link on stdin. The test
    ends as the driver's fake mode does: the engine and the fake GitHub
    stopped, the relay's scan finds no secret bytes in its log or its
    record. The push, the planted refusals, the cleanup, `fake-wide`'s
    refusal, and the App key, JWT and installation token the driver
    reads for its push and adds to that scan, stay the driver's.

  The profile selects these by name beside the `process` binary
  (`.config/nextest.toml`), so each binary's other tests stay in the
  suites that hold them.

## 10. Running the tier

- **Outside the gate suites:** nextest profile `process-temper`, run
  once the binary and the fake `claude` beside it are built. The 6-minute aim is the starting point for
  the process tier's CPU budget, the user's to set from measurements,
  separate from its wall hard limit. Both follow skein/docs/foundation/testing-strategy.md,
  8.1 and its three-question repair rule: a story moves only if what it
  checks belongs in another tier.

  The suite CPU budget is 540 CPU seconds, the 6-minute aim raised by
  half by the user's word of 11-08, for now, to be revisited; its wall
  hard limit belongs to `tools/tiers/budgets.toml`. Harness waits use
  `Patience` or skein-world's `Deadline`; product `ctl --timeout` is not
  their bound. Starved waits pass with their figures after cleanup
  (skein/docs/foundation/testing-strategy.md, 2.10). The owned preparation command watches its
  child with a deadline; the ctl referee reports overdue work to the
  world's starvation judge.

- **Three at a time:** the profile runs three tests at once, a story being
  one thread and one loop as ever, and the tier's budgets stand. A story
  shares its machine. A listener it holds from its bind to its last use
  may be on the kernel's port. A port it lets go of and listens on again,
  as a retained deployment's across a stop, is `temper_fixtures::ports`'
  (`support::free_addresses`, `support::own_listener_files`), and a fake
  box's are the story's too, through `TEMPER_INTERNAL_FAKE_BOX_PORTS`
  (`../protocol/setup/box-backends.md`, 1). Such a port is:
  - **below the kernel's ephemeral range,** as
    `/proc/sys/net/ipv4/ip_local_port_range` reads, so that no outgoing
    socket and no bind of port 0 lands on it while nothing listens there;
  - **in a block its process holds,** by a listener on the block's first
    port from its first draw until it ends, so that no other test process
    on the machine draws it, of any run, tier or checkout, and an ended
    process's blocks are free at once, however it ended.

  The chooser starts at port 10000 and claims blocks of 64, keeping the
  first port's listener for the process's life. It skips occupied ports
  and those its caller excludes, and never hands out a port twice. Fewer
  than two blocks below the ephemeral range, or no free block, fails
  with the range named. The callback port 1455 remains outside these
  blocks and keeps its named test group.

  A story that can't share one runs in a named nextest test group, as
  `temper-real-loop` does, the reason beside the group.

## 11. The fake-box walks

- **The fake box keeps two walks** (the user, 2026-11-01): fake-based
  coverage on `temper box --fake-backends` is one short path through
  `main` on its fakes, not a story per feature
  (`bin/temper-box/tests/fake_backends/walk`):
  - `here_key::forgejo_here_and_a_key_reach_a_first_chat_on_the_fake_box`,
    the owned welcome walk (`tiers.md`, section 1, above), the one short end-to-end
    test;
  - `sign_in::a_chatgpt_browser_tab_on_the_fake_box_leaves_ready_able_to_create`,
    the plan's path: the box starts the fake issuer as a process, and the
    `--fake-backends` journeys stand on it.

  What any other walk checked is the world's that owns it, by what it
  checks, never by its cost (skein/docs/foundation/testing-strategy.md, 8.1), and none is the
  browser tier's (`../client/web/testing.md`). A walk's quiet wait,
  a sitting, a poll or a hold, is the lower world's clock there, never a
  wait. Each story below is the walk's lower version, keeping what the
  walk proved with that world's real parts; a keep a world can't hold
  without a stub stays on the box with its reason in the status:
  - **Home's brief on a person's plan,** in the joint world (`checks.md`, 3),
    `tests/client`'s `suite::status::a_plans_project_has_its_brief_on_a_return_past_the_sitting`:
    the person's ChatGPT plan is the only account and no deployment key
    is kept; Home before a landing and within the sitting after it shows
    no brief; past the sitting, the status run the plan pays for is
    admitted and its brief shown; the plan is usable after. It runs on
    the stock's budgets, the person's pool in the project funding the
    brief as their own work (`../domain/forge/status-agent.md`, 1;
    `../protocol/configuration/stock.md`), and fails without that funding.
  - **Home's landing count across restarts,** `suite::status::a_restart_keeps_the_rows`:
    a real landing counted, Skip pressed before it, and after the
    engine's restart a fresh client reads the count and the skip kept.
  - **The dial,** `suite::dial::a_goal_decides_on_hands_off_then_waits_after_overturn_and_as_set`,
    in this order: the dial set hands-off in Settings' *What reaches
    you*; a goal decides a question; Decided carries on, the goal's next
    call its note; Overturn asks the goal again, which shows "Still needs
    you"; the dial set as set and the goal's next question waits for the
    person, answered from Home.
  - **A chat's goal and its report,** `suite::task::a_chats_goal_shows_its_report_from_its_goals_row`:
    the chat's run starts a goal, the goal's run writes its report and
    finishes, and the person goes from Home's Goals link to the Goals
    row and from it to the report.
  - **A sign-in's usable model,** `suite::connect_model::a_held_welcome_sign_in_moves_on_once_when_the_watch_makes_its_account`:
    the account the sign-in makes reads usable from the engine, where
    before it read not.
  - **The fake issuer's held sockets,** in temper-fake's own tests on
    skein's simulator (`../protocol/setup/box-backends.md`, 1),
    on the issuer `temper_fake::oauth::Document::peer` makes: a browser's
    held authorize socket and an idle spare don't block the engine's
    sign-in, and past `CONNECTIONS` the issuer turns a connection away;
    and in this package's `suite::fake::the_oauth_fake_logs_each_connection_it_turns_away_at_its_cap`,
    beside the fake's other process stories, `temper-box fake oauth` logging
    each one. Each fails without its half of the fix.
  - **A long document built in parts,** in the system world
    (`../domain/worker/README.md`, 9), `tests/system`'s
    `suite::notes::a_long_document_is_built_in_parts_and_revised_by_a_fresh_run`:
    smith's agent's bounded `note` calls build it past one call's size,
    its stale and past-the-end edits are refused and save nothing, and a
    fresh run finds it in its brief and revises it by lines, the note
    read back whole and uncut as the pane reads it. Its path in the real
    loop (`real-loop.md`),
    `suite::notes::a_chats_document_is_revised_whole_after_a_follow_up`:
    the person's follow-up message reaches the chat's run, which
    rewrites its note whole.
  - **Copies made and adopted,** in the one-process world (`tiers.md`, 1.5), whose
    service runs the setup's copies (`../domain/forge/adoption.md`, 9), as the joint world
    does not: `suite::ready_copies::readys_two_copies_are_made_in_order_and_adopted_with_the_first_as_home`,
    the person's press of Ready sending both copies in one client pass,
    made one at a time in that order and adopted, the first as home; and
    `suite::copy::a_copy_beside_a_repository_joins_its_project_keeping_the_sources_workflow`,
    `repository copy` into a project that holds a repository: the copy
    joins it owned and not home, one commit above its source with the
    starter workflow, the source's own workflow kept.

- **A walk wakes on what it waits for:** a fake-box walk waits on an
  event where one exists, such as ctl's `--until`, and where only the
  forge's poll brings the news, it runs on short paces
  (`forge.client.poll_ms` and its fellows), so that no walk waits out a
  5 s poll. A wait a person meets too is a finding of the product's,
  repaired there (skein/docs/foundation/testing-strategy.md, 9).
