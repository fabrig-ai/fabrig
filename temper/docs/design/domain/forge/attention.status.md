# attention: status

2026-12-02. Where the tree's code lags or departs from [attention.md](attention.md).

- **Not yet:** 2: `Looked` has no `read` or `read_main`, `ProjectFacts` no `recent_main`, and the document no `read`, `read_main`, `writing` or `recent_main`, its sitting as stored rather than as of the read [in flight: change 31160].
- **Not yet:** 2, *`Looked { project, act }`*: a read and a refresh do no more than a look, and a landing keeps no wall in `recent_main`; 3, *When*: a refresh's run keeps the brief's hour [in flight: change 31162].
- **Not yet:** 3, *Kept per person* and *Upgrading to points and the read mark*: a brief is a `sentence` and a `lede`, with no purposes [in flight: change 31160].
- **Not yet:** 3, *Its instructions*, *Its words*, *Who signed* and *Heard*: the stock's words ask for a sentence and a lede, a landed title carries no number, and *Heard* splits the report into two paragraphs [in flight: change 31163].


- **Not yet:** 2: a landing is marked the main one by the forge's
  default branch rather than the repository's landing branch [in flight:
  change 8087].
- **Not yet:** 3: the stock's `status.txt` keeps its earlier words, a
  goal's line says "delegates done", and no goal's or role's line counts
  the questions it has open to a person [in flight: change 8561].




- **Not yet:** 5: a standing role's Decided rows for its person and Overturn waking it, held by no story (`../agent/standing.md`, section 3).


- **Not yet:** 5: a call answered ask at the bound, with no row past
  its day, erases the project's rows older than 7 days without marking
  `decided`, so its document lists them until the next mark
  (`temper-engine-domain-forge/src/away.rs`, `decided`); no test holds
  that branch's sweep.

`branches.md`, section 1 has no known implementation gap in whole-goal child isolation:
words-only calls and batch members use the nearest held goal branch,
including callers in its subtree; an explicit destination outside it is
refused before delegation. The engine-domain world's stock draft-goal
story decodes a reconstructed words-only call through smith, answers two
scope questions, releases the change hold and observes the fake forge's
child merge before the separate whole-goal landing. It establishes no
real-model or browser outcome.

`change/gates.md`, section 3 has no known implementation gap in every-project given
rules, their project-scoped reads and held values, removal and reset, or
branch-relative project patterns. The root checks their approval
eligibility across the project's repositories. The focused rule tables
and branch-pattern fuzzy story are present; their real-forge observation
remains `README.md`, section 11's after-landing work.

`change/branch-path.md` has no known gap but the drafter's role, below: the crate
`temper-engine-domain-ways` derives a branch's path from what the root
gathers in the answering decision, for the `ways` read, `see ways` and
the `View` read alike. "conflict" and "resolve" stand where a change
takes its branch at the front of its queue, the queue's update in the
conflict's and the merge's cards with no stop of its own, and "catch
up" ends a goal's segment where the project names a merge job; each
repair, conflict, resolution and catch-up is made only when needed, a
repair's small words say what it answers, and a merge on a goal's
segment says "into goal". An agent's "Can" ends "never merge", and Ask
temper's and the status agent's say what their runs hold (`words.rs`).
A focused table holds the look request's three paths with CI and both
tiers, the same with neither, and by turn
(`paths_follow_the_stock_and_branch_rules_in_order`); the fuzzy test,
64 seeds of random rules, finds no agent's stop for a conflict, a
merge, a catch-up, a prepare, a proof or a turn, and every path ending
at a bar. A card's "Asked to"
is its charter's first sentence within `ASKED`, 184 bytes with its
quotes, every fact past its bound cut on a word with "…"
(`temper-engine-domain-ways`, `words.rs`, `cut_on_word`), the charter's
and the rule's views alike; the worst small ways document still fits its
decision. A review's stop names its gate's reviews' charter; CI's card
names the repository's workflows, less those a test gate or a tier
dispatches, then the landing branch's required checks or every check
the workflows report; the view `rule K/N` draws a landing rule's card,
the stock rule of kind 2 among them, from the forge's rules as they
stand; and the view `roles` gives the project's roles, a card a charter
at its first place, from where each charter runs
(`route/ways/view/roles.rs`; `route/ways/tests.rs`,
`inputs_gather_the_repository_start_and_readers_roles`). A goal's
coordinator draws "design", its card's "Its order" after the agent's
facts, where its template's work, kind 11, says it designs first, and
"plan" otherwise; where it makes a close-out, "close-out", the
coordinator's, its card's "Lands" naming the landing branch, follows the
merge or the turn on the landing branch's segment after a goal's, before
its tiers. The root reads the work of the template a goal starts by,
with a decision's items laid over it (`ways.rs`, `laid_goal`). Rows of
the focused paths' and cards' tables and of the root's table hold them,
and the fuzzy test, over random template work, draws "design" and
"close-out" only with their settings, the close-out once, an agent's,
after the landing and before the bar. A tier's card says its
description, from the configuration (`../../protocol/configuration/engine.md`
), as its fact "Checks" after "Runs", and nothing where it has
none; the root copies it into the derivation's tier, and the cards'
table holds the reference's two tiers described
(`cards_open_the_setting_and_stay_within_the_bounds`).

- **Departs:** 3: a person's first run's words count their span from the
  epoch: `temper-engine-domain-forge/src/status/words.rs`, `specification`,
  takes `Wall::EPOCH` with no brief, so the agent reads "Since the last brief:"
  and some half a million hours, where a brief has never been written. This
  section names no span for a first brief, the plan's test gives its row a brief
  (`its_words_say_what_landed_since_the_brief`), and no reason is recorded.
- **Design departs:** 2, 3, from the request `ui-home-status` of 2026-11-05,
  each decided by its plan's cut, for the user to see:
  - 2: `Looked` keeps `next_seen`, a field the request doesn't name, where the
    request has a new sitting set `seen` to the current `landed`. That would read
    as nothing landed at the moment the person comes back; the request's own
    definition of `seen`, the count at `previous`, is what holds.
  - 3: `PersonBrief.running`, a field the request doesn't name, so that "none
    running" survives a restart and a run held past an hour never stops the next.
  - 3: a run is a procedure, funded from the person's pool, that delegates
    charter 9, where the request has an agent's task, because jig's connector
    task takes the project's whole ceiling as its authority and can't narrow
    it, and an agent reading change titles should not hold merge authority. So
    a project whose policy's delegation doesn't name charter 9 has no brief.
  - 3: a run's task is kept, where the request has it forgotten once read,
    because jig forgets a result only for a person's request (`README.md`, section 11).
  - 3: a live goal's "landed and total changes" are its delegates done and
    total, because the forge keeps no count a goal, and "failures the forge holds
    since" are what each tier holds now, because it keeps no times on them.
- **Design departs:** 4, 5, from the request `ui-away` of 2026-11-05, each
  decided by its plan's cut, for the user to see:
  - 4: `Away` keeps `off` in place of the request's `on`: "23:10 to 08:03" needs
    the time it went off, and a row holding both could disagree with itself. On is
    `off` none; the wire's `SetAway` keeps `on`.
  - 5: `Decided` keeps `party`, a field the request doesn't name, and its document
    is the asking party's alone: "decided for you" would be false on a colleague's
    Home, and Overturn sends the requester's message.
  - 5: the caller's person is found through its chat, where the request has
    `domain.core.tasks.delegation`: a chat's goal has the chat as its requester, so
    the root takes jig's `served_chat`, then the chat's person.
