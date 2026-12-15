# temper's charter

The core decides a run's charter in its own terms (jig's
`domain/engine/executors.md`, 1); `temper-engine-smith` writes it as smith's
(smith's `domain/run-start.md`, 1.1) from the root's assignment, and the
engine's routing encodes it (`../../protocol/llm.md`, section 5).

## 1. Instructions and brief

- **Instructions:** the charter's, from the deployment's configuration
  (jig's `protocol/configuration-engine.md`, section 1): a chat's, a
  coordinator's, a reviewer's with a lens, a change's producer's; until
  an amendment gives a task its own (jig's `domain/tasks/changes.md`
  ), whole, where an empty text leaves it none, not its charter's. The
  task's next run carries them; a run already live hears them as the
  amendment's words. A charter is a setting in the store, read from the
  revision the task runs under (jig's `domain/engine/settings.md`, 3),
  temper's stock chat's and coding agent's held in the binary as their
  defaults (`../../protocol/configuration/stock.md`), the goal's agent's
  and the implementer's assembled from the stock's set of charter files
  (below). In a project whose home repository has `ways.toml`, a task
  of a charter the project keeps a file for runs by that file's words
  instead (`project-charters.md`, 3).
- **A set of charter files** (`../../draft/stock-charters.md`, 2;
  `../../draft/any-project.md`, 4.2) is a directory of Markdown files,
  each named `<file>.md`, of six: `common`, `goal`, `design`,
  `designer`, `coordinator` and `implementer`; the stock's,
  `temper/crates/temper-engine-service-stock/charters/`, holds all six, and an overlay's
  (`../../draft/stock-charters.md`, 4) any of them, so that an overlay
  without `design` makes the charter it made before the set had one.
  `design` says how a goal keeps the project's design: the project's
  convention first, and otherwise the goal's own plan, named by the path
  the goal's brief gives (`../forge/goal-plan.md`, 2) and never by
  `.goal/` itself, so that the stock's words name no form and no path
  of a project's. Charter 5 reads it on every wake, after `goal`, and
  charter 2 never. The assembly
  makes two charters' texts from it:

  | Charter | Its instructions | Its parts, in order |
  |---|---|---|
  | 5, the goal's agent | `common`, then `goal`, then `design` | `designer`, on `first`; then each section of `coordinator` |
  | 2, the implementer | `common`, then `implementer` | none |

  - **A section** of `coordinator` starts at a line beginning
    `## part, on:`; its reasons are the rest of that line, split at
    commas, each trimmed of spaces, named as jig names a part's reasons
    (jig's `domain/tasks/messages.md`, 6), and its text runs from the
    next line to the next such line or the file's end, other headings
    included. The heading line is no part of the text.
  - **Texts join** with one blank line, every byte as written but the
    line feeds that open and close a file or a section. A file absent,
    or holding nothing but line feeds, gives nothing: no text and, for
    `designer`, no part. A section is a part whatever its text.
  - **Nothing is dropped:** the assembly refuses, naming the file, the
    line and the name: a Markdown file (a name ending `.md`) in the
    directory that is none of the six; text in `coordinator` before its
    first section, line feeds aside; and a section whose reasons are
    empty (none, or an empty name between commas), repeated within its
    heading, or unknown. Other files in the directory, a settings file
    among them, are no part of the set. The stock's set is assembled at
    each start and held by the stock's focused tests, which assemble it
    and list its directory, so a stock the assembly refuses never lands;
    they refuse, in the stock's text, a model's name, a repository path,
    a Markdown file but `AGENTS.md` and the plan's contracts file, and
    `.goal/` itself (`design` above);
    an overlay's is refused at apply (that draft's section 4).
  - **The code:** the step crate `temper-charter-set`, which names
    neither the service nor jig's types, so that the stock module and
    ctl's `settings apply` assemble a set by the same rule. It reads
    texts, never a directory: its caller lists the directory and reads
    the files. Its public surface, which the stock and a settings file's
    overlay items (that draft's section 4) build on:
    - `File`, the six, with `File::name`, its name in a directory (the
      file's name, then `.md`), and `file`,
      which gives a directory entry's file: `Ok(Some(File))` for one of
      the six, `Ok(None)` for a name not ending `.md`, and the refusal
      for any other Markdown name.
    - `Set`, each file's text optional, `&str`, `design` beside the
      other five.
    - `goal_agent(set, reason)`, where `reason` maps a reason's name to
      the caller's own value or `None` for an unknown name, gives
      `GoalAgent { instructions, parts }`, each `Part { reasons, text }`,
      its `reasons` the mapped values in the heading's order; the
      designer's part names `first` through the same map.
    - `implementer(set)` gives charter 2's instructions, and refuses
      nothing.
    - `Refusal`, one variant for each refusal above, carrying the file,
      the line (counted from 1) and the name where it has them, and
      saying them in its words.
- **An overlay's sets:** a settings file's overlay item names sets by
  directory, each assembled by the rule above for its charter, its text
  following the default's (`../../client/ctl/overlays.md`, 2; jig's
  `domain/engine/overlays.md`, 1).
- **fabrig's charters** are its project files under `.temper/charters/`.
  The development deployment's charters 5 and 2 hold the deployment's
  own fields, not fabrig's words. A focused test judges the files as
  `.temper/` does (`../../protocol/temper-dir.md`, 8.1), keeping the
  brief's floor on both wakes (`room.md`, 4.6). It also checks that the
  goal charter's design rules reach their wakes.
- **The brief:** the sections jig's core gathers (jig's
  `domain/engine/briefs.md`, section 1) and the forge's (../forge/README.md, section 2),
  each rendered as one of smith's titled sections, titled by its kind:
  `Task`, `Lineage`, `Dependencies`, `Plan`, `Earlier attempts`,
  `Calls`, `Waiting`, `Notes`, `Transcript tail`, and the forge's
  `Pull request`, `CI`, `Reviews` and, for each document the charter
  names, `Document` followed by its repository, path and heading
  (`../../protocol/configuration/settings.md`, 6). A section its gather could not fill
  says why: its read failed, timed out, or exceeded its limit. smith adds
  the sections about its own mechanics, and each repository's guide.
  The small profile admits 14,592 body bytes across at most 64 brief
  sections; the forge reviews budget is 4,608 bytes within that total;
  `standard`, which `temper-box init`'s box runs, gathers what its host part
  leaves the largest stock charter, its task section a whole spec
  (`../../protocol/configuration/limits.md`). Assignment and receiving
  fitting (`tools.md`) may shorten those gathered sections to the charter and
  workspace ownership bound; the durable specification stays whole.

## 2. Workspace

The connectors name the repositories, where each starts, which may be
written and the branch a change goes to (jig's `domain/engine/executors.md`, 1;
../worker/hosted-runs.md, 1.1); the worker prepares them and gives smith the workspace:
each repository's directory and name, whether it may be written, and for
a merge in progress the files in conflict (../worker/checkouts.md). Every
temper workspace is git repositories. A run with no repository, such as
a chat that names none, runs with no workspace (../worker/hosted-runs.md, 1.1). A run
whose charter is an asking one (`tools.md`) is given no repository, whatever
its project's home and context repositories (`../root-translation.md`, 2.1; `ask-temper.md`), so it
runs with no workspace: no checkout, no file tools, no shell, and smith
says nothing of a checkout (smith's `domain/run-start.md`, 1.3; through Claude
Code, smith's `protocol/programs-claude-code.md`, 1.1). A run whose charter names none
of `inspect`, `modify` and `shell` is given no repository either, whatever
its project's repositories, since it could neither read, write nor run
anything in one. This does not take away the charter's sub-agents.

## 3. Result contracts

A task's result contract (jig's `domain/tasks/README.md`, section 3) becomes
smith's (smith's `domain/run.md`, 7.1):

| temper's | In smith |
|---|---|
| a report: words, bounded | a report, and a failure, within the same bound |
| a verdict from a closed list, each with the fields it requires and the follow-up tasks it may propose | a verdict for each choice, named by its number, with its fields and its words' bound; follow-ups as items, of the kinds of task the verdict may propose; a failure of at most 1,024 bytes |
| a connector's result: a change landed or a successful no-change conclusion | a change, requiring the fields `title` and `body`, each within the contract's bound, its checks required; a `no_change` verdict with bounded text and no fields or items; a verdict for each of its choices, named by its number (a landing repair's flake, `../forge/change/repairs.md`); a failure within the same bound |
| an approval | a failure only, of at most 1,024 bytes: approvals are people's |

A change's `body` holds the producer's report, what its brief asks it to
report, whole, within the contract's words (jig's `domain/hosts/charters.md`), which
for a change the `change` tool or its procedure makes are `tasks.result_bytes`:
so a report follows the call's payload and is a setting
(`../../protocol/configuration/settings-output.md`, 1). Smith's outcome holds the `title`, the
`body` and their framing together, at the payload; its `title` and the
contract's other texts stay within 1,024. The run's contract prints
the bound. The coding charter's words say that the report goes there, and that
one past the bound is no question: the run cuts what can be read elsewhere and
says under Left what it cut (`../../protocol/configuration/stock.md`'s charter 2
row).

A rendering of a report may cut what it shows, and the store keeps it whole. A
landing's result to its requester holds the report as far as the contract's
words leave room for its evidence and for the label the requester's run
reads it under, with its cut marked (`../forge/change/README.md`, 1); `read_task`
with `field=result` gives the producer's report whole, in pieces. A document's
card shows what `documents.text_bytes` holds, marked as cut.

The `no_change` verdict becomes jig's successful `NoChange` result. It
retains the explanation and supplies no resource or landing. A
producer's ends its change without a hold or escalation, and the
requester receives that result. A repair's or a resolution's is its
change's to read (`../forge/change/repairs.md`): a CI repair's or a
landing's is checked once more at the same content (*A repair that
changes nothing is checked once more*), and a gate's, a review's or a
resolution's holds the change, as a failed repair does. So a repair that delivered
finishes as a change, in a later run as in the one that delivered
(`README.md`, 5), never as `no_change`.
A change contract's choice becomes jig's successful `Verdict` result with
its code, and, like `no_change`, is refused where the run settled a
change.

A change's result names the resource the worker's push and the forge
settled, never one from the LLM's fields. Its explicit `title` and `body`
are preserved independently through jig's typed result and durable codec, each
within the contract's words bound. The change procedure uses the title for
the pull request, without deriving it from the production brief.
The core judges a result again as it commits it, against the contract
and the state as it is now (jig's `domain/tasks/lifecycle.md`, 7).

**`raised`, what the requester must judge.** A run whose task's
requester is a task, and whose task no closer ends, is offered one more
field on every form of its contract but a failure: `raised`, optional, of at most 4,096 bytes,
whose line says what it is for: "What you built or found that your
requester must judge before your work goes on: one line each, naming
the document and section or the place. Leave it out when there is
nothing, or when your instructions don't ask for it." temper reads it
as lines, each trimmed of white space at both ends and empty ones
dropped, into the result's raised lines (jig's `domain/tasks/lifecycle.md`,
7), which force the result to its requester (jig's `domain/tasks/messages.md`,
3); left out, or holding no line, it raises nothing. A run whose
requester is a person or the deployment is offered none, nor is one
whose task a closer ends, a goal's: its result reaches its requester
through its closer's report (`../forge/branches-closer.md`, 1), and
charter 5's host part, which sets the brief's bound
(`../../protocol/configuration/stock.md`, 3), stays as it is. A way's words
ask for it where its producers' requester must hear something before
the work lands, as the stock implementer's do (`../../protocol/configuration/stock.md`,
3), and a goal's change carries what its runs raised to the goal
(`../forge/change/README.md`, 2, step 7). A way whose words never ask
for it changes nothing: its runs leave it out. A finish recorded before
the field, as a transcript replays it, reads with none. *Why a field,
not a heading of the report:* the flag is the producer's own, read with
no parsing of words its requester reads too, and smith's optional
fields with lines (smith's `protocol/charter.md`, 2.1) carry it with no
change of smith.

A requester's run reads a raised result's lines after its words, under
a line `Raised:`, each as `- LINE`, in its brief and its inbox; so do
`temper ctl task show` and `task text` (`../../client/ctl/results.md`,
1).

## 4. Conventions

Guides at `AGENTS.md`; checks at `.temper/hooks/deliver` and
`.temper/hooks/finish`, a check for each moment, and none in a directory
with no `.temper/hooks/`: the conventions name `AGENTS.md` as their
guide and `.temper/hooks` as their hooks directory, and nothing else
(`../../protocol/hooks.md`, 4.1 and 5; smith's `domain/run-start.md`,
1.1, and `domain/run-delivery.md`, 1.1).

- **What a delivery checks** is its project's: the host runs the
  repository's hook for the moment on the run's warm checkout before
  anything is pushed, `.temper/hooks/deliver` at each `deliver` and
  `.temper/hooks/finish` at a `finish` that delivers, and a failing check
  refuses the delivery, its output's tail the run's feedback.
  A `save` runs none, and is marked unchecked (`tools.md`; `README.md`, section 5).
  The worker pins the landing branch's tip in each change producer's
  checkout as `refs/temper/landing`, and the head a repair's or a
  resolution's delivery replaces in theirs (../worker/checkouts.md), so a
  check can take what the delivery changed against it; fabrig's checks the changed
  packages' lints and the focused tests of those packages and their direct
  dependents, a failure the base has too reported as inherited
  (`../../protocol/configuration/reference.md`; `tools/pre-pr/design.md`).
- **How long a check may take** is its repository's: its hooks say
  their own time in `.temper/hooks/config.toml`, which the worker reads
  as the run starts and cuts at the deployment's `forge.hook_timeout_max_ms`,
  and a moment the file times runs its hook within that time
  (`../../protocol/hooks.md`, 2.3 and 4.1). No run's charter names a
  checks' bound (smith's `protocol/charter.md`, section 2), so a moment
  the file doesn't time has the agent's `check_timeout`; the project's
  `check_timeout` is gone (`../../protocol/hooks.md`, section 5). A check that runs out of time runs once more at twice its
  time (smith's `domain/run-delivery.md`, 1.1), so a check that only ran out of
  time never ends the run's work by itself.
- **No CI before a goal's branch.** A pull request into a goal's branch
  runs no CI: a change's delivery checks are all it meets before it lands
  there. The landing's CI into main, the project's full gate, is the
  guard (`../../protocol/configuration/reference.md`).
- **A change's commits are its maker's** (`../../draft/squash-in.md`,
  2, 3 and 5). A producer commits on its own branch as it works, each
  `deliver` and `save` a commit there, as many as it likes, worded as it
  likes, work in progress among them; none of them reaches its base but
  through the change's tree, and it never pushes to its base or
  rewrites it. The change lands as one commit, a squash into a goal's
  branch or temper's merge into main (`../landing-prepare.md`, 1.2), whose
  message is the change's title, its description's first paragraph and
  its trailers (`../../protocol/tooling.md`, 4): so the coding
  charter's words have it write its `finish`'s `title` and its report's
  first paragraph for the history (`../../protocol/configuration/stock.md`'s
  charter 2 row). A goal's design delivery is a commit on its branch
  as delivered, never squashed (`../forge/branches.md`, 3): so the
  goal's agent's words have it write each delivery's title and body
  for the history too, and deliver at any point, even while its closer
  lands the branch, which then lands the new head
  (`../forge/branches-closer.md`, 1, and `../forge/branches.md`, 3).
- **Main into a goal's branch only for a change that needs it**
  (`../../draft/squash-in.md`, 4 and 5; `../forge/branches.md`, 1).
  The goal's agent's words have it ask for main's tip, a catch-up
  (`../forge/updates.md`, section 1, made with the `change` tool's
  `merge`, `tools-change.md`, 1), only for a change of the goal whose work
  rests on what main gained since the goal's branch was made, that
  change naming the catch-up in its `after`; never to keep the branch
  current, and never as a coding change whose only work is the
  catch-up. The designer's words put the catch-up before the changes
  that need it; the coordinator's take it as the prerequisite a
  change's question needs (`../../protocol/configuration/stock.md`'s
  charter 5 row).
