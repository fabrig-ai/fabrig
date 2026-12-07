# A project's standing roles are its code

Draft, 2026-12-07, from a chat with the user that day. A project's
standing roles, the agents that own some of its work for the project's
life (`../domain/agent/standing.md`), are files in its home repository's
`.temper/roles/`. Landing a file starts its role, landing an edit
changes it, and landing its removal ends it. This carries
[project-as-code.md](project-as-code.md), 2's rule to the roles: what a
role does is how the project's work runs, so it is the project's code.
Who a role answers to and what it may spend at most stay the
deployment's. Reasons: [roles-as-code.notes.md](roles-as-code.notes.md).

It revises:

- `../domain/agent/standing.md`, 1, 2, 5 and 6: a project's roles come
  from its files, and a role proposes its own rules as a change of its
  file;
- `../domain/forge/temper-dir.md`, 3: the decision that saves a moved
  revision also starts, amends and ends roles;
- `../protocol/temper-dir.md`, 2, 4 and 6: `roles/` is read, named and
  kept in the home;
- `../client/ctl/tools-acts.md`, 1: `role start` where `roles/` stands;
- `../client/pages/team.md`: a role's file;
- `../protocol/configuration/stock-settings.md`, 1: charters 13 to 16's
  words;
- jig's `domain/people/acts.md`, 3: the deployment's acts on a standing
  task;
- [ways-temper-dir.md](ways-temper-dir.md), 1: the layout gains `roles/`.

It wins where they differ. jig's part (section 5) lands before temper's.
temper/forge carries the rest, with temper/ui for Team and `temper ctl`
(section 8).

## 1. In one page

- **A role is a file** (2): `.temper/roles/NAME.toml` holds its charter,
  its brief, its budget, its cadence, the ways it may start and the
  topics it hears. The file's name is the role's name.
- **Landing moves the roles** (3): when temper takes a revision of the
  home's `.temper/`, it starts the role of each new file, amends the
  role of each changed one, and ends the role of each file removed. A
  rename ends one role and starts another.
- **Its person is the project's owner** (3): the role's questions,
  holds and proposals reach that owner, as they reach the person who
  ran `role start` today.
- **Ending keeps the work** (3): the goals, changes and follows a role
  started move to its person, and their questions reach that person's
  Needs you. Then the role ends. Its status and reports stay readable.
- **Nothing but a taken revision moves a role** (3): a revision with a
  fault, a forge that can't be read, or a project running temper's
  stock starts, changes and ends none.
- **All or nothing** (4): once a home holds `roles/`, the files are the
  project's roles, and `role start` there is refused naming the
  directory. A home without it keeps `role start` as it is.
- **What doesn't change** (6): talking with a role, its status, its
  sessions, its weekly report, its authority, and how its work lands.
- **jig first** (5): the deployment may make a standing task for a
  project's owner, amend one it made, and close one as it closes a
  conversation.
- **dev.fabrig.ai** (7): a build before this one doesn't judge
  `roles/`, so fabrig's file may land at any time. The build that reads
  it takes fabrig's live triager over rather than starting a second
  one.

## 2. The file

`.temper/roles/NAME.toml`, TOML, read by `skein-toml`
(`skein/docs/design/data/toml.md`), at most 65,536 bytes, a regular
file. NAME is a name as `../protocol/temper-dir.md`, 4 gives one: 1 to
32 lowercase letters, digits and `-`, from a letter. It is the role's
name, and the role's title wherever a read names it.

```toml
# .temper/roles/triager.toml
format = 1
charter = "triager"
budget = "25"
cadence = "2026-12-14T06:00Z/7d"
hears = ["red"]
ways = ["change"]
brief = """
Own fabrig's findings that no area claims. Each Monday, report what came
in and whom you handed it to.
"""
```

