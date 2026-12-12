# Topics and landings as news

This document holds topics and landings as news, split from [`README.md`](README.md).

## 1. Topics, and landings as news

### 1.1 Topics

| Topic | Published when | Read by | Its state, read afresh |
|---|---|---|---|
| landings on a repository's branch | a landing branch's tip moves | goals working in that repository; landing queues; tiers (`../after-landing-runs.md`, section 2); follows of that branch (`follows.md`, section 3); a subscription naming trailers (`../after-landing.md`, section 8) | the branch's tip, `read_forge`'s `branch`, and what landed since the tip its reader knew, `compare` (`../agent/tools-forge.md`, 1); a goal's own changes landing, each a step of its plan, by the tree, `read_task` of each |
| CI on a head | a head's CI, as `keeping-up.md`, 3 reads it, changes | changes; tasks that subscribe | the head's checks and statuses, `read_ci`'s `checks` and `statuses`; a change's procedure reads them itself (`keeping-up.md`, 3) |
| a pull request's state | opened, closed, merged, its head moved, its mergeability known | changes; tasks that subscribe | the pull request, `read_issues`'s `pull` |
| comments and reviews on a participating object | another party writes there | the task dealing with it (`README.md`, section 7) | the item and its reviews and remarks, `read_issues`'s `item`, `reviews` and `remarks` |
| a project's findings | a finding is filed, handed on or routed to a task, or its labels change | the task that holds it, or the goal it is routed to, which the root subscribes in that decision (`../areas.md`, section 5; `../findings.md`, section 6) | no read: each finding a task holds is its holding (`../finding-holdings.md`), listed in its brief's *What you hold*, each routed to a goal is listed in its brief's "Findings you fix" (`../finding-acceptance.md`, 3), and the `finding` tool's `list` with `mine` lists them |
| a chat's copy | its change held for it, its landing gate failed, refused by the finish job, landed or ended; a replay's conflict; a save refused, failed or stale; an accept refused; a line of its work (`../copies/offers.md`, 5; `../copies/following.md`, 3); a work's documents unsaved as its run ended (`../documents/README.md`, 4) | the chat, which the root subscribes as its copy is made; a goal whose documents' save failed, subscribed as it fails | the copy's record, which each turn's preparation reads (`../copies/README.md`, 3); a landing repair, the yes to a held repair, unsaved documents and each work line are holdings, listed in the brief (`../copies/holdings.md`) |
| a goal's documents | its documents saved at a new commit (`../documents/README.md`, 5) | its live changes' runs | the next run's preparation, at the goal's head of them (`../documents/README.md`, 5) |