- **Words a person reads first are written for them**
  (`../../draft/home-for-a-person.md`, 4). Home, Work and Needs you
  show four things an agent writes before the thing's own page. Each
  is the agent's own field, with no second text beside it for the
  person (that draft's section 10 keeps the question open), so the
  stock charters' words have it written for both:
  - **A goal's or a change's title,** its words' first line (`tools-change.md`, 1, and `tools-goal.md`, 1
    ): at most 60 characters naming the work for a person in
    plain words, with no draft or milestone codes and no internal names,
    the rest of the words on the lines below it. Charter 1's
    instructions, for a goal and for the person's chat, and charters 13
    to 16's shared sections, which start goals and changes, say: "Open
    the words of each goal and change you start with a title line: at
    most 60 characters naming the work in plain words, with no draft
    codes or internal names, as Store shape · history in task logs; the
    rest follows on the lines below." Charter 5's specs keep their own
    title line of at most 30 characters, whose sentence says it too:
    "plain words saying what it does, at most 30 characters, no
    Markdown, codes or internal names ("Cancel a landed change's runs")"
    (`../../../../crates/temper-engine-service-stock/charters/goal.md`). `temper ctl work start`'s help says it of its words, with the example "Store shape:
    history in task logs" (`../../client/ctl/areas.md`, area 2).
  - **A decision's words,** `decided`'s (`tools.md`): every charter that
    decides says, beside its call: "Write the question in one sentence,
    the situation as a person reads it, and each option in one line."
    They are the shared sections of
    charters 13 to 16, the standing role's, the triager's, the prover's
    and the porter's, as the draft lists them, and charter 5's *Asking
    your requester* (`../../../../crates/temper-engine-service-stock/charters/goal.md`), whose line,
    after the sentence that calls `decided`, says where the rest goes:
    "Write its question in one sentence, the situation as a person reads
    it, and each option in one line; commits, figures and task or pull
    numbers go in its why." So the option `took` names reads as one line.
  - **A goal's report headline** (`agents.md`, 3, *A goal's report*):
    one line for a person saying plainly what the work does for the
    project, what the goal has done and what's left, not which suite or
    tier failed: a red, a gate or a repair is said by what it holds up.
    It names no task, change or pull
    request by number, no draft or milestone code (P1, R1), no branch
    (g), and none of the words of how goals run: change, cut, wave,
    delivery, landing, repair, spec. A count is a person's; a number
    they would have to look up is the body's, and so is the plan's
    vocabulary. Charter 5's report note (its `goal` file) says "a
    one-line headline for a person of what the work does for the
    project, what's done and left, not which suite or tier failed, with
    no task, change or pull numbers, codes (P1), branch (g) or words of
    how goals run (change, cut, wave, delivery, landing, repair, spec):
    "Sign-in works; the page is next."", no longer than the words it
    replaced, and its designer's last words leave the headline to that
    note, keeping its brief within the receiving bounds. Charter 1's
    goal paragraph says it in fewer words: "a one-line headline for the
    person saying what the work does for the project, what the goal has
    done and what's left, not which suite or tier failed, naming no
    task, change or pull request by number, no draft code or branch, and
    none of the words of how goals run, as "Most of it is in; the last
    two parts are being built."". Each
    replaces the sentence it had, so each charter's first wake keeps
    its room (section 1). Charter 5's brief is the largest the room
    admits, so its `goal` file gives up what its tools or other lines
    already say: *Tools' edges* drops `decided`'s byte bounds, which
    the tool declares; *A change* drops its list of wakes, which "in any
    wake until the goal lands" covers; the spec's `## Goal` drops "Test
    names, fixtures and remaining cases are the implementer's.", which
    `## Steps`' "The rest is the implementer's." covers. The file ends
    no longer than it was.
  - **A project's brief,** charter 9's, the lines at the top of Home
    (`../forge/status-agent.md`, 1): one sentence of at most 25 words on
    what moved for the person, then at most two plain sentences, 70
    words in all, so the 200- and 600-byte fits that save it never cut
    it mid-word. It says no count the page's headline says, names at
    most three landings into main, by what they did for the project and
    never by their titles, names work by what it does, a goal by its
    milestone where it has one, with no codes from titles (K3), kinds'
    codes, UTC times or wire or protocol versions, and none of the words
    of how goals run, "delegates" among them. It
    says someone is waited on only where its facts show a question open
    now: a goal's and a role's line count the questions they have open
    to a person, so a role's Now still saying it waits on its person,
    once they have answered, is not repeated. Its instructions,
    `status.txt`, are quoted whole there, and replace the ones they had.
  - **A bound of the words, not of the code:** nothing refuses, cuts or
    checks a title, a question or a headline for it, and the client's
    own cut draws a longer one (`../../draft/home-for-a-person.md`, 3).
    No tool's declaration says it: a member's description is part of
    the host tools' contract's text (`../../protocol/wires.md`, 7), so a
    word there would move that contract's version for no change of
    meaning.
  - **The agent's own text stays** where it is read whole: the thing's
    page, and Overturn, which quotes the question back.