| Key | Its value | Absent |
|---|---|---|
| `format` | a whole number from 1 (`../protocol/temper-dir.md`, 7) | 1 |
| `charter` | a charter's name: the project's `.temper/charters/NAME.md` where it has one, else the deployment's charter of that name, as a way's recipe names one | `standing-role`, the stock's charter 13 |
| `brief` | text, the role's spec words: what it covers and how | a fault |
| `budget` | an amount, as `temper ctl` reads one (`../client/ctl/results.md`, 1): its budget each period | a fault |
| `cadence` | `TIME/PERIOD`, as `role start --cadence` reads it (`../domain/agent/standing.md`, 6) | template 7's |
| `hears` | an array of topics, at most 4 (`../domain/forge/topics.md`, 1.4) | none |
| `ways` | an array of the project's ways' names: the ways it may start, its grant (`../domain/ways/README.md`, 10) | none: its project's default way alone |
| `may_set`, `may_tighten` | arrays of values, as the grant's lines name them (`../protocol/way-file.md`, 7.2) | none |

- **The keys write what `role start` writes:** temper lays the file
  down as `role start`'s flags lay down template 7's fill: the spec's
  words `brief`, then the grant's lines, then the `Hears:` lines.
- **Judged with `.temper/`** (`../protocol/temper-dir.md`, 8): an
  unknown key, a value of another type or out of bounds, a missing key,
  or a charter, a way or a topic that doesn't resolve is a fault, at its
  line, ``.temper/roles/triager.toml:4: `budget`: 250 is past this
  deployment's forge.role_budget, 100``. A fault refuses the revision
  whole, as any fault in `.temper/` does.
- **The budget is bounded by the deployment:** `budget` is at most kind
  22's `forge.role_budget`, the most a role's period may hold
  (`../protocol/configuration/limit-settings.md`, 2.3). The project
  chooses its roles' budgets, and the deployment sets the ceiling, as
  the deployment's figures bound a project's retries
  ([project-as-code.md](project-as-code.md), 2). See section 10.
- **In the home alone** (`../protocol/temper-dir.md`, 6): `roles/` in
  another of the project's repositories is a fault, ``.temper/roles:
  a project's roles live in its home repository, OWNER/NAME``.
- **`roles/` is temper's** (`../protocol/temper-dir.md`, 2): an entry
  there that isn't a regular file named `.temper/roles/NAME.toml` is a
  fault. A tree holding `roles/` holds method.

## 3. Files and live roles

- **Taken with the revision:** in the decision that saves a moved
  `number` (`../domain/forge/temper-dir.md`, 3), the root compares the
  revision's `roles/` with the project's roles. For each file with no
  role it starts one; for each role whose file changed it amends the
  role; for each role whose file is gone it ends the role. It does all
  three in the same decision that gives jig's core the project's
  charters, all or none.
- **A role's name is its file's:** temper keeps, for each project, each
  role's name and the task that is its role, a field added to a forge
  record with its default (`AGENTS.md`, 2). The task's title is the
  name. A rename is a removal and an addition: the old role ends and a
  new one starts.
- **Started** from template 7, by the deployment for the project's
  owner (5): the owner is its requester and funds it, and its label is
  3 (`../domain/agent/standing.md`, 2). Its person is the project's
  owner with the lowest number, the same owner jig's move picks when a
  role's person leaves (jig's `domain/tasks/standing.md`, 3). With one
  owner, that is them.
