# A project's standing roles are its code

Draft, 2026-12-07, from a chat with the user that day. A project's
standing roles, the agents that own some of its work for the project's
life (`../domain/agent/standing.md`), are files in its home repository's
`.temper/roles/`. Landing a file starts its role, landing an edit
changes it, and landing its removal ends it. temper brings no role of
its own and starts none. This carries
[project-as-code.md](project-as-code.md), 2's rule to the roles: what a
role does is how the project's work runs, so it is the project's code.
Who a role answers to and what it may spend at most stay the
deployment's. Reasons: [roles-as-code.notes.md](roles-as-code.notes.md).

It revises:

- `../domain/agent/standing.md`, 1, 2, 5, 6 and 7: a project's roles come
  from its files alone, under its own charters, and a role proposes its
  own rules as a change of its files;
- `../domain/agent/project-charters.md`, 3: every role from a file
  follows its charter's newest words, as the triager does;
- `../domain/forge/temper-dir.md`, 3: the decision that saves a moved
  revision also starts, amends and ends roles;
- `../protocol/temper-dir.md`, 2, 4 and 6: `roles/` is read, named and
  kept in the home;
- `../domain/areas.md`, 6 and `../domain/ways/README.md`, 10: a project
  writes its triager, and no `role start` starts one;
- `../protocol/configuration/stock-settings.md`, 1 and
  `../protocol/configuration/stock.md`: charters 14 to 16 go, charter 13
  keeps its settings and loses its words, and template 7 names no
  charter;
- `../protocol/setup/playground-laying.md`, 3: the playground's Triager
  runs by its project's files;
- `../client/ctl/tools-acts.md`, 1: `role start` retires;
- `../client/pages/team.md` and `../client/tui/pages/launchpad.md`, 7:
  every view of a role reads and changes nothing, and a project with no
  role draws none of a role's parts;
- jig's `domain/people/acts.md`, 3: the deployment's acts on a standing
  task;
- [ways-temper-dir.md](ways-temper-dir.md), 1: the layout gains `roles/`.

It wins where they differ. jig's part (section 6) lands before temper's.
temper/forge carries the rest, with temper/ui for the views and `temper
ctl` (section 9).

## 1. In one page

- **A role is a file** (2): `.temper/roles/NAME.toml` holds its charter,
  its brief, its budget, its cadence, the ways it may start and the
  topics it hears. The file's name is the role's name.
- **Its words are the project's** (2, 4): a role's charter is a file of
  the project's `.temper/charters/`, as a way's agents' are. temper
  brings no role, no charter with a role's words, and starts no role.
  Charter 13 stays as the settings a role's charter runs by, its models,
  tools and wakes, with no words.
- **Landing moves the roles** (3): when temper takes a revision of the
  home's `.temper/`, it starts the role of each new file, amends the
  role of each changed one, and ends the role of each file removed. A
  rename ends one role and starts another. A role takes its charter
  file's newest words at its next wake.
- **Its person is the project's owner** (3): the role's questions,
  holds and proposals reach the project's owner with the lowest number.
- **Ending keeps the work** (3): the goals, changes and follows a role
  started move to its person, and their questions reach that person's
  Needs you. Then the role ends. Its status and reports stay readable.
- **Nothing but a taken revision moves a role** (3): a revision with a
  fault, a forge that can't be read, or a project running temper's
  stock starts, changes and ends none. `role start` retires, and an
  amendment or a close of a role from a file is refused, naming the
  file.
- **Views read** (5): Team, the TUI's Team tab and `temper ctl` show a
  role and change nothing of it. A project with no role shows no role's
  part: no Standing roles on Team, and no Team tab in the TUI.
- **What doesn't change** (7): talking with a role, its status, its
  sessions, its weekly report, its authority, and how its work lands.
- **jig first** (6): the deployment may make a standing task for a
  project's owner, amend one it made, and close one as it closes a
  conversation.
- **dev.fabrig.ai** (8): fabrig lands its triager's charter and file
  first. The build that reads them takes its live triager over. The
  stock's role charters go once dev runs that build.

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
| `charter` | a charter's name: the project's `.temper/charters/NAME.md` | a fault |
| `brief` | text, the role's spec words: what it covers and how | a fault |
| `budget` | an amount, as `temper ctl` reads one (`../client/ctl/results.md`, 1): its budget each period | a fault |
| `cadence` | `TIME/PERIOD`, as `role start --cadence` read it (`../domain/agent/standing.md`, 6) | template 7's |
| `hears` | an array of topics, at most 4 (`../domain/forge/topics.md`, 1.4) | none |
| `ways` | an array of the project's ways' names: the ways it may start, its grant (`../domain/ways/README.md`, 10) | none: its project's default way alone |
| `may_set`, `may_tighten` | arrays of values, as the grant's lines name them (`../protocol/way-file.md`, 7.2) | none |