- **An implementer's question comes first.** Charter 5 puts this rule in
  the part for questions, read on the first run and each question wake.
  When a dependency's failed delivery blocks the answer, the coordinator
  subscribes to the dependency and answers once it lands. An unresolved
  choice for the requester parks only the work it names. The
  `message` tool can still defer a question (jig's
  `domain/tasks/deferrals.md`, 3).
- **No security boundary:** an agent can change what a check runs
  (smith's `domain/run-delivery.md`, 1.1); the landing's CI and its authority's
  requirements guard what lands on main.

## 5. Budget, models, waiting

- **Budget:** the run's turns, spend and time, with its reserve of turns
  and time for finishing (smith's `domain/budget.md`, 1), from its
  charter in configuration, at the task's revision; its spend is what
  its task has left, half of it where the task may start a delegate, so
  that a goal's changes are funded while its agent runs, capped per run,
  reserved at its claim, in the deployment's unit (jig's
  `domain/authority-budgets.md`, section 1, and `domain/hosts/charters.md`).
- **Models:** the main session's and those its sub-agents may use, each
  with its endpoint, window, output and prices (`../../protocol/llm.md`,
  section 3): the task's LLM choice among those its charter allows,
  without one the charter's first whose LLM provider has an account
  usable for the payer (jig's `domain/tasks/README.md`, section 3),
  and the account the run's claim chose for each LLM provider (jig's
  `domain/accounts-uses.md`, 1.3). A chat's new choice answers its person's
  next words, whether its run still listens or has parked (jig's
  `domain/tasks/changes.md`). Their credentials, or a program source's
  name, come to the agent as grants through the worker
  (`../../protocol/credentials-llm-accounts.md`, section 1). A run on a program has
  smith's sub-agents, inspect only, each a program session of its own
  (smith's `protocol/programs-claude-code.md`, 1.10).
  smith derives the host part from the agent's endpoints, each at
  init's agent a window of 1,048,576 tokens and an output of 128,000,
  the window and output every stock model declares
  (`../../protocol/configuration/stock.md`, 6). At smith's 4/5
  threshold, after two outputs and less smith's own part, half of the
  remaining room gives the host part and a quarter the offer (smith's
  `protocol/limits-derivation.md`, 1.9): ⌊(⌊1,048,576 × 4/5⌋ − 2 ×
  128,000 − own) / 2⌋, about 280,125 bytes, and the offer about 140,062;
  `temper-service`'s step tests hold the figures at init's agent. A
  stock model's room at its own output is the agent's room exactly,
  which smith's admission of a charter's models takes; the stock demo,
  temper's fake model, is declared with `gpt-6-luna`'s window and its
  own output of 8,192, so it leaves more.
  **A model's output is at most its endpoint's.** The host that runs a
  charter puts each model's output in its model entry as the smaller of
  the model's and what its agent declares for the model's endpoint
  (smith's `protocol/limits.md`, 2.1), so a model whose output passes
  its endpoint's runs at the endpoint's and is never refused for it: a
  deployment whose agent keeps an output below its models' replies up
  to its agent's. A window is not fitted: a model whose window passes
  its endpoint's still keeps the host out (jig's `domain/engine/fleet.md`,
  5). The run's budget still prices the model's own output, so it stops
  a run early rather than late.
  Every stock charter retains that rendered room, which holds the stock
  tools and the gathered brief with a whole spec. Delivery also enforces
  the separate combined ownership bound, shortening the brief when needed
  (`tools.md`). A message offered a run is at
  most an offer and the agent's tool payload, which the model's output
  bounds (`../../protocol/configuration/settings-output.md`, 1).
- **Waiting and resuming:** the waiting time is the charter's; a
  coordinator's is zero. A chat resumes its transcript, and a
  coordinator starts fresh from its brief (jig's `domain/engine/executors.md`,
  4). A pending question and its answer route remain live while a run
  parks. The answer wakes it with a fresh turn allowance; spending still
  counts against the task's remaining budget.
- **Its mode is its task's ending** (jig's `domain/tasks/lifecycle-endings.md`, 2;
  `jig/docs/design/domain/hosts/charters.md`, 4), the assignment's `ended_by`, whatever the
  charter: a task its result ends runs smith's `Finite` mode, and one
  its requester ends runs `Open`, granted the wait and neither `finish`
  nor `deliver`. Ask temper is Open; a chat in its own copy is Finite
  in conversation (`../copies/README.md`, 3). Ordinary text listens for
  the person's next words. Idle or
  wind-down parks the run, committing its reply with no result and no try
  spent. Close carries the grace's finish request live or in Start; its
  admission puts the Open run into wind-down, so its next text parks.
  Cancellation after the grace keeps its existing meaning; only the
  person's Close, or a cancel, ends the chat. Goals and every delegate
  run Finite and end by their results.

## 6. Open questions

- **A direct change result's rendering room** (`charter.md`, 3): the landing procedure
  reserves 59 bytes for its result's label and sender before fitting its
  report. A task made directly by `delegate` with a Change contract has
  no such reserve, so its result at the contract's bound can be refused
  by a live requester's receiving bound. Default: keep the durable result
  whole and read it through `read_task`; the rendering allowance remains
  jig's `domain/hosts/README.md`, section 10's question.