- **Amended** where the file changed: the spec's words, the grant, the
  topics, the charter, the budget and the cadence, each as an amendment
  sets it (jig's `domain/tasks/changes.md`, 1), the cadence counted from
  the amendment's decision. A new charter or new words end the role's
  open session, and its next wake starts fresh with them, as any new
  rules do (jig's `domain/tasks/standing.md`, 5.2). Its status, its
  history, its talks and its open questions stay.
- **Ended** where the file is gone, as a person's chat closes (jig's
  `domain/people/acts.md`, 3, `Close`): each live task the role started
  that its person funds moves to that person, and each other is
  cancelled. Then the role is cancelled. A goal or a change it started
  goes on, and asks the person from then on, on their Needs you. Its
  status and reports stay readable, as an ended task's are.
- **Nothing else moves a role:**
  - a read that fails, or a tree with a fault, leaves the last good
    revision and its roles as they were;
  - a project that runs the stock (`../domain/forge/temper-dir-stock.md`,
    2) starts, amends and ends none, since the stock names no roles;
  - a restart takes the revision in force and changes no role that
    already matches it.
- **A refused act is tried again:** where jig refuses a start, an
  amendment or a close, for room or for funding, the root leaves that
  role as it was, tells the owners once, as a stock fallback is told
  (`../domain/forge/temper-dir-stock.md`, 4), and tries again at the
  project's next period and its next revision.
- **Taking over the roles already live:** at the first revision taken
  under this build whose `roles/` holds a file, each file with no role
  of its name takes over a live role of the project that no file holds,
  labelled 3, running under the charter the file names, the one with
  the lowest number, as `charter NAME` finds one (`../domain/areas.md`,
  3). It is amended to the file and keeps its person, its status and its
  history. A file that finds none starts its own. A live role no file
  takes over is left as it is, marked on Team as not from a file, until
  its person ends it (10).

## 4. What a person sees and does

- **Team and `temper ctl`:** Team's card for a role names its file,
  `from .temper/roles/triager.toml at C12`, C12 the revision's commit's
  first 12 hexadecimal digits. `role list` adds the name, and `role
  show` the file and the commit (`../client/pages/team.md`;
  `../client/ctl/tools-reads.md`, 1).
- **Starting, changing and ending one is a landing:** where the home
  holds `roles/`, `role start` is refused, ``role start: project 2's
  roles are its .temper/roles/: add a file there``, and Ask temper hands
  the request to a chat in the project's copy, as it hands any change
  of the project ([project-as-code.md](project-as-code.md), 8). `task
  amend` of a role's spec, grant, topics, charter, budget or cadence is
  refused naming the file. Its priority and whether it is tracked stay
  a person's.
- **A home without `roles/`** keeps `role start` and `task amend` as
  they are (`../domain/agent/standing.md`, 6), as a home without
  `ways.toml` keeps the stock ways
  ([ways-temper-dir.md](ways-temper-dir.md), 1).
- **A role's own rules:** a role whose file holds it proposes a change
  to its rules, its wakes or its budget as a change of its own file, or
  of its charter's file where the project keeps one, with `start`, as it
  proposes its area's words as a change of `.temper/areas.toml`
  (`../domain/agent/standing.md`, 5). Its person reviews it and lands it
  as any change. Charters 13 to 16 say so.
- **Talking with a role** stays as it is (`../domain/agent/standing.md`,
  7), with one change: an instruction for every case becomes a change of
  the role's file or charter, never a proposal of settings.

## 5. jig's part

A generic mechanism goes into jig before temper uses it (`AGENTS.md`,
1). The deployment's acts (jig's `domain/people/acts.md`, 3) gain three,
each for a standing task of a live project:

- **Make one for an owner:** a standing task from a template, its
  requester and funder an owner of the project the act names, as
  `MakeProject` names an owner to be its maker. It is refused where that
  owner's authority couldn't make it, as theirs would be.
- **Amend one it made:** the members an amendment may change (jig's
  `domain/tasks/changes.md`, 1) of a standing task the deployment made
  for its requester, within that requester's authority. Its name stays
  its requester's to amend, and the deployment amends none.
- **Close one:** `Close` takes a live standing task whose requester is
  a person, as it takes a conversation: each live task it requested that
  its person funds moved to that person, each other cancelled, then the
  task cancelled, in one decision.

## 6. What doesn't change

- A role's sessions, its status (the Now), its weekly report, its
  authority from its project's policy, its period's budget renewing,
  its talks, and how its work lands (`../domain/agent/standing.md`, 3 to
  8).
- Who may land a change of `.temper/roles/`: the project's landing rules
  and sign-off, as for any file of `.temper/` (`../domain/forge/temper-dir.md`,
  5).
- Template 7, which gives a file's role everything the file doesn't
  name.
- Areas and the triager, kinds 14 and 15 (`../domain/areas.md`, 3 and 6),
  still name a role by `charter NAME` or by its task (9).

## 7. dev.fabrig.ai