- **Its charter is the project's:** `charter` names a file of the same
  revision's `.temper/charters/`, never the deployment's charter alone,
  as a way's agents never take the stock's text
  (`../domain/agent/project-charters.md`, 3). The charter's file is read
  as any (`../protocol/temper-dir.md`, 3.3): its words are its
  instructions and parts, and its front matter's `settings` names the
  deployment's charter it runs by. A role's charter names `settings =
  "standing-role"`, charter 13 (4); a charter that names none runs by the
  deployment's charter of its own name, and where the deployment has
  none, that is a fault at the role's line, ``.temper/roles/triager.toml:3:
  `charter`: .temper/charters/triager.md names no settings, and the
  deployment has no charter triager: write settings = "standing-role"``.
- **The keys write what `role start` wrote:** temper lays the file
  down as template 7's fill: the spec's words `brief`, then the grant's
  lines, then the `Hears:` lines.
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
  ([project-as-code.md](project-as-code.md), 2). The user decided,
  2026-12-07.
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
  owner (6): the owner is its requester and funds it, and its label is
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
- **Its charter's words follow the file:** a role from a file takes the
  project's newest set at each revision taken, its open session ending
  so that its next wake reads the newest words of its charter's file, as
  the triager does today (`../domain/agent/project-charters.md`, 3, *The
  triager follows the newest set*). The rule names every role from a
  file, not the name `triager`.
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
    already matches it;
  - a person's act: `role start` retires (5), and an amendment, a
    cancel or a success of a role from a file, by `temper ctl` or a
    page, is refused, naming the file: ``task amend: task 4210 is the
    role .temper/roles/triager.toml: change the file``.
- **A refused act is tried again:** where jig refuses a start, an
  amendment or a close, for room or for funding, the root leaves that
  role as it was, tells the owners once, as a stock fallback is told
  (`../domain/forge/temper-dir-stock.md`, 4), and tries again at the
  project's next period and its next revision.
- **Taking over the roles already live:** at the first revision taken
  under this build whose `roles/` holds a file, each file with no role
  of its name takes over a live role of the project that no file holds,
  labelled 3, running under a charter of the file's charter's name, the
  one with the lowest number, as `charter NAME` finds one
  (`../domain/areas.md`, 3). It is amended to the file and keeps its
  person, its status and its history. A file that finds none starts its
  own. A live role no file takes over is left as it is, marked on Team
  as not from a file, until its person ends it with `task cancel` (the
  user, 2026-12-07).

## 4. No stock role

temper starts no role and brings none: a project has the roles its
files name, and none where it names none (the user, 2026-12-07).

- **Charters 14, 15 and 16 go:** the triager's, the prover's and the
  porter's, their rows in `../protocol/configuration/stock-settings.md`,
  1, their names among the stock's, their files
  `temper/crates/temper-engine-service-stock/src/stock/{triager,prover,porter}.md`,
  and their place in the rules' delegation. A project that wants one
  writes its charter's file and its role's file.
- **Charter 13 keeps its settings alone:** `standing-role`, the
  settings every role's charter runs by: its models, hosts, sessions
  resuming, waiting 0, its run, no workspace, and its wake policy
  (`../protocol/configuration/stock.md`, 3). Its words go, the stock's
  `role.md` with them, so that it has no instructions and no parts and
  no run takes its text, as charter 5 gives a way's goal agent its
  figures while the way's file gives its words
  (`../domain/agent/project-charters.md`, 3). A role's own charter holds
  what a standing role does: its Now before every park, its weekly
  report on `cadence`, its part on `first`, and what its talks do
  (`../domain/agent/standing.md`, 4, 7 and 8).
- **Template 7 names no charter:** a role from a file names its own (2),
  and template 7 keeps the rest it gives today: `ended_by` `standing`,
  untracked, labelled 3, the report, no deadline, the stock cadence.
- **The triager is a project's:** `../domain/areas.md`, 6's "Start the
  stock triager, charter 14, with `role start`" becomes: a project that
  wants a triager writes `.temper/charters/triager.md` and
  `.temper/roles/triager.toml`, and kind 15 names it. With none, the
  project's owners triage, as today.
- **The playground's Triager** (`../protocol/setup/playground-laying.md`,
  3) is laid under its project's charter `triager`, a charter of the
  playground's own set, the words charter 14 holds today, rather than
  the stock's charter 14.
- **Examples come separately** (the user, 2026-12-07): the prover's and
  the porter's words leave the stock with nothing in their place (10).

## 5. What a person sees and does