The change child domain reads its facts directly and needs no
subscription; topics are for tasks whose executors are agents, and for
goals. A standing role hears the landings, CI, pull requests and
participation its words name, which the core keeps (1.4). Every topic's news is a hint, the newest superseding what it
says (jig's `domain/connectors-facts.md`, 1.1): what one that merged
away or never came would have told is read afresh by the read its row
names, and work that must not be lost is a holding beside its news
(`../../draft/hint-backstop.md`, 10).

### 1.2 Every landing is news

- **For two kinds of goal:** the goal whose change landed, whose step is
  done; and every other active goal with changes open or planned in the
  same repository, whose base has moved. Concurrent plans meeting this
  way is the ordinary case, not an exception for outside activity.
- **A goal hears of landings** through the forge's topic for goals
  (jig's `domain/connectors-facts.md`, 1.4): the landings on the branches its
  subtree's changes target, which the core subscribes it to as the first
  change into each is made, until the goal ends. A goal ended by its
  closer (`branches-closer.md`, 1) takes no subscription to the repository's default
  branch's landings, including for a repair there. Landing such a goal's
  held branch creates no main-landing subscription, either at the change's
  start or when its plan is projected. Reds still reach the goal through
  its branch's tiers (`updates.md`, section 1).
- **Those are a goal's only topics from the core.** CI on its changes'
  heads is each change's own, read by its procedure (1.1); the goal hears
  a change's end or hold as any requester hears its delegate's (jig's
  `domain/tasks/messages.md`, 1), and a run that wants a head's CI subscribes to
  it. So the topics the core keeps for a goal number its landing branches,
  however many changes it makes, and its run keeps room in its task's
  subscriptions for its own: a person task it waits on, a repair before a
  held landing's release, its timers (`../agent/tools.md`). A goal's
  subscription to CI on a head that the core holds at restart is dropped
  there, its jig row with it.
- **A landing temper did not make** is news like any other: what landed
  is read, a pull request or a range of commits.

### 1.3 Which landings wake

Not every piece of news wakes. The connector classifies each landing for
each subscribed goal (jig's `domain/connectors-facts.md`, 1.3), without an
LLM:

- **its own change landed:** kept; what comes after it is due
  mechanically, through the goal's dependencies;
- **another landing overlaps its work:** wakes. Overlap is the files the
  landing touched against those of the goal's own open pull requests at
  their heads, and, for changes not produced yet, the paths their specs
  name, as a hint;
- **no overlap:** kept, for its next run to read;
- **overlap unknown** (a landing too large to list, a read that failed):
  wakes, since a wasted turn is cheaper than a missed conflict.
- **A hold parked until a landing** (jig's `domain/tasks/lifecycle-holds.md`, 2):
  subscribed to the landings on a branch, with path prefixes or none; a
  landing wakes it, and so lifts it, when one of its files lies under a
  prefix, or with none named, or when the overlap is unknown.

A new topic subscription at `forge.subscriptions`, or one naming more
than `forge.paths_per_subscription` path prefixes, is refused, naming
the limit and the configured and required counts.

The files are read from the forge (a pull request's files by their paths
alone, `PullFiles` without `sides`, or the comparison of the branch's
old and new tips, by names alone: skein's `forge/vocabulary.md`, 1.2 and
1.3), cached per head and cut at a limit past which
the overlap is unknown. A comparison names at most `forge.client.rows`
paths and counts the rest (`changed`): one that leaves a path out, an
unusable answer or an uncertain completeness makes the overlap unknown
and wakes every affected subscriber, and its paths are a landing's files
for workflow discovery too (`adoption.md`, 11). A pull
request's pages count only while fresh reads before and after them name
the same head; a head that moved voids the listing.

### 1.4 A standing role's named topics

From `../../draft/waits-and-proofs.md`, section 5. The topics a standing
role hears are named when it is made, and the core keeps them, as it
keeps a goal's landing branches (1.2).

- **Named in its words.** A standing role's spec words may hold `Hears:`
  lines, read wherever they stand as its grant's lines are
  (`../../protocol/way-reader.md`, 1.2), each naming one topic:
  `Hears: landings REPOSITORY BRANCH [PATH]...`, `Hears: ci REPOSITORY
  HEAD`, `Hears: pull REPOSITORY NUMBER` or `Hears: participation
  REPOSITORY NUMBER`, each word after one space; REPOSITORY is
  `owner/name`, an adoption of the role's project as `subscribe_forge`
  selects one (`../../protocol/llm.md`, 4), and each PATH a path prefix
  as `subscribe_forge`'s `paths` takes. At most 4 lines; a fifth, or a
  line of another form, is no topic. A porter's source is one:
  `Hears: landings acme/vsr main src/ include/`.
- **Laid down from its file,** one line for each of its role file's
  `hears`, in order, after the grant's lines, or after the words and a
  blank line where there is no grant, each ending in a line feed, read
  back to the same topics (`../../protocol/role-file.md`, 5). A topic
  the form refuses, or more than 4, is the file's fault, and the tree
  doesn't land (`../../protocol/role-file.md`, 4). A landing of the
  file changes them, as it changes its grant (`role-files.md`, 5).
- **The core subscribes the role** to each topic its lines name, as the
  role's own `subscribe_forge` call would, with its checks and in its
  task's room (`../../protocol/llm.md`, 4; `../agent/tools.md`, 5), in
  the decision that hands each of the role's runs to its host, its
  first at its making among them: it reads the role's words as they
  stand, subscribes the role to each topic they name that it does not
  hear as named, and unsubscribes it from each named topic they no
  longer name. A line it cannot admit (an unreadable repository, a
  malformed branch, no room left) it leaves out, the others standing,
  and tries again at the next run.
- **Marked as named.** The forge's stored subscriber says whether the
  core made it for a role's named topic (`named`, false by default), so
  the core unsubscribes only what it named, whatever the role subscribed
  itself; a topic the role subscribed itself, then names, becomes
  named. A named subscription ends with the role, as every subscription
  does.
- **Its news** is the topic's, classed as an agent's subscription to it is
  (1.3), and paced by the role's wake policy, as before.
- **Template 7 names none.** A template serves every project, and a
  topic names one project's repository, so a role's file names them
  (`../../protocol/role-file.md`, 2).
- **What else it hears is unchanged:** its findings by its holdings and
  the findings topic (1.1); and the topics and timers it subscribes
  itself, until `../../draft/waits-and-proofs.md`, section 6 withdraws
  them.

## 2. Open questions

None.