dev.fabrig.ai is the one deployment to move, and its owners move it by
hand ([project-as-code.md](project-as-code.md), 4.3). Its one live role
is its triager (the user, 2026-12-07), which runs by the stock's charter
14, `triager`. fabrig has no `.temper/roles/` and no
`.temper/charters/triager.md` today.

1. **Any time:** a build before this one doesn't judge `roles/`
   (`../protocol/temper-dir.md`, 2, *The rest of `.temper/` is not
   judged*), so fabrig may land `.temper/roles/triager.toml` before dev
   runs the build that reads it. Its owners write it by hand from `temper
   ctl role show` of the live triager: its words as `brief`, its budget,
   its cadence, its topics and its grant.
2. **The build that reads it** takes the live triager over (3): amended
   to the file, keeping its status, its history and its person.
3. **dev's store opens on that build:** its one stored addition, each
   role's name and task, takes its default, and no store job is written.
   The store test opens a store at the layout `temper/tests/codecs/deployed/`
   keeps.

## 8. Parts and their checks

Each part's checks are focused or fuzzy suites, run as `AGENTS.md`, 5
says.

1. **jig: the deployment's acts on a standing task** (5). *Check:* a
   jig world where the deployment makes a standing task for an owner
   and it runs funded by them; amends its words and cadence, and its
   next session starts fresh with them; and closes it with a live
   delegate, which moves to the owner, whose answer then reaches it.
2. **The file** (2): its reader and judgement in
   `temper-protocol-temper-dir`, with a frozen fixture of format 1.
   *Check:* each key's fault at its line; `roles/` in another
   repository refused; a budget past `forge.role_budget` refused with
   the figure; a tree holding `roles/` alone holds method.
3. **Files and live roles** (3), in the forge. *Check:* a forge world
   where landing a file starts its role with the owner as its person;
   an edit amends it and keeps its status; a removal moves its live
   change to the owner and ends it; a rename ends one and starts
   another; a revision with a fault, a forge failure and the stock each
   change no role; a restart starts no second role; a live role under
   charter `triager` is taken over by `triager.toml`.
4. **What a person sees** (4): Team's card and `role list` and `role
   show` name the file; `role start` and `task amend` refused where
   `roles/` stands; Ask temper hands off. *Check:* the client's gallery
   state with a role from a file, the ctl goldens, and an Ask temper
   story handing "start a prover" to a chat.
5. **The charters' words** (4): charters 13 to 16 tell a role from a
   file to propose a change of its file. *Check:* the stock's charters'
   test that reads their words.

One goal carries parts 1 to 5, part 1 first.

## 9. Later

- **Areas' owners and the triager in `.temper/`:** `areas.toml` names
  each area's owner and the project's triager, a role by its file's
  name among the owners, and kinds 14 and 15 retire as kinds 2, 4, 5
  and 6 do ([project-as-code.md](project-as-code.md), 4.3). Its own goal,
  after this one, with its own store-open check.
- **jig's project templates and policy,** template 7 among them, stored
  still ([project-as-code.md](project-as-code.md), 11).

## 10. Open questions

- **A role's budget:** the file names it, at most the deployment's
  `forge.role_budget` (2), or the store keeps each role's budget and the
  file names none. *Recommendation:* the file, bounded by the limit. A
  role's budget is part of what it does, the project chooses it within
  the deployment's ceiling, and one owner sets both.
- **A role's person:** the project's owner with the lowest number (3),
  a `person` key naming a project member by number, or whoever's landing
  added the file. *Recommendation:* the lowest-numbered owner, as jig's
  move picks one. A number in a file is the deployment's, and the lander
  of a goal's change is often no person.
- **A role ended with live work:** its work moves to its person (3), or
  is cancelled with it. *Recommendation:* moved, as a chat's close moves
  its work, so that removing a file never throws away a goal halfway.
- **`role start` beside files:** refused where `roles/` stands (4), or
  kept for a role no file holds. *Recommendation:* refused. Roles then
  have one home, as ways do.
- **A live role no file takes over** at the first revision: left as it
  is and marked (3), or ended. *Recommendation:* left and marked, its
  person ending it by hand, since dev.fabrig.ai's owners move it by hand
  and its one live role, the triager, is taken over.