- **Every view of a role reads:** Team (`../client/pages/team.md`), the
  TUI's Team tab (`../client/tui/pages/launchpad.md`, 7) and `temper
  ctl`'s `role list` and `role show` show a role, its file and its
  charter, and change none of it. Changing what a role is, starting one
  or ending one is a landing of its files: an edit in a chat's copy, or
  Ask temper handing the request to such a chat
  ([project-as-code.md](project-as-code.md), 8).
- **Team** (web):
  - a role's card names its file, `from .temper/roles/triager.toml at
    C12`, C12 the revision's commit's first 12 hexadecimal digits, and
    its rules link to its charter's file, `.temper/charters/triager.md`,
    in place of "change by proposal";
  - "+ Hand an area to a role" and its sheet go, with "Give the area
    back": they wrote kind 14 and started the stock's prover and porter.
    An area's owner changes by Ask temper's proposal of kind 14, the
    live setting it stays until areas' owners move into `areas.toml`
    (10);
  - Standing roles and a role's card are drawn while the project has a
    role, as today, and the rail's Team while the project has two people
    or a role, as today;
  - "Talk to it" stays (7). Pause and Resume stay or go by section 11's
    question;
  - a role's task page (`../client/pages/task.md`) draws no Amend and
    no Close for a role from a file.
- **The TUI's Team tab** is one of the launchpad's tabs while the roles'
  watch lists a role of the project or the person holds an area of it,
  and is drawn nowhere otherwise: the tabs read "Chats", "Needs you",
  "Status", numbered `1` to `3`, and the line "No role works in PROJECT
  yet." goes. Enter on a role's row still talks with it.
- **`temper ctl`:** `role list` adds the name, and `role show` the file
  and the commit (`../client/ctl/tools-reads.md`, 1). `role start`
  retires, ``role start: a project's roles are its .temper/roles/: add a
  file there``. `role talk` stays.
- **A role's own rules:** a role proposes a change to its rules, its
  wakes or its budget as a change of its own file or its charter's file,
  with `start`, as it proposes its area's words as a change of
  `.temper/areas.toml` (`../domain/agent/standing.md`, 5). Its person
  reviews it and lands it as any change. No role proposes settings of
  its own any more.
- **Talking with a role** stays as it is (`../domain/agent/standing.md`,
  7), with one change: an instruction for every case becomes a change
  the role starts of its charter's file, never a proposal of settings,
  so a talk offers no proposal to accept in place
  (`../client/tui/pages/talk.md`, 1).

## 6. jig's part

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

## 7. What doesn't change

- A role's sessions, its status (the Now), its weekly report, its
  authority from its project's policy, its period's budget renewing,
  its talks, and how its work lands (`../domain/agent/standing.md`, 3 to
  8).
- Who may land a change of `.temper/roles/`: the project's landing rules
  and sign-off, as for any file of `.temper/` (`../domain/forge/temper-dir.md`,
  5).
- Template 7's shape, which gives a file's role everything the file
  doesn't name.
- Areas and the triager, kinds 14 and 15 (`../domain/areas.md`, 3 and 6),
  still name a role by `charter NAME` or by its task (10).

## 8. dev.fabrig.ai

dev.fabrig.ai is the one deployment to move, and its owners move it by
hand ([project-as-code.md](project-as-code.md), 4.3). Its one live role
is its triager (the user, 2026-12-07), which runs by the stock's charter
14, `triager`. fabrig has no `.temper/roles/` and no
`.temper/charters/triager.md` today.

1. **Any time:** fabrig lands `.temper/charters/triager.md`, charter
   14's words in a charter file's form with `settings =
   "standing-role"`, and `.temper/roles/triager.toml`, which its owners
   write by hand from `temper ctl role show` of the live triager: its
   words as `brief`, its budget, its cadence, its topics and its grant.
   The build dev runs takes the charter's words at the triager's next
   wake, since the triager follows the newest set
   (`../domain/agent/project-charters.md`, 3), and doesn't judge
   `roles/` (`../protocol/temper-dir.md`, 2, *The rest of `.temper/` is
   not judged*).
2. **The build that reads it** takes the live triager over (3): amended
   to the file and to the project's charter `triager`, keeping its
   status, its history and its person.
3. **dev's store opens on that build:** its one stored addition, each
   role's name and task, takes its default, and no store job is written.
   The store test opens a store at the layout `temper/tests/codecs/deployed/`
   keeps.
4. **The stock's role charters go after:** once its owners confirm dev
   runs step 2's build and `temper ctl role show` names the triager's
   file, a later landing removes charters 14 to 16 and charter 13's
   words (4). A role that still runs under one of them then has no
   words, so the removal waits for that confirmation, as the kinds'
   retirement waited for dev's build
   ([project-as-code.md](project-as-code.md), 4.3).

## 9. Parts and their checks

Each part's checks are focused or fuzzy suites, run as `AGENTS.md`, 5
says.

1. **jig: the deployment's acts on a standing task** (6). *Check:* a
   jig world where the deployment makes a standing task for an owner
   and it runs funded by them; amends its words and cadence, and its
   next session starts fresh with them; and closes it with a live
   delegate, which moves to the owner, whose answer then reaches it.
2. **The file** (2): its reader and judgement in
   `temper-protocol-temper-dir`, with a frozen fixture of format 1.
   *Check:* each key's fault at its line; a missing `charter` or one
   with no file refused; a charter with no settings to run by refused;
   `roles/` in another repository refused; a budget past
   `forge.role_budget` refused with the figure; a tree holding `roles/`
   alone holds method.
3. **Files and live roles** (3), in the forge. *Check:* a forge world
   where landing a file starts its role with the owner as its person;
   an edit amends it and keeps its status; an edit of its charter's file
   alone reaches its next wake; a removal moves its live change to the
   owner and ends it; a rename ends one and starts another; a revision
   with a fault, a forge failure and the stock each change no role; a
   restart starts no second role; an amendment and a cancel of a role
   from a file refused naming it; a live role under charter
   `triager` is taken over by `triager.toml`.
4. **What a person sees** (5): Team's card names the file and links its
   charter's; Team draws no sheet and no Give back; the TUI's Team tab
   absent with no role; `role list` and `role show` name the file; `role
   start` refused; Ask temper hands off. *Check:* the client's gallery
   states with a role from a file and with none, the TUI's launchpad
   with no role, the ctl goldens, and an Ask temper story handing "start
   a prover" to a chat.
5. **The roles' words leave the stock** (4): template 7 names no
   charter; the playground's Triager laid under its project's `triager`;
   charter 13's settings kept. *Check:* the stock's test that reads its
   charters, and the playground's laying test.
6. **Charters 14 to 16 and charter 13's words go** (4; 8, step 4),
   last, after asking the user to confirm step 4's condition. *Check:*
   the stock's charters' test; a store opened at dev's layout with a role
   under charter 14 taken over by a file before the removal.

One goal carries parts 1 to 6, part 1 first and part 6 last.

## 10. Later

- **Examples:** a triager's, a prover's and a porter's charter and role
  file a project may copy, kept outside the stock, where the user
  chooses (the user, 2026-12-07: "We might provide examples,
  separately"). fabrig's own triager (8) is the first.
- **Areas' owners and the triager in `.temper/`:** `areas.toml` names
  each area's owner and the project's triager, a role by its file's
  name among the owners, and kinds 14 and 15 retire as kinds 2, 4, 5
  and 6 did ([project-as-code.md](project-as-code.md), 4.3). Its own
  goal, after this one, with its own store-open check. Until then an
  area's owner is a live setting, changed by Ask temper's proposal.
- **jig's project templates and policy,** template 7 among them, stored
  still ([project-as-code.md](project-as-code.md), 11).

## 11. Open questions

The user settled five on 2026-12-07, each as recommended: a role's
budget is in its file, at most `forge.role_budget` (2); its person is
the project's owner with the lowest number (3); a role that ends moves
its live work to its person (3); a live role no file takes over is left
as it is and marked (3); and `role start` refused where `roles/`
stands, which the user's word that no role is stock reopens (below).
The reasons are in [roles-as-code.notes.md](roles-as-code.notes.md).

- **What gives a role's charter its settings** (2, 4). A project's
  charter file holds words alone; its models, tools, sessions and wakes
  come from a deployment's charter it names. *Recommended:* charter 13
  stays, its settings alone and no words, so every role's charter names
  `settings = "standing-role"` and no role runs words temper wrote. Or:
  charter 13 goes too, and a deployment's owners make a role's settings
  charter by Ask temper's proposal before any role runs, one more step
  on a new deployment; or charter 13 keeps its words as a base every
  role's charter adds to, and only 14 to 16 go.
- **`role start`** (3, 5). *Recommended:* it retires, so a role comes
  from a file alone, as the user's word that settings are code or Ask
  temper's says, and with no charter 13 words it has no default to run.
  Or: as settled before, refused where `roles/` stands and kept where it
  doesn't, its `--charter` required.
- **Pause and Resume on a role's card** (5). *Recommended:* they stay on
  Team's card and its task's page: they act on a running role, as a
  brake on its spend, and set nothing a file holds, and stopping a role
  by a landing waits for its checks. Or: they go, every view strictly
  reading, and a role is paused with `temper ctl task stop` and resumed
  with `task release`, or its file removed.
